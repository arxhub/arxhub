use super::*;

#[cfg(not(any(target_os = "linux", target_os = "android", target_arch = "wasm32")))]
pub(super) fn wire(_ui: &MainWindow, _session: Rc<RefCell<Session>>) {}

#[cfg(any(target_os = "linux", target_os = "android", target_arch = "wasm32"))]
mod playback {
    use super::*;
    use arx_compose_media::Player;
    use slint::{Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode};
    use std::{cell::Cell, time::Duration};

    #[cfg(not(target_arch = "wasm32"))]
    fn open_player(
        source: asset_previews::Source,
        store: Store,
        _video: bool,
        done: impl FnOnce(Result<Player>) + 'static,
    ) -> Result<()> {
        crate::picker::background(
            "media-player",
            move || Player::open(&source.location(&store)?.canonicalize()?),
            done,
        )
    }

    #[cfg(target_arch = "wasm32")]
    fn open_player(
        source: asset_previews::Source,
        _store: Store,
        video: bool,
        done: impl FnOnce(Result<Player>) + 'static,
    ) -> Result<()> {
        // Resume from the button gesture; the vault read and decode can complete later.
        let output = arx_compose_media::WebOutput::new(video)?;
        wasm_bindgen_futures::spawn_local(async move {
            let result = async {
                let blob = asset_previews::blob(source).await?;
                output.decode(blob).await
            }
            .await;
            done(result);
        });
        Ok(())
    }

    fn attachment(state: &Session, file: &str, block: &str) -> Result<(String, bool)> {
        let (space, note) = address(file);
        let id = editors::block_id(note, block)?;
        state.with_replica(space, |replica| {
            let node = replica
                .open_note_block(note, &id)?
                .ok_or(arx_i18n::tr!("Media block deleted"))?;
            if !matches!(node.kind.as_str(), "audio_block" | "video_block") {
                return Err(arx_i18n::tr!("Media block unavailable").into());
            }
            Ok((
                node.raw["attrs"]["path"]
                    .as_str()
                    .ok_or(arx_i18n::tr!("Choose a media file"))?
                    .to_owned(),
                node.kind == "video_block",
            ))
        })
    }

    fn reset(c: &MediaControls<'_>) {
        c.set_block(Default::default());
        c.set_file(Default::default());
        c.set_playing(false);
        c.set_position(0.);
        c.set_duration(0.);
        c.set_frame(Default::default());
        c.set_message(Default::default());
    }

    pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
        let c = ui.global::<MediaControls>();
        c.set_supported(true);
        let player = Rc::new(RefCell::new(None::<Player>));
        let timer = Rc::new(Timer::default());
        let ticket = Rc::new(Cell::new(0u64));
        let weak = ui.as_weak();
        c.on_stop({
            let player = player.clone();
            let timer = timer.clone();
            let ticket = ticket.clone();
            let weak = weak.clone();
            move || {
                ticket.set(ticket.get().wrapping_add(1));
                timer.stop();
                player.borrow_mut().take();
                if let Some(ui) = weak.upgrade() {
                    reset(&ui.global::<MediaControls>());
                }
            }
        });
        c.on_seek({
            let player = player.clone();
            let weak = weak.clone();
            move |t| {
                if let (Some(p), Some(window)) = (player.borrow_mut().as_mut(), weak.upgrade())
                    && let Err(error) = p.seek(t)
                {
                    window
                        .global::<MediaControls>()
                        .set_message(error.to_string().into());
                }
            }
        });
        c.on_play(move |file: SharedString, block: SharedString| {
            let Some(ui) = weak.upgrade() else { return };
            let c = ui.global::<MediaControls>();
            if file == c.get_file()
                && block == c.get_block()
                && let Some(p) = player.borrow_mut().as_mut()
            {
                match p.play(!p.playing) {
                    Ok(()) => c.set_playing(p.playing),
                    Err(error) => c.set_message(error.to_string().into()),
                }
                return;
            }
            c.invoke_stop();
            c.set_file(file.clone());
            c.set_block(block.clone());
            let state = session.borrow();
            let start = (|| -> Result<_> {
                let (path, video) = attachment(&state, &file, &block)?;
                let source = asset_previews::Source::resolve(&state, address(&file).0, &path)
                    .ok_or(arx_i18n::tr!("Attachment unavailable"))?;
                let store = state.app.services().get::<Store>()?.clone();
                Ok((path, source, store, video))
            })();
            let (path, source, store, video) = match start {
                Ok(x) => x,
                Err(e) => {
                    c.set_message(e.to_string().into());
                    return;
                }
            };
            c.set_message(arx_i18n::tr!("Opening file…").into());
            let weak = weak.clone();
            let player = player.clone();
            let timer = timer.clone();
            let session = session.clone();
            let opened = ticket.get();
            let ticket = ticket.clone();
            let result = open_player(source, store, video, move |result| {
                let Some(ui) = weak.upgrade() else { return };
                if opened != ticket.get() {
                    return;
                }
                let c = ui.global::<MediaControls>();
                match result {
                    Ok(p) => *player.borrow_mut() = Some(p),
                    Err(error) => {
                        c.set_message(error.to_string().into());
                        return;
                    }
                }
                c.set_message(Default::default());
                c.set_playing(true);
                let ticks = Cell::new(0u8);
                timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
                    let Some(ui) = weak.upgrade() else { return };
                    let c = ui.global::<MediaControls>();
                    let tick = ticks.get();
                    ticks.set((tick + 1) % 15);
                    if tick == 0 {
                        let s = session.borrow();
                        if ui.get_active_view() != SectionView::Documents
                            || s.panels.active() != Some(file.as_str())
                            || attachment(&s, &file, &block)
                                .ok()
                                .map(|(p, _)| p)
                                .as_deref()
                                != Some(path.as_str())
                        {
                            drop(s);
                            c.invoke_stop();
                            return;
                        }
                    }
                    let mut current = player.borrow_mut();
                    let Some(p) = current.as_mut() else { return };
                    match p.poll() {
                        Ok(Some(f)) => c.set_frame(slint::Image::from_rgba8(SharedPixelBuffer::<
                            Rgba8Pixel,
                        >::clone_from_slice(
                            &f.rgba, f.width, f.height,
                        ))),
                        Ok(None) => {}
                        Err(error) => {
                            drop(current);
                            c.invoke_stop();
                            c.set_file(file.clone());
                            c.set_block(block.clone());
                            c.set_message(error.to_string().into());
                            return;
                        }
                    }
                    c.set_playing(p.playing);
                    c.set_duration(p.duration());
                    c.set_position(p.position());
                });
            });
            if let Err(error) = result {
                c.set_message(error.to_string().into());
            }
        });
    }
}
#[cfg(any(target_os = "linux", target_os = "android", target_arch = "wasm32"))]
pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    playback::wire(ui, session)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use arx_collaboration::BlockCommand;
    use sha2::{Digest, Sha256};
    use std::time::{Duration, Instant};

    #[test]
    fn external_renderer_plays_vault_video_and_stops_when_switching_tabs() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let state = Rc::new(RefCell::new(Session::open(store.clone())?));
        let ui = MainWindow::new()?;
        crate::wire_navigation(&ui, state.clone())?;
        super::super::wire(&ui, state.clone())?;
        ui.show()?;
        ui.window().set_size(slint::LogicalSize::new(1060., 740.));
        let space = state.borrow_mut().create_vault(&ui, "Медиатека")?;
        let editor = ui.global::<EditorControls>();
        assert!(editor.invoke_create_file(space.as_str().into(), "Испытание камеры.arx".into()));
        let panel = || ui.get_vault_panels().row_data(0).unwrap();
        let file = panel().current.id;
        let paragraph = panel().blocks.row_data(0).unwrap().id;
        assert!(
            ui.global::<SlashPicker>()
                .invoke_candidates("video".into())
                .iter()
                .any(|e| e.id == "video_block")
        );
        editor.invoke_run_block_action(file.clone(), paragraph, "video_block".into());
        let video = panel()
            .blocks
            .iter()
            .find(|r| r.kind == "video_block")
            .unwrap();
        assert!(video.extension_view);
        let note = address(&file).1;
        let id = editors::block_id(note, &video.id)?;
        let clip = include_bytes!("../../plugins/media/fixtures/color-bars.webm");
        let hash = format!("{:x}", Sha256::digest(clip));
        let path = format!("attachments/{hash}");
        let dir = store.dir.join("vaults/assets").join(&space);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(&hash), clip)?;
        {
            let mut s = state.borrow_mut();
            s.change_replica(&space, |r| {
                Ok(r.execute_block(
                    note,
                    BlockCommand::SetAttributes {
                        block: id.clone(),
                        attrs: [
                            ("path".to_owned(), serde_json::json!(path)),
                            ("name".to_owned(), serde_json::json!("Тестовый сигнал.webm")),
                        ]
                        .into_iter()
                        .collect(),
                    },
                )?)
            })?;
            s.documents
                .local
                .get_mut(&space)
                .unwrap()
                .assets
                .insert(path, hash);
            s.refresh_documents(&ui)?;
        }
        let media = ui.global::<MediaControls>();
        assert!(media.get_supported());
        media.invoke_play(file.clone(), video.id.clone());
        let until = Instant::now() + Duration::from_secs(8);
        while media.get_frame().size().width == 0 && Instant::now() < until {
            slint::platform::update_timers_and_animations();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            media.get_frame().size().width,
            128,
            "{}",
            media.get_message()
        );
        assert!(media.get_duration() >= 2.9);
        media.invoke_play(file.clone(), video.id.clone());
        assert!(!media.get_playing());
        ui.invoke_edit_vault_block(
            file.clone(),
            video.id.clone(),
            "caption".into(),
            "Проверка цветов".into(),
        );
        state.borrow_mut().save()?;
        let restored = Session::open(store)?;
        assert_eq!(
            restored.documents.local[&space]
                .replica
                .open_note_block(note, &id)?
                .unwrap()
                .raw["attrs"]["caption"],
            "Проверка цветов"
        );
        if let Some(output) = std::env::var_os("ARX_MEDIA_SCREENSHOT") {
            let pixels = ui.window().take_snapshot()?;
            image::save_buffer(
                output,
                pixels.as_bytes(),
                pixels.width(),
                pixels.height(),
                image::ColorType::Rgba8,
            )?;
        }
        assert!(editor.invoke_create_file(space.as_str().into(), "Другая заметка.arx".into()));
        let until = Instant::now() + Duration::from_secs(2);
        while !media.get_file().is_empty() && Instant::now() < until {
            slint::platform::update_timers_and_animations();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(media.get_file().is_empty());
        Ok(())
    }
}
