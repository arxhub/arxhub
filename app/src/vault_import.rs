use super::*;
use crate::picker::ReadSeek;
use arx_siyuan::{ApplyReport, ImportArchive};
use std::cell::Cell;

type Archive = ImportArchive<Box<dyn ReadSeek>>;

struct Pending {
    generation: Cell<u64>,
    archive: RefCell<Option<Archive>>,
}
impl Pending {
    fn reset(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.archive.borrow_mut().take();
    }
}

fn issue_kind(id: &str) -> &str {
    match id {
        "notebook_name" => arx_i18n::tr!("Notebook name"),
        "unreadable_document" => arx_i18n::tr!("Unreadable document"),
        "unsupported_entry" => arx_i18n::tr!("Unsupported entry"),
        "conflict" => arx_i18n::tr!("Import conflict"),
        "unsupported_block" => arx_i18n::tr!("Unsupported block"),
        "unsupported_mark" => arx_i18n::tr!("Unsupported mark"),
        "unsupported_inline" => arx_i18n::tr!("Unsupported inline element"),
        "unresolved_block" => arx_i18n::tr!("Missing linked block"),
        "unresolved_asset" => arx_i18n::tr!("Missing attachment"),
        "unsupported_link" => arx_i18n::tr!("Unsupported link"),
        other => other,
    }
}

fn display_preview(ui: &MainWindow, archive: &Archive) {
    let report = &archive.plan.report;
    let language = arx_i18n::current();
    let tenths = ((u128::from(report.asset_bytes) * 10 + 524288) / 1048576) as u64;
    let mut mib = icu_decimal::input::Decimal::from(tenths);
    mib.multiply_pow10(-1);
    mib.pad_end(-1);
    ui.set_import_status(
        arx_i18n::tr!(
            "Documents: {} · attachments: {} · {} MiB · warnings: {}",
            language.number(&(report.notes as u64).into()),
            language.number(&(report.assets as u64).into()),
            language.number(&mib),
            language.number(&(report.issues.len() as u64).into())
        )
        .into(),
    );
    let files = archive
        .plan
        .notes
        .iter()
        .map(|n| ImportEntry {
            path: n.path.as_str().into(),
            kind: arx_i18n::tr!("Document").into(),
        })
        .chain(report.issues.iter().map(|i| ImportEntry {
            path: i.source.as_str().into(),
            kind: issue_kind(i.kind).into(),
        }))
        .collect();
    ui.set_import_files(model(files));
}

fn finish(
    ui: &MainWindow,
    s: &mut Session,
    id: String,
    report: ApplyReport,
    archive: &Archive,
) -> Result<()> {
    s.reveal_root(&id);
    ui.set_active_vault(id.into());
    s.refresh_tree(ui)?;
    s.refresh_documents(ui)?;
    s.sync_status(ui)?;
    let count = report.conflicts.len();
    ui.set_import_files(model(
        report
            .conflicts
            .iter()
            .chain(&archive.plan.report.issues)
            .map(|i| ImportEntry {
                path: i.source.as_str().into(),
                kind: format!(
                    "{} · {}",
                    issue_kind(i.kind),
                    match i.kind {
                        "notebook_name"
                        | "unreadable_document"
                        | "unsupported_entry"
                        | "conflict" => arx_i18n::translate(&i.detail),
                        _ => &i.detail,
                    }
                )
                .into(),
            })
            .collect(),
    ));
    ui.set_import_status(
        arx_i18n::tr!("Added: {} · Already present: {} · Conflicts: {count}"; count,
            report.created, report.already_imported
        )
        .into(),
    );
    ui.set_import_complete(true);
    Ok(())
}

