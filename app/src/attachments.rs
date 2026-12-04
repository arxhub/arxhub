use crate::{
    AttachmentControls, AttachmentRow, MainWindow, Result, SettingsControls, model, settings,
    storage::Store,
};
use arx_collaboration::Replica;
use arx_core::runtime::ServicePlugin;
use arx_relay::{Identity, LfsPointer, Snapshot, SpaceId, SpaceKey};
use arx_space::lfs_format::{auto_download, parse_auto_download_limit, parse_pointer};
#[cfg(not(target_arch = "wasm32"))]
use arx_space::lfs_policy::{CacheVerifier, cached_path, export_named, hydrate_pointer};
use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::mpsc,
};

pub fn policy_plugin() -> ServicePlugin {
    let plugin = ServicePlugin::new("attachment-policy", |ctx| {
        let limit = Limit {
            #[cfg(not(target_arch = "wasm32"))]
            backend: ctx.get::<Rc<arx_space::lfs_policy::LfsPolicy>>()?.clone(),
            #[cfg(target_arch = "wasm32")]
            backend: ctx.get::<Store>()?.clone(),
            saved: Cell::new(None),
        };
        ctx.publish(Rc::new(limit))
    })
    .provides::<Rc<Limit>>();
    #[cfg(not(target_arch = "wasm32"))]
    return plugin.requires::<Rc<arx_space::lfs_policy::LfsPolicy>>();
    #[cfg(target_arch = "wasm32")]
    plugin.requires::<Store>()
}

pub fn settings_plugin() -> ServicePlugin {
    ServicePlugin::new("attachment-settings", |ctx| {
        let limit = ctx.get::<Rc<Limit>>()?.clone();
        let binding = limit.clone();
        ctx.contribute(
            settings::ATTACHMENTS,
            settings::Section::new(20, arx_i18n::msgid!("Attachments"), move |ui| {
                wire(ui, &binding)
            })
            .with_draft(
                draft_state,
                move |ui| commit_limit(ui, &limit),
                discard_limit,
            ),
        )
    })
    .requires::<Rc<Limit>>()
    .contributes::<settings::Section>()
}

fn wire(ui: &MainWindow, limit: &Limit) {
    let controls = ui.global::<AttachmentControls>();
    let clean = draft_state(ui) == settings::DraftState::Clean;
    match limit.value() {
        Ok(value) => {
            controls.set_download_limit(value.to_string().into());
            if clean {
                restore_form(&controls, value);
            }
        }
        Err(error) => controls.set_status(error.to_string().into()),
    }
    let window = ui.as_weak();
    controls.on_edit(move |value| {
        if let Some(ui) = window.upgrade() {
            ui.global::<AttachmentControls>().set_draft_limit(value);
            ui.global::<AttachmentControls>().invoke_change();
        }
    });
    let window = ui.as_weak();
    controls.on_change(move || {
        if let Some(ui) = window.upgrade() {
            let controls = ui.global::<AttachmentControls>();
            controls.set_status(
                draft_bytes(&controls)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_default()
                    .into(),
            );
            ui.global::<SettingsControls>().invoke_refresh();
        }
    });
}

const UNITS: [u64; 3] = [1, 1024, 1024 * 1024];

fn restore_form(controls: &AttachmentControls, bytes: u64) {
    controls.set_automatic(bytes != 0);
    let unit = if bytes == 0 {
        2
    } else {
        UNITS
            .iter()
            .rposition(|u| bytes.is_multiple_of(*u))
            .unwrap_or(0)
    };
    controls.set_unit(unit as i32);
    controls.set_draft_limit(if bytes == 0 {
        "10".into()
    } else {
        (bytes / UNITS[unit]).to_string().into()
    });
    controls.set_status("".into());
}

fn draft_bytes(controls: &AttachmentControls) -> Result<u64> {
    if !controls.get_automatic() {
        return Ok(0);
    }
    let factor = UNITS
        .get(controls.get_unit() as usize)
        .ok_or(arx_i18n::tr!("Unknown size unit"))?;
    let n = controls.get_draft_limit();
    n.trim()
        .parse::<u64>()
        .ok()
        .filter(|v| *v > 0)
        .and_then(|v| v.checked_mul(*factor))
        .ok_or_else(|| arx_i18n::tr!("Enter a positive whole number in the selected unit").into())
}

