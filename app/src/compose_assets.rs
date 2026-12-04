use super::*;
use crate::shared::AttachmentUpload;
use arx_relay::LfsPointer;
use serde_json::Value;
use sha2::{Digest, Sha256};

struct AttachedFile {
    name: String,
    hash: String,
    size: u64,
    mime: String,
    pointer: Option<LfsPointer>,
}

pub(super) fn hash<'a>(session: &'a Session, space: &str, path: &'a str) -> Option<&'a str> {
    if let Some(vault) = session.documents.local.get(space) {
        if let Some(hash) = vault.assets.get(path) {
            return Some(hash);
        }
        let hash = digest(path)?;
        return vault
            .assets
            .values()
            .any(|known| known == hash)
            .then_some(hash);
    }
    (space == DEMO).then(|| digest(path)).flatten()
}

pub(super) fn accepts(kind: &str) -> bool {
    matches!(
        kind,
        "image_block" | "attachment" | "audio_block" | "video_block"
    )
}

pub(super) fn digest(path: &str) -> Option<&str> {
    let digest = path.strip_prefix("attachments/")?;
    (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())).then_some(digest)
}

fn apply(
    session: &mut Session,
    ui: &MainWindow,
    file: &str,
    block: &str,
    old_path: &Value,
    asset: AttachedFile,
) -> Result<()> {
    let (space, note) = address(file);
    let path = session.change_replica(space, |replica| {
        let current = replica
            .open_note_block(note, block)?
            .ok_or(arx_i18n::tr!("Block already deleted"))?;
        if !accepts(&current.kind) || current.raw["attrs"]["path"] != *old_path {
            return Err(arx_i18n::tr!("Attachment changed while choosing a file").into());
        }
        let mut candidate = None;
        let address = if let Some(pointer) = asset.pointer {
            let path = format!("Вложения/{}/{}.arxlfs", asset.hash, asset.name);
            if let Some(existing) = replica.objects()?.into_iter().find(|o| o.path == path) {
                if arx_space::lfs_format::parse_pointer(&replica.file(&existing.id)?)? != pointer {
                    return Err(
                        arx_i18n::tr!("An attachment with this name has already changed").into(),
                    );
                }
                existing.id
            } else {
                // Publish the pointer only once editing the original block has succeeded.
                let mut pending = replica.fork();
                let id = pending.create(&path, pointer.to_string().as_bytes())?;
                candidate = Some(pending);
                id
            }
        } else {
            asset.hash.clone()
        };
        let path = format!("attachments/{address}");
        let attrs = [
            ("path".into(), serde_json::json!(path)),
            ("name".into(), serde_json::json!(asset.name)),
            ("size".into(), serde_json::json!(asset.size)),
            ("mime".into(), serde_json::json!(asset.mime)),
        ]
        .into_iter()
        .collect();
        replica.execute_block(
            note,
            arx_collaboration::BlockCommand::SetAttributes {
                block: block.into(),
                attrs,
            },
        )?;
        if let Some(mut pending) = candidate {
            replica.merge(&mut pending)?;
        }
        Ok(path)
    })?;
    if let Some(vault) = session.documents.local.get_mut(space) {
        vault.assets.insert(path, asset.hash);
    }
    session.refresh_tree(ui)?;
    session.refresh_documents(ui)?;
    session.sync_status(ui)
}

fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || matches!(name, "." | "..")
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(arx_i18n::tr!("Invalid file name").into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn stage(
    store: &Store,
    space: &str,
    upload: Option<AttachmentUpload>,
    mut selected: crate::picker::Archive,
) -> Result<AttachedFile> {
    use std::io::{Read, Write};
    validate_name(&selected.name)?;
    if let Some(upload) = upload {
        let client = arx_relay::LfsClient::new(&upload.relay, &upload.identity, upload.space);
        let pointer = arx_space::lfs_policy::upload_reader(
            &store.dir.join("device/lfs-cache"),
            upload.space,
            &client,
            &upload.key,
            selected.reader,
        )
        .map_err(|e| e.to_string())?;
        return Ok(shared_file(selected.name, pointer));
    }
    let dir = store.dir.join("vaults/assets").join(space);
    std::fs::create_dir_all(&dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    let mut sha = Sha256::new();
    let mut size = 0;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let n = selected.reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        tmp.write_all(&buffer[..n])?;
        sha.update(&buffer[..n]);
        size += n as u64;
    }
    let hash = format!("{:x}", sha.finalize());
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(&hash))?;
    Ok(AttachedFile {
        mime: arx_siyuan::attachment_mime(&selected.name).into(),
        name: selected.name,
        pointer: None,
        hash,
        size,
    })
}