pub fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let pending = Rc::new(Pending {
        generation: Cell::new(0),
        archive: Default::default(),
    });
    let weak = ui.as_weak();
    let preview = pending.clone();
    ui.global::<LanguageControls>().on_refresh_import(move || {
        if let Some(ui) = weak.upgrade()
            && let Some(archive) = preview.archive.borrow().as_ref()
        {
            display_preview(&ui, archive);
        }
    });
    let win = ui.as_weak();
    let p = pending.clone();
    ui.on_begin_import(move |dest| {
        if let Some(ui) = win.upgrade() {
            if ui.get_import_busy() {
                return;
            }
            p.reset();
            ui.set_import_complete(false);
            ui.set_import_name("".into());
            ui.set_import_status("".into());
            ui.set_import_files(ModelRc::default());
            ui.set_import_destination(
                if ui.get_vaults().iter().any(|v| v.id == dest && v.writable) {
                    dest
                } else {
                    Default::default()
                },
            );
            ui.set_import_open(true);
        }
    });
    let win = ui.as_weak();
    let p = pending.clone();
    ui.on_cancel_import(move || {
        if let Some(ui) = win.upgrade()
            && !ui.get_import_busy()
        {
            p.reset();
            ui.set_import_open(false);
        }
    });
    let win = ui.as_weak();
    let p = pending.clone();
    let parser = session
        .borrow()
        .app
        .services()
        .get::<arx_siyuan::SiYuanImporter>()
        .ok()
        .copied();
    ui.on_choose_archive(move || {
        let Some(ui) = win.upgrade() else { return };
        if ui.get_import_busy() {
            return;
        }
        let Some(parser) = parser else {
            ui.set_import_status(arx_i18n::tr!("SiYuan import disabled").into());
            return;
        };
        p.reset();
        let token = p.generation.get();
        ui.set_import_name("".into());
        ui.set_import_files(ModelRc::default());
        ui.set_import_status("".into());
        ui.set_import_busy(true);
        let win = ui.as_weak();
        let p = p.clone();
        let result = crate::picker::pick(move |selected| {
            let Some(ui) = win.upgrade() else { return };
            let file = match selected {
                Ok(Some(file)) => file,
                Ok(None) => {
                    ui.set_import_busy(false);
                    return;
                }
                Err(e) => {
                    ui.set_import_busy(false);
                    ui.set_import_status(e.to_string().into());
                    return;
                }
            };
            let name = file.name;
            ui.set_import_status(arx_i18n::tr!("Checking archive contents…").into());
            let complete = move |result: arx_siyuan::Result<Archive>| {
                let Some(ui) = win.upgrade() else { return };
                if p.generation.get() != token {
                    return;
                }
                ui.set_import_busy(false);
                match result {
                    Ok(archive) => {
                        display_preview(&ui, &archive);
                        ui.set_import_name(name.into());
                        p.archive.replace(Some(archive));
                    }
                    Err(e) => ui.set_import_status(e.to_string().into()),
                }
            };
            inspect(parser, file.reader, complete);
        });
        if let Err(e) = result {
            ui.set_import_busy(false);
            ui.set_import_status(e.to_string().into());
        }
    });
    let win = ui.as_weak();
    ui.on_commit_import(move |dest, name| {
        let Some(ui) = win.upgrade() else { return };
        if ui.get_import_busy() || ui.get_import_complete() {
            return;
        }
        let Some(mut archive) = pending.archive.borrow_mut().take() else {
            ui.set_import_status(arx_i18n::tr!("Choose a ZIP first").into());
            return;
        };
        let destination = dest.to_string();
        let is_shared = ui.get_vaults().iter().any(|v| v.id == dest && v.shared);
        if !dest.is_empty() && !ui.get_vaults().iter().any(|v| v.id == dest && v.writable) {
            pending.archive.replace(Some(archive));
            ui.set_import_status(arx_i18n::tr!("Vault is not writable").into());
            return;
        }
        let id = if dest.is_empty() {
            match session.borrow_mut().create_vault(&ui, &name) {
                Ok(id) => {
                    ui.set_import_destination(id.as_str().into());
                    id
                }
                Err(error) => {
                    pending.archive.replace(Some(archive));
                    ui.set_import_status(error.to_string().into());
                    return;
                }
            }
        } else {
            destination
        };
        let store = session
            .borrow()
            .app
            .services()
            .get::<Store>()
            .expect("Documents owns Store")
            .clone();
        ui.set_import_busy(true);
        ui.set_import_status(arx_i18n::tr!("Importing into the selected vault…").into());
        let state = session.clone();
        let win = ui.as_weak();
        let pending = pending.clone();
        let work = async move {
            let result = async {
                if is_shared {
                    let connections = state
                        .borrow()
                        .documents
                        .shared
                        .clone()
                        .ok_or(arx_i18n::tr!("Space unavailable"))?;
                    #[cfg(not(target_arch = "wasm32"))]
                    let report = connections.import(&id, &mut archive)?;
                    #[cfg(target_arch = "wasm32")]
                    let report = connections.import_browser(&id, &mut archive).await?;
                    return Ok((id, report));
                }
                stage_assets(&store, &id, &mut archive).await?;
                let commit = || -> Result<_> {
                    let mut s = state.borrow_mut();
                    let report = s
                        .documents
                        .local
                        .get_mut(&id)
                        .ok_or(arx_i18n::tr!("Vault unavailable"))?
                        .import(&store, &archive.plan)?;
                    Ok((id, report))
                };
                #[cfg(not(target_arch = "wasm32"))]
                {
                    commit()
                }
                #[cfg(target_arch = "wasm32")]
                {
                    arx_space::browser_lock::with_exclusive_lock(
                        arx_space::legacy::LOCAL_WORKSPACE_LOCK,
                        commit,
                    )
                    .await?
                }
            }
            .await;
            if let Some(ui) = win.upgrade() {
                ui.set_import_busy(false);
                match result.and_then(|(id, report)| {
                    finish(&ui, &mut state.borrow_mut(), id, report, &archive)
                }) {
                    Ok(()) => {}
                    Err(e) => {
                        pending.archive.replace(Some(archive));
                        ui.set_import_status(e.to_string().into());
                    }
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        if slint::spawn_local(work).is_err() {
            ui.set_import_busy(false);
            ui.set_import_status(arx_i18n::tr!("Could not start import").into());
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(work);
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn inspect(
    parser: arx_siyuan::SiYuanImporter,
    reader: Box<dyn ReadSeek>,
    done: impl FnOnce(arx_siyuan::Result<Archive>) + 'static,
) {
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(parser.read_zip(reader));
    });
    let timer = Rc::new(slint::Timer::default());
    let keep = timer.clone();
    let mut done = Some(done);
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(32),
        move || {
            let result = match recv.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => {
                    Err(std::io::Error::other(arx_i18n::tr!("Archive check interrupted")).into())
                }
            };
            keep.stop();
            if let Some(f) = done.take() {
                f(result);
            }
        },
    );
}
#[cfg(target_arch = "wasm32")]
fn inspect(
    parser: arx_siyuan::SiYuanImporter,
    reader: Box<dyn ReadSeek>,
    done: impl FnOnce(arx_siyuan::Result<Archive>) + 'static,
) {
    slint::Timer::single_shot(std::time::Duration::from_millis(20), move || {
        done(parser.read_zip(reader))
    });
}

#[cfg(not(target_arch = "wasm32"))]
async fn stage_assets(store: &Store, id: &str, archive: &mut Archive) -> Result<()> {
    use std::{fs, io::Read};
    let root = store.dir.join("vaults").join("assets").join(id);
    fs::create_dir_all(&root)?;
    for item in archive.plan.assets.clone() {
        let path = root.join(&item.sha256);
        if path.is_file() {
            let mut reader = fs::File::open(&path)?;
            let mut hash = sha2::Sha256::default();
            let size = std::io::copy(&mut Read::by_ref(&mut reader), &mut hash)?;
            use sha2::Digest;
            if size == item.size && format!("{:x}", hash.finalize()) == item.sha256 {
                continue;
            }
        }
        let mut file = tempfile::NamedTempFile::new_in(&root)?;
        archive.copy_asset(&item, file.as_file_mut())?;
        file.as_file().sync_all()?;
        file.persist(path)?;
    }
    Ok(())
}

fn download_name(name: &str) -> &str {
    let name = match name.rsplit_once('/') {
        Some((_, file)) => file.strip_suffix(".arxlfs").unwrap_or(file),
        None => name,
    };
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "NUL" | "AUX" | "PRN")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || reserved
        || name.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
    {
        "attachment"
    } else {
        name
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn export_local(source: &std::path::Path, dest: &std::path::Path, hash: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::{fs, io};
    let verify = |file: &std::path::Path| -> Result<()> {
        let mut digest = Sha256::new();
        io::copy(&mut fs::File::open(file)?, &mut digest)?;
        if format!("{:x}", digest.finalize()) == hash {
            Ok(())
        } else {
            Err(arx_i18n::tr!("Attachment copy changed").into())
        }
    };
    let parent = dest
        .parent()
        .ok_or(arx_i18n::tr!("Invalid attachment path"))?;
    fs::create_dir_all(parent)?;
    if dest.try_exists()? {
        return verify(dest);
    }
    let mut copy = tempfile::NamedTempFile::new_in(parent)?;
    io::copy(&mut fs::File::open(source)?, copy.as_file_mut())?;
    verify(copy.path())?;
    copy.as_file().sync_all()?;
    match copy.persist_noclobber(dest) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => verify(dest),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_asset(store: &Store, id: &str, hash: &str, name: &str, ui: &MainWindow) -> Result<()> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(arx_i18n::tr!("Invalid attachment identifier").into());
    }
    let source = store.dir.join("vaults/assets").join(id).join(hash);
    let name = download_name(name);
    #[cfg(target_os = "android")]
    {
        let _ = ui;
        crate::picker::save_android(&source, name)
    }
    #[cfg(not(target_os = "android"))]
    {
        let path = store.dir.join("attachments").join(hash).join(name);
        let hash = hash.to_owned();
        let window = ui.as_weak();
        crate::picker::background(
            "export-attachment",
            move || {
                export_local(&source, &path, &hash)?;
                Ok(path)
            },
            move |result| {
                if let Some(ui) = window.upgrade() {
                    ui.set_activity(
                        match result {
                            Ok(path) => arx_i18n::tr!("File on this device: {}", path.display()),
                            Err(error) => error.to_string(),
                        }
                        .into(),
                    );
                }
            },
        )
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn cache(id: &str) -> Result<web_sys::Cache> {
    use wasm_bindgen::JsCast;
    let caches = web_sys::window()
        .ok_or(arx_i18n::tr!("No window"))?
        .caches()
        .map_err(|_| arx_i18n::tr!("Browser cache unavailable"))?;
    wasm_bindgen_futures::JsFuture::from(caches.open(&format!("arxhub.local.assets.{id}")))
        .await
        .map_err(|_| arx_i18n::tr!("Attachment cache unavailable"))?
        .dyn_into()
        .map_err(|_| arx_i18n::tr!("Attachment cache unavailable").into())
}
#[cfg(target_arch = "wasm32")]
async fn stage_assets(_: &Store, id: &str, archive: &mut Archive) -> Result<()> {
    use wasm_bindgen_futures::JsFuture;
    if archive.plan.assets.is_empty() {
        return Ok(());
    }
    let cache = cache(id).await?;
    for asset in archive.plan.assets.clone() {
        let key = format!("/.arxhub-local-assets/{}", asset.sha256);
        if !JsFuture::from(cache.match_with_str(&key))
            .await
            .map_err(|_| arx_i18n::tr!("Cache read failed"))?
            .is_undefined()
        {
            continue;
        }
        use std::io::Read;
        let mut input = archive.open_asset(&asset)?;
        let pipe = web_sys::TransformStream::new()
            .map_err(|_| arx_i18n::tr!("Could not create stream"))?;
        let writer = pipe
            .writable()
            .get_writer()
            .map_err(|_| arx_i18n::tr!("Could not open stream"))?;
        let response = web_sys::Response::new_with_opt_readable_stream(Some(&pipe.readable()))
            .map_err(|_| arx_i18n::tr!("Could not open attachment"))?;
        let put = async {
            JsFuture::from(cache.put_with_str(&key, &response))
                .await
                .map_err(|_| -> Box<dyn std::error::Error> {
                    arx_i18n::tr!("Could not save attachment. Check free space.").into()
                })?;
            Ok(())
        };
        let send = async {
            let mut chunk = vec![0; 256 * 1024];
            loop {
                let n = input.read(&mut chunk)?;
                if n == 0 {
                    break;
                }
                let bytes = js_sys::Uint8Array::from(&chunk[..n]);
                JsFuture::from(writer.write_with_chunk(&bytes))
                    .await
                    .map_err(|_| arx_i18n::tr!("Write interrupted"))?;
            }
            JsFuture::from(writer.close())
                .await
                .map_err(|_| arx_i18n::tr!("Write interrupted"))?;
            Ok::<_, Box<dyn std::error::Error>>(())
        };
        if let Err(e) = futures_util::future::try_join(put, send).await {
            let _ = writer.abort();
            return Err(e);
        }
    }
    Ok(())
}
#[cfg(target_arch = "wasm32")]
pub fn open_asset(_: &Store, id: &str, hash: &str, name: &str, ui: &MainWindow) -> Result<()> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let id = id.to_owned();
    let hash = hash.to_owned();
    let name = download_name(name).to_owned();
    let window = ui.as_weak();
    wasm_bindgen_futures::spawn_local(async move {
        let result = async {
            let c = cache(&id).await?;
            let key = format!("/.arxhub-local-assets/{hash}");
            let response = JsFuture::from(c.match_with_str(&key))
                .await
                .map_err(|_| arx_i18n::tr!("Cache error"))?
                .dyn_into::<web_sys::Response>()
                .map_err(|_| arx_i18n::tr!("Attachment unavailable"))?;
            let blob = JsFuture::from(
                response
                    .blob()
                    .map_err(|_| arx_i18n::tr!("Attachment error"))?,
            )
            .await
            .map_err(|_| arx_i18n::tr!("Attachment error"))?
            .dyn_into::<web_sys::Blob>()
            .map_err(|_| arx_i18n::tr!("Attachment error"))?;
            let win = web_sys::window().ok_or(arx_i18n::tr!("No window"))?;
            let a = win
                .document()
                .ok_or(arx_i18n::tr!("No document"))?
                .create_element("a")
                .map_err(|_| arx_i18n::tr!("No link"))?
                .dyn_into::<web_sys::HtmlAnchorElement>()
                .map_err(|_| arx_i18n::tr!("No link"))?;
            let url = web_sys::Url::create_object_url_with_blob(&blob)
                .map_err(|_| arx_i18n::tr!("No link"))?;
            a.set_href(&url);
            a.set_download(&name);
            a.click();
            slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
                let _ = web_sys::Url::revoke_object_url(&url);
            });
            Ok::<_, Box<dyn std::error::Error>>(())
        }
        .await;
        if let Err(e) = result
            && let Some(ui) = window.upgrade()
        {
            ui.set_activity(e.to_string().into());
        }
    });
    Ok(())
}

#[cfg(all(test, not(any(target_os = "android", target_arch = "wasm32"))))]
mod export_tests {
    use super::*;
    #[test]
    fn original_filename_and_bytes_are_preserved_without_replacing_an_edited_copy() -> Result<()> {
        use sha2::{Digest, Sha256};
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("source");
        std::fs::write(&source, b"route")?;
        let name = download_name("Siyuan/assets/hash/Маршрут.jpg.arxlfs");
        assert_eq!(name, "Маршрут.jpg");
        assert_eq!(download_name("Архив.arxlfs"), "Архив.arxlfs");
        assert_eq!(
            download_name("Siyuan/assets/hash/Архив.arxlfs.arxlfs"),
            "Архив.arxlfs"
        );
        for bad in ["..", "CON.png", "C:disk", "a\\b.txt"] {
            assert_eq!(download_name(bad), "attachment");
        }
        let dest = temp.path().join("export").join(name);
        let hash = format!("{:x}", Sha256::digest(b"route"));
        export_local(&source, &dest, &hash)?;
        export_local(&source, &dest, &hash)?;
        std::fs::write(&dest, b"edited")?;
        assert!(export_local(&source, &dest, &hash).is_err());
        assert_eq!(std::fs::read(dest)?, b"edited");
        Ok(())
    }
}
