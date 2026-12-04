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

fn display_preview(ui: &MainWindow, archive: &Archive) {
    let report = &archive.plan.report;
    ui.set_import_status(
        format!(
            "{} документов · {} вложений · {:.1} МиБ · замечаний: {}",
            report.notes,
            report.assets,
            report.asset_bytes as f64 / 1048576.,
            report.issues.len()
        )
        .into(),
    );
    let files = archive
        .plan
        .notes
        .iter()
        .map(|n| ImportEntry {
            path: n.path.as_str().into(),
            kind: "Документ".into(),
        })
        .chain(report.issues.iter().map(|i| ImportEntry {
            path: i.source.as_str().into(),
            kind: i.kind.into(),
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
                kind: format!("{} · {}", i.kind, i.detail).into(),
            })
            .collect(),
    ));
    ui.set_import_status(
        format!(
            "Добавлено: {} · Уже были: {} · Конфликты: {count}",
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
            ui.set_import_status("Импорт SiYuan отключён".into());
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
            ui.set_import_status("Проверяем содержимое архива…".into());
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
            ui.set_import_status("Сначала выберите ZIP".into());
            return;
        };
        let destination = dest.to_string();
        let is_shared = ui.get_vaults().iter().any(|v| v.id == dest && v.shared);
        if !dest.is_empty() && !ui.get_vaults().iter().any(|v| v.id == dest && v.writable) {
            pending.archive.replace(Some(archive));
            ui.set_import_status("Хранилище недоступно для записи".into());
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
        ui.set_import_status("Импортируем в выбранное хранилище…".into());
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
                        .ok_or("Пространство недоступно")?;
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
                        .ok_or("Хранилище недоступно")?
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
            ui.set_import_status("Не удалось запустить импорт".into());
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
                Err(_) => Err(std::io::Error::other("Проверка архива прервана").into()),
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
            Err("Содержимое копии вложения изменилось".into())
        }
    };
    let parent = dest.parent().ok_or("Недопустимый путь вложения")?;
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
        return Err("Недопустимый идентификатор вложения".into());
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
                            Ok(path) => format!("Файл на устройстве: {}", path.display()),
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
        .ok_or("Нет окна")?
        .caches()
        .map_err(|_| "Кэш браузера недоступен")?;
    wasm_bindgen_futures::JsFuture::from(caches.open(&format!("arxhub.local.assets.{id}")))
        .await
        .map_err(|_| "Кэш вложений недоступен")?
        .dyn_into()
        .map_err(|_| "Кэш вложений недоступен".into())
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
            .map_err(|_| "Ошибка чтения кэша")?
            .is_undefined()
        {
            continue;
        }
        use std::io::Read;
        let mut input = archive.open_asset(&asset)?;
        let pipe = web_sys::TransformStream::new().map_err(|_| "Не удалось создать поток")?;
        let writer = pipe
            .writable()
            .get_writer()
            .map_err(|_| "Не удалось открыть поток")?;
        let response = web_sys::Response::new_with_opt_readable_stream(Some(&pipe.readable()))
            .map_err(|_| "Не удалось открыть вложение")?;
        let put = async {
            JsFuture::from(cache.put_with_str(&key, &response))
                .await
                .map_err(|_| -> Box<dyn std::error::Error> {
                    "Не удалось сохранить вложение. Проверьте свободное место.".into()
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
                    .map_err(|_| "Запись вложения прервана")?;
            }
            JsFuture::from(writer.close())
                .await
                .map_err(|_| "Запись вложения прервана")?;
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
                .map_err(|_| "Ошибка кэша")?
                .dyn_into::<web_sys::Response>()
                .map_err(|_| "Вложение недоступно")?;
            let blob = JsFuture::from(response.blob().map_err(|_| "Ошибка вложения")?)
                .await
                .map_err(|_| "Ошибка вложения")?
                .dyn_into::<web_sys::Blob>()
                .map_err(|_| "Ошибка вложения")?;
            let win = web_sys::window().ok_or("Нет окна")?;
            let a = win
                .document()
                .ok_or("Нет документа")?
                .create_element("a")
                .map_err(|_| "Нет ссылки")?
                .dyn_into::<web_sys::HtmlAnchorElement>()
                .map_err(|_| "Нет ссылки")?;
            let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(|_| "Нет ссылки")?;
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
