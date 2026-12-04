use crate::Frame;
use arx_compose::Result;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext};

fn web_error(value: JsValue) -> Box<dyn std::error::Error> {
    js_sys::Error::from(value)
        .message()
        .as_string()
        .unwrap_or_else(|| arx_i18n::tr!("Audio playback failed").into())
        .into()
}

struct AudioOutput {
    context: AudioContext,
    resume: js_sys::Promise,
}
impl AudioOutput {
    pub fn new() -> Result<Self> {
        let context = AudioContext::new().map_err(web_error)?;
        let resume = context.resume().map_err(web_error)?;
        Ok(Self { context, resume })
    }
    pub async fn decode(self, blob: web_sys::Blob) -> Result<AudioPlayer> {
        JsFuture::from(self.resume.clone())
            .await
            .map_err(web_error)?;
        // decodeAudioData requires the entire compressed source and its decoded PCM in memory.
        if blob.size() > 64. * 1024. * 1024. {
            return Err(arx_i18n::tr!("Open the original for files larger than 64 MB").into());
        }
        let bytes = JsFuture::from(blob.array_buffer())
            .await
            .map_err(web_error)?
            .dyn_into::<js_sys::ArrayBuffer>()
            .map_err(web_error)?;
        let decoded = JsFuture::from(self.context.decode_audio_data(&bytes).map_err(web_error)?)
            .await
            .map_err(web_error)?
            .dyn_into::<AudioBuffer>()
            .map_err(web_error)?;
        let mut player = AudioPlayer {
            output: self,
            buffer: decoded,
            node: None,
            offset: 0.,
            started: 0.,
            playing: false,
        };
        player.play(true)?;
        Ok(player)
    }
}
impl Drop for AudioOutput {
    fn drop(&mut self) {
        let _ = self.context.close();
    }
}

struct AudioPlayer {
    output: AudioOutput,
    buffer: AudioBuffer,
    node: Option<AudioBufferSourceNode>,
    offset: f64,
    started: f64,
    pub playing: bool,
}
impl AudioPlayer {
    pub fn duration(&self) -> f32 {
        self.buffer.duration() as f32
    }
    pub fn position(&self) -> f32 {
        let elapsed = if self.playing {
            self.output.context.current_time() - self.started
        } else {
            0.
        };
        (self.offset + elapsed).min(self.buffer.duration()) as f32
    }
    fn stop_node(&mut self) {
        if let Some(node) = self.node.take() {
            let _ = node
                .unchecked_ref::<web_sys::AudioScheduledSourceNode>()
                .stop();
            let _ = node.disconnect();
        }
        self.playing = false;
    }
    pub fn play(&mut self, play: bool) -> Result<()> {
        if self.playing == play {
            return Ok(());
        }
        if !play {
            self.offset = f64::from(self.position());
            self.stop_node();
            return Ok(());
        }
        if self.offset >= self.buffer.duration() {
            self.offset = 0.;
        }
        let node = self
            .output
            .context
            .create_buffer_source()
            .map_err(web_error)?;
        node.set_buffer(Some(&self.buffer));
        node.connect_with_audio_node(&self.output.context.destination())
            .map_err(web_error)?;
        node.start_with_when_and_grain_offset(0., self.offset)
            .map_err(web_error)?;
        self.started = self.output.context.current_time();
        self.node = Some(node);
        self.playing = true;
        Ok(())
    }
    pub fn seek(&mut self, seconds: f32) -> Result<()> {
        let playing = self.playing;
        self.stop_node();
        self.offset = f64::from(seconds).clamp(0., self.buffer.duration());
        if playing && self.offset < self.buffer.duration() {
            self.play(true)?;
        }
        Ok(())
    }
    pub fn poll(&mut self) -> Result<Option<Frame>> {
        if self.playing && self.position() >= self.duration() {
            self.stop_node();
            self.offset = 0.;
        }
        Ok(None)
    }
}
impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop_node();
    }
}

pub struct WebOutput(Output);
enum Output {
    Audio(AudioOutput),
    Video(web_sys::HtmlVideoElement),
}
impl WebOutput {
    pub fn new(video: bool) -> Result<Self> {
        if !video {
            return Ok(Self(Output::Audio(AudioOutput::new()?)));
        }
        // The detached element is the browser's container/codec clock. Only Slint displays frames.
        let el = web_sys::window()
            .and_then(|w| w.document())
            .ok_or(arx_i18n::tr!("Media decoder unavailable"))?
            .create_element("video")
            .map_err(web_error)?
            .dyn_into::<web_sys::HtmlVideoElement>()
            .map_err(|_| arx_i18n::tr!("Video decoder unavailable"))?;
        el.set_attribute("playsinline", "").map_err(web_error)?;
        el.set_preload("auto");
        Ok(Self(Output::Video(el)))
    }
    pub async fn decode(self, blob: web_sys::Blob) -> Result<Player> {
        let backend = match self.0 {
            Output::Audio(output) => Backend::Audio(output.decode(blob).await?),
            Output::Video(element) => Backend::Video(Video::open(element, blob).await?),
        };
        Ok(Player {
            backend,
            playing: true,
        })
    }
}

