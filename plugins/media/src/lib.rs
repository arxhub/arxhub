use arx_compose::{Block, BlockCommand, Field, NoteBlock, Replica, Result, Value};
use serde_json::json;

#[cfg(target_os = "linux")]
mod playback;
#[cfg(target_os = "linux")]
pub use playback::Player;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::Player;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::{Player, WebOutput};

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Media<const VIDEO: bool>;
pub type Audio = Media<false>;
pub type Video = Media<true>;

impl<const VIDEO: bool> Block for Media<VIDEO> {
    const KIND: &'static str = if VIDEO { "video_block" } else { "audio_block" };
    const LABEL: &'static str = if VIDEO {
        arx_i18n::msgid!("Video")
    } else {
        arx_i18n::msgid!("Audio")
    };
    const ORDER: u8 = if VIDEO { 27 } else { 26 };
    fn template() -> Value {
        json!({"type":Self::KIND})
    }
    fn read(block: &NoteBlock) -> Result<(String, Vec<Vec<Field>>)> {
        let attr = |name: &str| block.raw["attrs"][name].as_str().unwrap_or("").to_owned();
        Ok((
            attr("name"),
            vec![vec![
                ("path".into(), arx_i18n::tr!("File").into(), attr("path")),
                (
                    "caption".into(),
                    arx_i18n::tr!("Caption").into(),
                    attr("caption"),
                ),
            ]],
        ))
    }
    fn edit(
        replica: &mut Replica,
        note: &str,
        block: &NoteBlock,
        key: &str,
        value: &str,
    ) -> Result<()> {
        if key != "caption" {
            return Err(arx_i18n::tr!("Media block field unavailable").into());
        }
        replica.execute_block(
            note,
            BlockCommand::SetAttributes {
                block: block.id.clone(),
                attrs: [(key.to_owned(), json!(value))].into_iter().collect(),
            },
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_blocks_preserve_media_and_undo_caption_through_the_public_api() -> Result<()> {
        let mut replica = Replica::new();
        let data = json!({"version":1,"doc":{"type":"doc","content":[Audio::template(),Video::template()]}});
        let note = replica.create("media.arx", &serde_json::to_vec(&data)?)?;
        let rows = replica.note_blocks(&note)?;
        assert_eq!(rows[0].kind, Audio::KIND);
        Video::edit(&mut replica, &note, &rows[1], "caption", "Репетиция")?;
        assert!(Video::edit(&mut replica, &note, &rows[1], "path", "/etc/passwd").is_err());
        let reopened = Replica::load(&replica.save())?;
        assert_eq!(
            Video::read(&reopened.note_blocks(&note)?[1])?.1[0][1].2,
            "Репетиция"
        );
        assert!(replica.undo_local_for(&note)?);
        assert!(
            Video::read(&replica.note_blocks(&note)?[1])?.1[0][1]
                .2
                .is_empty()
        );
        Ok(())
    }
}
