use crate::Frame;
use arx_compose::Result;
use jni::{
    JNIEnv, JavaVM,
    objects::{JObject, JValue},
};
use ndk::media::image_reader::{AcquireResult, Image, ImageFormat, ImageReader};
use std::{
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

enum Command {
    Play(bool),
    Seek(f32),
}
#[derive(Default)]
struct State {
    position: f32,
    duration: f32,
    playing: bool,
    frame: Option<Frame>,
    error: Option<String>,
}
pub struct Player {
    commands: mpsc::Sender<Command>,
    state: Arc<Mutex<State>>,
    pub playing: bool,
}

impl Player {
    pub fn open(path: &Path) -> Result<Self> {
        let path = path
            .to_str()
            .ok_or(arx_i18n::tr!("Attachment path unavailable"))?
            .to_owned();
        let state = Arc::new(Mutex::new(State::default()));
        let copy = state.clone();
        let (commands, receive) = mpsc::channel();
        let (ready, opened) = mpsc::sync_channel(1);
        // Android requires the player and its methods to stay on one thread.
        std::thread::Builder::new()
            .name("android-media".into())
            .spawn(move || {
                let result = (|| -> Result<()> {
                    // NativeActivity owns the JVM until its AndroidApp exits.
                    let vm =
                        unsafe { JavaVM::from_raw(ndk_context::android_context().vm().cast()) }?;
                    let mut env = vm.attach_current_thread()?;
                    let result = run(&mut env, &path, &copy, receive, &ready);
                    if env.exception_check()? {
                        env.exception_clear()?;
                    }
                    result
                })();
                if let Err(e) = result {
                    let message = e.to_string();
                    copy.lock().unwrap().error = Some(message.clone());
                    let _ = ready.send(Err(message));
                }
            })?;
        opened.recv()??;
        Ok(Self {
            commands,
            state,
            playing: true,
        })
    }
    pub fn play(&mut self, play: bool) -> Result<()> {
        self.commands.send(Command::Play(play))?;
        self.playing = play;
        Ok(())
    }
    pub fn seek(&self, seconds: f32) -> Result<()> {
        self.commands.send(Command::Seek(seconds))?;
        Ok(())
    }
    pub fn duration(&self) -> f32 {
        self.state.lock().unwrap().duration
    }
    pub fn position(&self) -> f32 {
        self.state.lock().unwrap().position
    }
    pub fn poll(&mut self) -> Result<Option<Frame>> {
        let mut state = self.state.lock().unwrap();
        if let Some(error) = state.error.take() {
            return Err(error.into());
        }
        self.playing = state.playing;
        Ok(state.frame.take())
    }
}

fn run(
    env: &mut JNIEnv<'_>,
    path: &str,
    state: &Mutex<State>,
    commands: mpsc::Receiver<Command>,
    ready: &mpsc::SyncSender<std::result::Result<(), String>>,
) -> Result<()> {
    let media = env.new_object("android/media/MediaPlayer", "()V", &[])?;
    let media = env.new_global_ref(media)?;
    let url = env.new_string(path)?;
    let mut reader = None;
    let result = (|| -> Result<()> {
        env.call_method(
            &media,
            "setDataSource",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&url)],
        )?;
        env.call_method(&media, "prepare", "()V", &[])?;
        let duration = env.call_method(&media, "getDuration", "()I", &[])?.i()? as f32 / 1000.;
        let width = env.call_method(&media, "getVideoWidth", "()I", &[])?.i()?;
        let height = env.call_method(&media, "getVideoHeight", "()I", &[])?.i()?;
        if width > 0 && height > 0 {
            let video = ImageReader::new(width, height, ImageFormat::YUV_420_888, 3)?;
            let window = video.window()?;
            // The JNI environment belongs to this decoder thread; to_surface returns a local reference.
            let surface =
                unsafe { JObject::from_raw(window.to_surface(env.get_raw().cast()).cast()) };
            env.call_method(
                &media,
                "setSurface",
                "(Landroid/view/Surface;)V",
                &[JValue::Object(&surface)],
            )?;
            reader = Some(video);
        }
        env.call_method(&media, "start", "()V", &[])?;
        {
            let mut s = state.lock().unwrap();
            s.duration = duration;
            s.playing = true;
        }
        ready.send(Ok(()))?;
        loop {
            match commands.recv_timeout(Duration::from_millis(28)) {
                Ok(Command::Play(play)) => {
                    env.call_method(&media, if play { "start" } else { "pause" }, "()V", &[])?;
                }
                Ok(Command::Seek(sec)) => {
                    env.call_method(
                        &media,
                        "seekTo",
                        "(JI)V",
                        &[JValue::Long((sec.max(0.) * 1000.) as i64), JValue::Int(3)],
                    )?;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let ms = env
                .call_method(&media, "getCurrentPosition", "()I", &[])?
                .i()?;
            let playing = env.call_method(&media, "isPlaying", "()Z", &[])?.z()?;
            let frame = match &reader {
                Some(reader) => match reader.acquire_latest_image()? {
                    AcquireResult::Image(image) => Some(convert(&image)?),
                    _ => None,
                },
                None => None,
            };
            let mut s = state.lock().unwrap();
            s.position = ms as f32 / 1000.;
            s.playing = playing;
            if frame.is_some() {
                s.frame = frame;
            }
        }
        Ok(())
    })();
    if env.exception_check()? {
        env.exception_clear()?;
    }
    let _ = env.call_method(&media, "release", "()V", &[]);
    result
}

// Android flexible YUV uses independent plane row and pixel strides. Sample the
// crop at the display resolution to bound transfers to the Slint event thread.
fn convert(image: &Image) -> Result<Frame> {
    let crop = image.crop_rect()?;
    let width = u32::try_from(crop.right - crop.left)?;
    let height = u32::try_from(crop.bottom - crop.top)?;
    if width == 0 || height == 0 {
        return Err(arx_i18n::tr!("Empty video frame").into());
    }
    let scale = (640. / f64::from(width))
        .min(480. / f64::from(height))
        .min(1.);
    let w = (f64::from(width) * scale).round().max(1.) as u32;
    let h = (f64::from(height) * scale).round().max(1.) as u32;
    let plane = |i| -> Result<_> {
        Ok((
            image.plane_data(i)?,
            image.plane_row_stride(i)? as usize,
            image.plane_pixel_stride(i)? as usize,
        ))
    };
    let [y, u, v] = [plane(0)?, plane(1)?, plane(2)?];
    let pixel = |plane: (&[u8], usize, usize), x: usize, y: usize| -> Result<i32> {
        Ok(i32::from(
            *plane
                .0
                .get(y * plane.1 + x * plane.2)
                .ok_or(arx_i18n::tr!("Invalid video frame stride"))?,
        ))
    };
    let clip = |c: i32| ((c + 128) >> 8).clamp(0, 255) as u8;
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for row in 0..h {
        let sy = crop.top as usize + (u64::from(row) * u64::from(height) / u64::from(h)) as usize;
        for col in 0..w {
            let sx =
                crop.left as usize + (u64::from(col) * u64::from(width) / u64::from(w)) as usize;
            let l = 298 * (pixel(y, sx, sy)? - 16);
            let cb = pixel(u, sx / 2, sy / 2)? - 128;
            let cr = pixel(v, sx / 2, sy / 2)? - 128;
            rgba.extend_from_slice(&[
                clip(l + 409 * cr),
                clip(l - 100 * cb - 208 * cr),
                clip(l + 516 * cb),
                255,
            ]);
        }
    }
    Ok(Frame {
        width: w,
        height: h,
        rgba,
    })
}