struct Video {
    element: web_sys::HtmlVideoElement,
    url: String,
    canvas: web_sys::OffscreenCanvas,
    context: web_sys::OffscreenCanvasRenderingContext2d,
    last_time: f64,
    error: std::rc::Rc<std::cell::RefCell<Option<String>>>,
}
impl Video {
    async fn open(element: web_sys::HtmlVideoElement, blob: web_sys::Blob) -> Result<Self> {
        let canvas = web_sys::OffscreenCanvas::new(1, 1).map_err(web_error)?;
        let context = canvas
            .get_context("2d")
            .map_err(web_error)?
            .ok_or(arx_i18n::tr!("Video frames unavailable"))?
            .dyn_into::<web_sys::OffscreenCanvasRenderingContext2d>()
            .map_err(|_| arx_i18n::tr!("Cannot read video frame"))?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(web_error)?;
        let video = Self {
            element,
            url,
            canvas,
            context,
            last_time: -1.,
            error: Default::default(),
        };
        video.element.set_src(&video.url);
        JsFuture::from(video.element.play().map_err(web_error)?)
            .await
            .map_err(web_error)?;
        Ok(video)
    }
    fn play(&self, play: bool) -> Result<()> {
        if play {
            let promise = self.element.play().map_err(web_error)?;
            let error = self.error.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(e) = JsFuture::from(promise).await {
                    *error.borrow_mut() = Some(web_error(e).to_string());
                }
            });
        } else {
            self.element.pause().map_err(web_error)?;
        }
        Ok(())
    }
    fn poll(&mut self) -> Result<Option<Frame>> {
        if let Some(error) = self.error.borrow_mut().take() {
            return Err(error.into());
        }
        if let Some(error) = self.element.error() {
            return Err(arx_i18n::tr!("Video decoding failed: {}", error.message()).into());
        }
        let time = self.element.current_time();
        let width = self.element.video_width();
        let height = self.element.video_height();
        if self.element.ready_state() < 2
            || width == 0
            || height == 0
            || self.element.seeking()
            || (time - self.last_time).abs() < 0.03
        {
            return Ok(None);
        }
        let scale = (960. / f64::from(width))
            .min(540. / f64::from(height))
            .min(1.);
        let w = (f64::from(width) * scale).round().max(1.) as u32;
        let h = (f64::from(height) * scale).round().max(1.) as u32;
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        self.context
            .draw_image_with_html_video_element_and_dw_and_dh(
                &self.element,
                0.,
                0.,
                f64::from(w),
                f64::from(h),
            )
            .map_err(web_error)?;
        let pixels = self
            .context
            .get_image_data(0., 0., f64::from(w), f64::from(h))
            .map_err(web_error)?;
        self.last_time = time;
        Ok(Some(Frame {
            width: w,
            height: h,
            rgba: pixels.data().0,
        }))
    }
}
impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.element.pause();
        let _ = self.element.remove_attribute("src");
        self.element.load();
        let _ = web_sys::Url::revoke_object_url(&self.url);
    }
}
enum Backend {
    Audio(AudioPlayer),
    Video(Video),
}
pub struct Player {
    backend: Backend,
    pub playing: bool,
}
impl Player {
    pub fn duration(&self) -> f32 {
        match &self.backend {
            Backend::Audio(a) => a.duration(),
            Backend::Video(v) => v.element.duration().max(0.) as f32,
        }
    }
    pub fn position(&self) -> f32 {
        match &self.backend {
            Backend::Audio(a) => a.position(),
            Backend::Video(v) => v.element.current_time() as f32,
        }
    }
    pub fn play(&mut self, play: bool) -> Result<()> {
        match &mut self.backend {
            Backend::Audio(a) => a.play(play)?,
            Backend::Video(v) => v.play(play)?,
        };
        self.playing = play;
        Ok(())
    }
    pub fn seek(&mut self, seconds: f32) -> Result<()> {
        match &mut self.backend {
            Backend::Audio(a) => a.seek(seconds)?,
            Backend::Video(v) => {
                v.last_time = -1.;
                v.element.set_current_time(f64::from(seconds));
            }
        }
        Ok(())
    }
    pub fn poll(&mut self) -> Result<Option<Frame>> {
        match &mut self.backend {
            Backend::Audio(a) => {
                let frame = a.poll()?;
                self.playing = a.playing;
                Ok(frame)
            }
            Backend::Video(v) => {
                let frame = v.poll()?;
                self.playing = !v.element.paused() && !v.element.ended();
                Ok(frame)
            }
        }
    }
}