fn draft_state(ui: &MainWindow) -> settings::DraftState {
    let controls = ui.global::<AttachmentControls>();
    let Ok(bytes) = draft_bytes(&controls) else {
        return settings::DraftState::Invalid;
    };
    if controls.get_download_limit() == bytes.to_string() {
        settings::DraftState::Clean
    } else {
        settings::DraftState::Valid
    }
}

fn commit_limit(ui: &MainWindow, limit: &Limit) -> Result<()> {
    let controls = ui.global::<AttachmentControls>();
    let result = draft_bytes(&controls).and_then(|bytes| {
        limit
            .set(bytes)
            .map_err(|error| arx_i18n::tr!("Could not save the limit · {error}"; error))?;
        Ok(bytes)
    });
    match result {
        Ok(bytes) => {
            let value: slint::SharedString = bytes.to_string().into();
            controls.set_download_limit(value.clone());
            restore_form(&controls, bytes);
            Ok(())
        }
        Err(error) => {
            controls.set_status(error.to_string().into());
            Err(error)
        }
    }
}

fn discard_limit(ui: &MainWindow) {
    let controls = ui.global::<AttachmentControls>();
    if let Ok(bytes) = read_limit(&controls.get_download_limit()) {
        restore_form(&controls, bytes);
    }
}

pub struct Limit {
    #[cfg(not(target_arch = "wasm32"))]
    backend: Rc<arx_space::lfs_policy::LfsPolicy>,
    #[cfg(target_arch = "wasm32")]
    backend: Store,
    saved: Cell<Option<u64>>,
}

impl Limit {
    pub fn value(&self) -> Result<u64> {
        if let Some(value) = self.saved.get() {
            return Ok(value);
        }
        let value = self.read()?;
        self.saved.set(Some(value));
        Ok(value)
    }

    fn set(&self, bytes: u64) -> Result<()> {
        self.write(bytes)?;
        self.saved.set(Some(bytes));
        Ok(())
    }

    fn read(&self) -> Result<u64> {
        #[cfg(not(target_arch = "wasm32"))]
        return self
            .backend
            .max_bytes()
            .map_err(|error| error.to_string().into());
        #[cfg(target_arch = "wasm32")]
        {
            let raw = self
                .backend
                .browser()?
                .get_item("arxhub.slint-demo.attachment-limit")
                .map_err(|_| arx_i18n::tr!("Could not read the attachment limit"))?;
            raw.as_deref().map_or(Ok(0), read_limit)
        }
    }

    fn write(&self, bytes: u64) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        return self
            .backend
            .set(bytes)
            .map_err(|error| error.to_string().into());
        #[cfg(target_arch = "wasm32")]
        self.backend
            .browser()?
            .set_item("arxhub.slint-demo.attachment-limit", &bytes.to_string())
            .map_err(|_| arx_i18n::tr!("Could not save the attachment limit").into())
    }
}

fn read_limit(raw: &str) -> Result<u64> {
    parse_auto_download_limit(raw)
        .map_err(|_| arx_i18n::tr!("Enter a nonnegative byte count").into())
}

pub(crate) struct CacheLocation {
    #[cfg(not(target_arch = "wasm32"))]
    pub space: SpaceId,
    pub pointer: LfsPointer,
    pub key: String,
}

