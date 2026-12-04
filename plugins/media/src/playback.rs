use arx_compose::Result;
use gstreamer as gst;
use gstreamer_app::AppSink;
use gstreamer_video::{VideoFrameRef, VideoInfo, prelude::*};
use std::path::Path;

use crate::Frame;

pub struct Player {
    element: gst::Element,
    video: AppSink,
    pub playing: bool,
}

impl Player {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_sink(path, None)
    }

    fn open_with_sink(path: &Path, audio: Option<&gst::Element>) -> Result<Self> {
        gst::init()?;
        let video = AppSink::builder()
            .caps(
                &gst::Caps::builder("video/x-raw")
                    .field("format", "RGBA")
                    .field("width", gst::IntRange::new(1, 1280))
                    .field("height", gst::IntRange::new(1, 720))
                    .build(),
            )
            .max_buffers(1)
            .drop(true)
            .build();
        let uri = gst::glib::filename_to_uri(path, None)?;
        let element = gst::ElementFactory::make("playbin3")
            .property("uri", uri)
            .property("video-sink", &video)
            .build()?;
        if let Some(audio) = audio {
            element.set_property("audio-sink", audio);
        }
        let mut player = Self {
            element,
            video,
            playing: false,
        };
        player.play(true)?;
        Ok(player)
    }
    pub fn play(&mut self, play: bool) -> Result<()> {
        self.element.set_state(if play {
            gst::State::Playing
        } else {
            gst::State::Paused
        })?;
        self.playing = play;
        Ok(())
    }
    pub fn seek(&self, seconds: f32) -> Result<()> {
        let t = gst::ClockTime::from_mseconds((seconds.max(0.) * 1000.) as u64);
        self.element
            .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, t)?;
        Ok(())
    }
    pub fn position(&self) -> f32 {
        self.element
            .query_position::<gst::ClockTime>()
            .map_or(0., |t| t.seconds_f64() as f32)
    }
    pub fn duration(&self) -> f32 {
        self.element
            .query_duration::<gst::ClockTime>()
            .map_or(0., |t| t.seconds_f64() as f32)
    }
    pub fn poll(&mut self) -> Result<Option<Frame>> {
        let bus = self
            .element
            .bus()
            .ok_or(arx_i18n::tr!("Media player unavailable"))?;
        while let Some(message) = bus.pop() {
            match message.view() {
                gst::MessageView::Error(e) => return Err(e.error().to_string().into()),
                gst::MessageView::Eos(_) => {
                    self.play(false)?;
                    self.seek(0.)?;
                }
                _ => {}
            }
        }
        let Some(sample) = self.video.try_pull_sample(gst::ClockTime::ZERO) else {
            return Ok(None);
        };
        let info = VideoInfo::from_caps(
            sample
                .caps()
                .ok_or(arx_i18n::tr!("Frame format unavailable"))?,
        )?;
        let frame = VideoFrameRef::from_buffer_ref_readable(
            sample
                .buffer()
                .ok_or(arx_i18n::tr!("Frame data unavailable"))?,
            &info,
        )?;
        let bytes = frame.plane_data(0)?;
        let stride = usize::try_from(frame.plane_stride()[0])?;
        let width = frame.width();
        let height = frame.height();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for row in bytes.chunks(stride).take(height as usize) {
            rgba.extend_from_slice(
                row.get(..width as usize * 4)
                    .ok_or(arx_i18n::tr!("Corrupt video frame"))?,
            );
        }
        if rgba.len() != width as usize * height as usize * 4 {
            return Err(arx_i18n::tr!("Incomplete video frame").into());
        }
        Ok(Some(Frame {
            width,
            height,
            rgba,
        }))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.element.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };
    #[test]
    fn native_video_decodes_and_seek_and_pause_control_its_media_clock() -> Result<()> {
        gst::init()?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("clip.webm");
        let encode=gst::parse::launch("webmmux name=mux ! filesink name=file videotestsrc num-buffers=60 pattern=ball ! video/x-raw,width=80,height=48,framerate=30/1 ! vp8enc deadline=1 ! mux. audiotestsrc num-buffers=90 ! audioconvert ! vorbisenc ! mux.")?.downcast::<gst::Pipeline>().unwrap();
        encode
            .by_name("file")
            .unwrap()
            .set_property("location", path.to_str().unwrap());
        encode.set_state(gst::State::Playing)?;
        let result = encode.bus().unwrap().timed_pop_filtered(
            gst::ClockTime::from_seconds(10),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        );
        encode.set_state(gst::State::Null)?;
        assert!(result.is_some_and(|x| x.type_() == gst::MessageType::Eos));
        let audio = gst::ElementFactory::make("fakesink")
            .property("sync", true)
            .build()?;
        let mut player = Player::open_with_sink(&path, Some(&audio))?;
        let next = |player: &mut Player| -> Result<Frame> {
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if let Some(frame) = player.poll()? {
                    return Ok(frame);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err("Кадр не получен".into())
        };
        let first = next(&mut player)?;
        assert_eq!((first.width, first.height), (80, 48));
        assert!(player.duration() > 1.);
        player.seek(1.)?;
        let second = next(&mut player)?;
        assert_ne!(first.rgba, second.rgba);
        let rendered = audio
            .property::<gst::Structure>("stats")
            .get::<u64>("rendered")?;
        assert!(
            rendered > 0,
            "audio decoder must deliver samples to the output"
        );
        player.play(false)?;
        thread::sleep(Duration::from_millis(50));
        let paused = player.position();
        thread::sleep(Duration::from_millis(60));
        assert!((paused - player.position()).abs() < 0.02);
        Ok(())
    }
}