#[cfg(target_arch = "wasm32")]
async fn stage(
    space: &str,
    upload: Option<AttachmentUpload>,
    selected: web_sys::File,
) -> Result<AttachedFile> {
    use wasm_bindgen_futures::JsFuture;
    let name = selected.name();
    validate_name(&name)?;
    if let Some(upload) = upload {
        use std::io::Seek;
        let mut file = crate::picker::read_file(&selected).await?;
        let prepared = arx_relay::PreparedUpload::new(upload.space, &upload.key, &mut file.reader)?;
        file.reader.rewind()?;
        let pointer = prepared
            .put(
                &upload.identity,
                &upload.key,
                file.reader,
                async |request| {
                    arx_space::web::fetch_upload(&upload.relay, &request)
                        .await
                        .map_err(arx_relay::Error::Unavailable)
                },
            )
            .await?;
        let location =
            crate::attachments::CacheLocation::new(upload.space, &upload.identity, pointer)?;
        let cache = crate::attachments::shared_cache().await?;
        let response = web_sys::Response::new_with_opt_blob(Some(&selected))
            .map_err(|_| arx_i18n::tr!("File read failed"))?;
        JsFuture::from(
            cache.put_with_str(&format!("/.arxhub-attachment/{}", location.key), &response),
        )
        .await
        .map_err(|_| arx_i18n::tr!("Could not save a local copy of the attachment"))?;
        let mut result = shared_file(name, pointer);
        if !selected.type_().is_empty() {
            result.mime = selected.type_();
        }
        return Ok(result);
    }
    let size = selected.size() as u64;
    let mut sha = Sha256::new();
    for start in (0..size).step_by(1024 * 1024) {
        let slice = selected
            .slice_with_f64_and_f64(start as f64, (start + 1024 * 1024).min(size) as f64)
            .map_err(|_| arx_i18n::tr!("File read failed"))?;
        let data = JsFuture::from(slice.array_buffer())
            .await
            .map_err(|_| arx_i18n::tr!("File read failed"))?;
        sha.update(js_sys::Uint8Array::new(&data).to_vec());
    }
    let hash = format!("{:x}", sha.finalize());
    let cache = crate::vault_import::cache(space).await?;
    let response = web_sys::Response::new_with_opt_blob(Some(&selected))
        .map_err(|_| arx_i18n::tr!("File read failed"))?;
    JsFuture::from(cache.put_with_str(&format!("/.arxhub-local-assets/{hash}"), &response))
        .await
        .map_err(|_| arx_i18n::tr!("Could not write attachment to the browser cache"))?;
    Ok(AttachedFile {
        mime: if selected.type_().is_empty() {
            arx_siyuan::attachment_mime(&name).into()
        } else {
            selected.type_()
        },
        name,
        pointer: None,
        hash,
        size,
    })
}

fn shared_file(name: String, pointer: LfsPointer) -> AttachedFile {
    AttachedFile {
        mime: arx_siyuan::attachment_mime(&name).into(),
        name,
        size: pointer.bytes(),
        hash: format!("{:x}", Sha256::digest(pointer.to_string().as_bytes())),
        pointer: Some(pointer),
    }
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let weak = ui.as_weak();
    ui.global::<EditorControls>().on_shared_file(move |file| {
        let space = address(&file).0;
        weak.upgrade()
            .is_some_and(|ui| ui.get_vaults().iter().any(|v| v.shared && v.id == space))
    });
    let window = ui.as_weak();
    ui.global::<EditorControls>()
        .on_choose_asset(move |file, encoded| {
            let (space, note) = address(&file);
            let prepare = || -> Result<_> {
                let state = session.borrow();
                let upload = if space == DEMO || state.documents.local.contains_key(space) {
                    None
                } else {
                    Some(
                        state
                            .documents
                            .shared
                            .as_ref()
                            .ok_or(arx_i18n::tr!("Vault unavailable"))?
                            .attachment_upload(space)?,
                    )
                };
                let block = editors::block_id(note, &encoded)?;
                let node = state.with_replica(space, |r| {
                    Ok(r.open_note_block(note, &block)?
                        .ok_or(arx_i18n::tr!("Block unavailable"))?)
                })?;
                if !accepts(&node.kind) {
                    return Err(arx_i18n::tr!("This block does not accept attachments").into());
                }
                Ok((
                    block,
                    node.raw["attrs"]["path"].clone(),
                    node.kind == "image_block",
                    upload,
                ))
            };
            let Some(ui) = window.upgrade() else { return };
            let (block, old_path, _picture, upload) = match prepare() {
                Ok(v) => v,
                Err(e) => {
                    ui.set_activity(e.to_string().into());
                    return;
                }
            };
            let space = space.to_owned();
            let state = session.clone();
            let win = window.clone();
            let finish = move |result: Result<Option<AttachedFile>>| {
                let Some(ui) = win.upgrade() else { return };
                let result = result.and_then(|selected| match selected {
                    Some(asset) => apply(
                        &mut state.borrow_mut(),
                        &ui,
                        &file,
                        &block,
                        &old_path,
                        asset,
                    ),
                    None => Ok(()),
                });
                if let Err(e) = result {
                    ui.set_activity(e.to_string().into());
                }
            };
            #[cfg(not(target_arch = "wasm32"))]
            {
                let Ok(store) = session.borrow().app.services().get::<Store>().cloned() else {
                    return;
                };
                let win = ui.as_weak();
                if let Err(e) = crate::picker::pick_file(false, move |result| {
                    let file = match result {
                        Ok(Some(file)) => file,
                        other => {
                            finish(other.map(|_| None));
                            return;
                        }
                    };
                    let started = crate::picker::background(
                        "stage-attachment",
                        move || stage(&store, &space, upload, file).map(Some),
                        finish,
                    );
                    if let Err(e) = started
                        && let Some(ui) = win.upgrade()
                    {
                        ui.set_activity(e.to_string().into());
                    }
                }) {
                    ui.set_activity(e.to_string().into());
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                use wasm_bindgen::JsCast;
                use wasm_bindgen_futures::{JsFuture, spawn_local};
                let picked = crate::picker::pick_asset(_picture);
                spawn_local(async move {
                    finish(
                        async {
                            let file = JsFuture::from(picked)
                                .await
                                .map_err(|_| arx_i18n::tr!("Could not choose a file"))?;
                            if file.is_null() {
                                return Ok(None);
                            }
                            Ok(Some(
                                stage(
                                    &space,
                                    upload,
                                    file.dyn_into()
                                        .map_err(|_| arx_i18n::tr!("File unavailable"))?,
                                )
                                .await?,
                            ))
                        }
                        .await,
                    );
                });
            }
        });
}