impl CacheLocation {
    pub fn new(space: SpaceId, identity: &Identity, pointer: LfsPointer) -> Result<Self> {
        let scope = serde_json::to_vec(&(space, identity.member(), pointer))?;
        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            space,
            pointer,
            key: format!("{:x}", Sha256::digest(scope)),
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn shared_cache() -> Result<web_sys::Cache> {
    use wasm_bindgen::JsCast;
    let win = web_sys::window().ok_or(arx_i18n::tr!("Browser window not found"))?;
    wasm_bindgen_futures::JsFuture::from(
        win.caches()
            .map_err(|_| arx_i18n::tr!("Attachment storage unavailable"))?
            .open("arxhub-attachments-v1"),
    )
    .await
    .map_err(|_| arx_i18n::tr!("Could not open attachment storage"))?
    .dyn_into()
    .map_err(|_| arx_i18n::tr!("Invalid attachment storage").into())
}

#[derive(Clone)]
struct Item {
    id: String,
    name: String,
    key: String,
    pointer: LfsPointer,
}

pub struct Connection<'a> {
    pub relay: &'a str,
    pub space: SpaceId,
    pub identity: &'a Identity,
    pub snapshot: Option<&'a Snapshot>,
}

struct Job {
    key: String,
    download: bool,
    result: mpsc::Receiver<std::result::Result<(bool, String), String>>,
}

pub struct Attachments {
    #[cfg(not(target_arch = "wasm32"))]
    store: Store,
    #[cfg(not(target_arch = "wasm32"))]
    verifier: std::sync::Arc<CacheVerifier>,
    items: Vec<Item>,
    local: BTreeSet<String>,
    checked: BTreeSet<String>,
    retry_after: BTreeMap<String, u64>,
    ticks: u64,
    limit: u64,
    job: Option<Job>,
}

impl Attachments {
    pub fn new(_store: Store) -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            store: _store,
            #[cfg(not(target_arch = "wasm32"))]
            verifier: Default::default(),
            items: Vec::new(),
            local: BTreeSet::new(),
            checked: BTreeSet::new(),
            retry_after: BTreeMap::new(),
            ticks: 0,
            limit: 0,
            job: None,
        }
    }

    pub fn refresh(
        &mut self,
        ui: &MainWindow,
        replica: &Replica,
        connection: &Connection<'_>,
    ) -> Result<()> {
        self.items = replica
            .objects()?
            .into_iter()
            .filter(|object| object.format == "arxlfs")
            .filter_map(|object| {
                let pointer = parse_pointer(&replica.file(&object.id).ok()?).ok()?;
                let name = object.path.strip_suffix(".arxlfs")?.rsplit('/').next()?;
                // The cache name is derived from the verified pointer and enrolled profile.
                let key = CacheLocation::new(connection.space, connection.identity, pointer)
                    .ok()?
                    .key;
                Some(Item {
                    id: object.id,
                    name: name.into(),
                    key,
                    pointer,
                })
            })
            .collect();
        self.render(ui);
        Ok(())
    }

    fn render(&self, ui: &MainWindow) {
        let mut count = 0;
        ui.set_attachments(model(
            self.items
                .iter()
                .map(|item| {
                    let available = self.local.contains(&item.key);
                    count += i32::from(available);
                    AttachmentRow {
                        id: item.id.as_str().into(),
                        name: item.name.as_str().into(),
                        detail: arx_i18n::tr!("{size} · {availability}";
                            arx_i18n::tr_n!("{count} byte",item.pointer.bytes()),
                            if available {
                                arx_i18n::tr!("on this device")
                            } else {
                                arx_i18n::tr!("link only")
                            }
                        )
                        .into(),
                        available,
                    }
                })
                .collect(),
        ));
        ui.set_attachment_local(count);
        ui.set_attachment_busy(self.job.as_ref().is_some_and(|job| job.download));
    }

    pub fn manual(&mut self, ui: &MainWindow, connection: &Connection<'_>, id: &str) -> Result<()> {
        if self.job.as_ref().is_some_and(|job| job.download) {
            return Err(arx_i18n::tr!("Wait for the download to finish").into());
        }
        let item = self
            .items
            .iter()
            .find(|item| item.id == id)
            .ok_or(arx_i18n::tr!("Attachment unavailable"))?
            .clone();
        self.start(ui, connection, item, true, true)
    }

    pub fn local_count(&self) -> usize {
        self.local.len()
    }

    pub fn downloading(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.download)
    }

    pub fn poll(
        &mut self,
        ui: &MainWindow,
        connection: &Connection<'_>,
        download_limit: impl FnOnce() -> Result<u64>,
    ) -> Result<()> {
        self.ticks = self.ticks.saturating_add(1);
        self.retry_after
            .retain(|_, deadline| *deadline > self.ticks);
        if let Some(job) = &self.job {
            let result = match job.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(arx_i18n::tr!("Download interrupted").into())
                }
            };
            let job = self.job.take().expect("LFS job just polled");
            self.checked.insert(job.key.clone());
            match result {
                Ok((available, message)) => {
                    if available {
                        self.local.insert(job.key);
                    } else {
                        self.local.remove(&job.key);
                    }
                    if job.download {
                        ui.set_attachment_status(message.into());
                    }
                }
                Err(error) => {
                    self.local.remove(&job.key);
                    if job.download {
                        ui.set_attachment_status(error.into());
                    }
                }
            }
            self.render(ui);
        }

        let limit = download_limit()?;
        if self.limit != limit {
            self.limit = limit;
            self.retry_after.clear();
        }
        // Check for external changes to verified native files after each pass.
        #[cfg(not(target_arch = "wasm32"))]
        if self.ticks.is_multiple_of(30)
            && self
                .items
                .iter()
                .all(|item| self.checked.contains(&item.key))
        {
            self.checked.clear();
        }
        if let Some(item) = self
            .items
            .iter()
            .find(|item| {
                !self.local.contains(&item.key)
                    && !self.retry_after.contains_key(&item.key)
                    && auto_download(item.pointer.bytes(), limit)
                    && connection.snapshot.is_some()
            })
            .cloned()
        {
            // Twelve 700ms polls leave room for reconnect without hammering the relay.
            self.retry_after
                .insert(item.key.clone(), self.ticks.saturating_add(12));
            self.start(ui, connection, item, true, false)?;
        } else if let Some(item) = self
            .items
            .iter()
            .find(|item| !self.checked.contains(&item.key))
            .cloned()
        {
            self.start(ui, connection, item, false, false)?;
        }
        Ok(())
    }

    fn start(
        &mut self,
        ui: &MainWindow,
        connection: &Connection<'_>,
        item: Item,
        download: bool,
        manual: bool,
    ) -> Result<()> {
        let key = if download {
            connection
                .snapshot
                .map(|snapshot| connection.identity.open_keys(connection.space, snapshot))
                .transpose()?
                .into_iter()
                .flatten()
                .find(|key| key.epoch() == item.pointer.epoch())
        } else {
            None
        };
        let (sender, receiver) = mpsc::channel();
        transfer(
            self,
            connection,
            key,
            item.clone(),
            download,
            manual,
            sender,
        );
        self.job = Some(Job {
            key: item.key,
            download,
            result: receiver,
        });
        if download {
            ui.set_attachment_status(arx_i18n::tr!("Downloading attachment…").into());
        }
        self.render(ui);
        Ok(())
    }
}

type Reply = mpsc::Sender<std::result::Result<(bool, String), String>>;

#[cfg(not(target_arch = "wasm32"))]
fn target_file(store: &Store, item: &Item) -> std::path::PathBuf {
    let name = if item.name.is_empty()
        || item.name.contains(['/', '\\', ':', '\0'])
        || matches!(item.name.as_str(), "." | "..")
    {
        "attachment"
    } else {
        &item.name
    };
    store.dir.join("attachments").join(&item.key).join(name)
}

#[cfg(not(target_arch = "wasm32"))]
fn transfer(
    attachments: &Attachments,
    connection: &Connection<'_>,
    key: Option<SpaceKey>,
    item: Item,
    download: bool,
    manual: bool,
    reply: Reply,
) {
    let cache = attachments.store.dir.join("device").join("lfs-cache");
    let export = target_file(&attachments.store, &item);
    let verifier = attachments.verifier.clone();
    let relay = connection.relay.to_owned();
    let identity = Identity::import_secret(connection.identity.export_secret());
    let space = connection.space;
    std::thread::spawn(move || {
        let result = (|| -> arx_space::Result<_> {
            let existing = if manual {
                cached_path(&cache, space, item.pointer)?
            } else {
                verifier.cached_path(&cache, space, item.pointer)?
            };
            if existing.is_none() {
                if !download {
                    return Ok((false, String::new()));
                }
                let key = key.ok_or(arx_i18n::tr!(
                    "Attachment key unavailable. Connect to the relay."
                ))?;
                let client = arx_relay::LfsClient::new(&relay, &identity, space);
                hydrate_pointer(&cache, space, item.pointer, &client, &key)?;
            }
            Ok((
                true,
                if manual {
                    let path = export_named(&cache, space, item.pointer, &export)?;
                    arx_i18n::tr!("File on this device: {}", path.display())
                } else {
                    String::new()
                },
            ))
        })()
        .map_err(|error| error.to_string());
        let _ = reply.send(result);
    });
}

#[cfg(target_arch = "wasm32")]
fn transfer(
    _: &Attachments,
    connection: &Connection<'_>,
    key: Option<SpaceKey>,
    item: Item,
    download: bool,
    manual: bool,
    reply: Reply,
) {
    let relay = connection.relay.to_owned();
    let identity = Identity::import_secret(connection.identity.export_secret());
    let space = connection.space;
    wasm_bindgen_futures::spawn_local(async move {
        use wasm_bindgen::JsCast;
        use wasm_bindgen_futures::JsFuture;
        let result = async {
            let win = web_sys::window().ok_or(arx_i18n::tr!("Browser window unavailable"))?;
            let cache = shared_cache().await.map_err(|e| e.to_string())?;
            let locator = format!("/.arxhub-attachment/{}", item.key);
            let cached = JsFuture::from(cache.match_with_str(&locator))
                .await
                .ok()
                .and_then(|response| response.dyn_into::<web_sys::Response>().ok());
            if !download {
                return Ok((cached.is_some(), String::new()));
            }
            let (blob, available) = if let Some(cached) = cached {
                if !manual {
                    return Ok((true, String::new()));
                }
                let blob = JsFuture::from(
                    cached
                        .blob()
                        .map_err(|_| arx_i18n::tr!("Could not open attachment"))?,
                )
                .await
                .map_err(|_| arx_i18n::tr!("Could not read attachment"))?
                .dyn_into::<web_sys::Blob>()
                .map_err(|_| arx_i18n::tr!("Invalid attachment body"))?;
                (blob, true)
            } else {
                let key = key.ok_or(arx_i18n::tr!(
                    "Attachment key unavailable. Connect to the relay."
                ))?;
                let blob = arx_space::web::download_blob(
                    &cache,
                    &relay,
                    &identity,
                    space,
                    &key,
                    item.pointer,
                )
                .await?;
                let response = web_sys::Response::new_with_opt_blob(Some(&blob))
                    .map_err(|_| arx_i18n::tr!("Could not save attachment"))?;
                let available = JsFuture::from(cache.put_with_str(&locator, &response))
                    .await
                    .is_ok();
                if !available && !manual {
                    return Err(arx_i18n::tr!("Attachment storage is full").into());
                }
                (blob, available)
            };
            if manual {
                let url = web_sys::Url::create_object_url_with_blob(&blob)
                    .map_err(|_| arx_i18n::tr!("Could not prepare download"))?;
                let doc = win
                    .document()
                    .ok_or(arx_i18n::tr!("Browser document unavailable"))?;
                let anchor = doc
                    .create_element("a")
                    .map_err(|_| arx_i18n::tr!("Could not prepare link"))?
                    .dyn_into::<web_sys::HtmlAnchorElement>()
                    .map_err(|_| arx_i18n::tr!("Could not open link"))?;
                anchor.set_href(&url);
                anchor.set_download(&item.name);
                anchor.click();
                let cleanup = wasm_bindgen::closure::Closure::once_into_js(move || {
                    let _ = web_sys::Url::revoke_object_url(&url);
                });
                let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                    cleanup.unchecked_ref(),
                    1000,
                );
            }
            Ok::<_, String>((
                available,
                if manual {
                    arx_i18n::tr!("Copy sent to browser").into()
                } else {
                    String::new()
                },
            ))
        }
        .await;
        let _ = reply.send(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_threshold_includes_the_limit_but_zero_is_on_demand_only() -> Result<()> {
        assert_eq!(read_limit(" 42 ")?, 42);
        assert_eq!(read_limit("4294967296")?, 1_u64 << 32);
        assert!(read_limit("-1").is_err());
        assert!(!auto_download(0, 0));
        assert!(auto_download(42, 42));
        assert!(!auto_download(43, 42));
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn same_length_legacy_file_is_retained_but_not_reported_available() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            dir: tmp.path().into(),
        };
        let identity = Identity::generate()?;
        let space = SpaceId::generate(identity.member())?;
        let pointer = format!("arx-lfs-v1:{}:1:4", "11".repeat(32)).parse()?;
        let item = Item {
            id: "one".into(),
            name: "example".into(),
            key: "key".into(),
            pointer,
        };
        let legacy = target_file(&store, &item);
        std::fs::create_dir_all(legacy.parent().unwrap())?;
        std::fs::write(&legacy, b"fake")?;

        let attachments = Attachments::new(store);
        let connection = Connection {
            relay: "",
            space,
            identity: &identity,
            snapshot: None,
        };
        let (send, receive) = mpsc::channel();
        transfer(&attachments, &connection, None, item, false, false, send);
        assert_eq!(
            receive.recv_timeout(std::time::Duration::from_secs(2))??,
            (false, String::new())
        );
        assert_eq!(std::fs::read(legacy)?, b"fake");
        Ok(())
    }
}
