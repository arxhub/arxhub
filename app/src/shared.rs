#[path = "shared_cache.rs"]
mod cache;
#[path = "shared_catalog.rs"]
mod catalog;

use crate::attachments::{Attachments, Connection, Limit};
use crate::{BlockRow, FieldRow, InlineRun, MainWindow, Result, field, model, storage::Store};
use arx_collaboration::{FormatRegistry, Kind, Replica};
use arx_core::{Extensions, runtime::ServicePlugin};
use arx_relay::{ClientProfile, Identity, Response, SignedRequest, Snapshot, SpaceId};
use arx_space::RemoteSpace;
use cache::{SharedCache, guard_browser_exit};
use serde_json::Value;
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    rc::Rc,
    sync::mpsc,
};

pub struct SharedUi(Store, FormatRegistry);

type DrawSharedBlock = fn(&Replica, SharedBlock<'_>) -> Result<(String, Vec<FieldRow>)>;

#[derive(Clone, Copy)]
pub struct SharedBlockHandlers {
    pub draw: DrawSharedBlock,
    pub edit: fn(&mut Replica, SharedBlock<'_>, &str, &str) -> Result<()>,
}

pub struct SharedBlock<'a> {
    pub note: &'a str,
    pub plugins: &'a Value,
    pub item: &'a arx_collaboration::NoteBlock,
    pub(crate) style: BlockStyle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockStyle {
    Local,
    Shared,
}

pub type SharedViews = BTreeMap<&'static str, SharedBlockHandlers>;

pub fn views(extensions: &Extensions) -> SharedViews {
    extensions
        .contributions()
        .map(|(kind, handlers)| (kind, *handlers))
        .collect()
}

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("shared", |ctx| {
        let store = ctx.get::<Store>()?.clone();
        let formats = ctx.get::<FormatRegistry>()?.clone();
        ctx.contribute("shared", SharedUi(store, formats))
    })
    .requires::<Store>()
    .requires::<FormatRegistry>()
    .requires::<Rc<Limit>>()
    .contributes::<SharedUi>()
}

struct SharedSession {
    relay: String,
    space: SpaceId,
    identity: Identity,
    local: Replica,
    delivered: BTreeSet<String>,
    outgoing: VecDeque<SignedRequest>,
    request: Option<mpsc::Receiver<std::result::Result<Response, String>>>,
    ready: bool,
    writable: bool,
    cache: Option<SharedCache>,
    cache_dirty: bool,
    snapshot: Option<Snapshot>,
    offline: bool,
    attachments: Attachments,
}

impl SharedSession {
    #[cfg(not(target_arch = "wasm32"))]
    fn new(profile: ClientProfile, store: Store, formats: FormatRegistry, _: bool) -> Result<Self> {
        let identity = Identity::import_secret(profile.identity);
        let attachments = Attachments::new(store.clone());
        let cache = SharedCache::new(store, &profile.relay, profile.space, &identity)?;
        Self::open(
            profile.relay,
            profile.space,
            identity,
            formats,
            Some(cache),
            attachments,
        )
    }

    #[cfg(target_arch = "wasm32")]
    async fn new(
        profile: ClientProfile,
        store: Store,
        formats: FormatRegistry,
        keep: bool,
    ) -> Result<Self> {
        let identity = Identity::import_secret(profile.identity);
        let attachments = Attachments::new(store.clone());
        let cache = if keep {
            Some(SharedCache::new(store, &profile.relay, profile.space, &identity).await?)
        } else {
            None
        };
        Self::open(
            profile.relay,
            profile.space,
            identity,
            formats,
            cache,
            attachments,
        )
    }

    fn open(
        relay: String,
        space: SpaceId,
        identity: Identity,
        formats: FormatRegistry,
        cache: Option<SharedCache>,
        attachments: Attachments,
    ) -> Result<Self> {
        let saved = cache
            .as_ref()
            .map(|cache| cache.load(formats.clone()))
            .transpose()?
            .flatten();
        let ready = saved.is_some();
        let (local, delivered) =
            saved.unwrap_or_else(|| (Replica::with_formats(formats), BTreeSet::new()));
        Ok(Self {
            relay,
            space,
            identity,
            local,
            delivered,
            outgoing: VecDeque::new(),
            request: None,
            ready,
            writable: ready,
            cache,
            cache_dirty: false,
            snapshot: None,
            offline: false,
            attachments,
        })
    }

    fn poll(&mut self) -> Result<bool> {
        self.persist()?;
        let mut refreshed = false;
        if let Some(request) = &self.request {
            let result = match request.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return Ok(false),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(arx_i18n::tr!("Request interrupted").into())
                }
            };
            self.request = None;
            match result {
                Ok(Response::Snapshot(snapshot)) => {
                    let mut remote = RemoteSpace::open_with_formats(
                        &self.identity,
                        self.space,
                        &snapshot,
                        self.local.formats().clone(),
                    )
                    .map_err(|error| error.to_string())?;
                    let delivered = remote
                        .replica
                        .history()
                        .into_iter()
                        .map(|revision| revision.id.to_string())
                        .collect();
                    let previous = self.local.heads();
                    self.outgoing = remote
                        .pending(&mut self.local, &self.identity, self.space)
                        .map_err(|error| error.to_string())?
                        .into();
                    self.cache_dirty |= !self.ready
                        || self.delivered != delivered
                        || previous != self.local.heads();
                    self.delivered = delivered;
                    self.persist()?;
                    self.ready = true;
                    self.writable = snapshot.members.contains(&self.identity.member());
                    self.snapshot = Some(snapshot);
                    self.offline = false;
                    refreshed = true;
                }
                Ok(Response::Accepted) => (),
                Ok(_) => return Err(arx_i18n::tr!("Unexpected relay response").into()),
                Err(error) => {
                    // Re-pull before signing a retry: the relay may already have accepted the update.
                    self.outgoing.clear();
                    if error == arx_relay::Error::Unauthorized.to_string() {
                        self.writable = false;
                        self.snapshot = None;
                    }
                    return Err(error.into());
                }
            }
        }

        let requests = if self.outgoing.is_empty() {
            vec![self.identity.pull(self.space)?]
        } else {
            // Preserve causal order while letting a group of keystrokes leave in one poll.
            self.outgoing.drain(..self.outgoing.len().min(32)).collect()
        };
        let (sender, receiver) = mpsc::channel();
        send(self.relay.clone(), requests, sender);
        self.request = Some(receiver);
        Ok(refreshed)
    }

    fn persist_edit(&mut self) -> Result<()> {
        self.cache_dirty = true;
        self.persist()
    }

    fn needs_exit_guard(&mut self) -> bool {
        self.cache_dirty
            || (self.cache.is_none()
                && self
                    .local
                    .history()
                    .iter()
                    .any(|revision| !self.delivered.contains(&revision.id.to_string())))
    }

    fn persist(&mut self) -> Result<()> {
        if self.cache_dirty {
            if let Some(cache) = &self.cache {
                cache.save(&mut self.local, &self.delivered)?;
            }
            self.cache_dirty = false;
        }
        Ok(())
    }

    fn delivery_status(&mut self) -> DeliveryStatus {
        if !self.ready {
            return DeliveryStatus {
                message: if self.offline {
                    arx_i18n::tr!("Relay unavailable")
                } else {
                    arx_i18n::tr!("Connecting…")
                }
                .into(),
                active: true,
            };
        }
        let pending = self
            .local
            .history()
            .iter()
            .filter(|change| !self.delivered.contains(&change.id.to_string()))
            .count();
        let message = if !self.writable {
            arx_i18n::tr!("Write access revoked · pending delivery: {pending}"; pending)
        } else if pending == 0 {
            if self.offline {
                arx_i18n::tr!("Relay unavailable · no pending changes")
            } else {
                arx_i18n::tr!("All changes delivered")
            }
            .into()
        } else {
            let cache = if self.cache_dirty {
                arx_i18n::tr!("Copy not saved")
            } else if self.cache.is_some() {
                arx_i18n::tr!("Copy available on this device")
            } else {
                arx_i18n::tr!("Changes only in this session")
            };
            arx_i18n::tr!("Pending delivery: {pending} · {cache}"; pending, cache)
        };
        DeliveryStatus {
            message,
            active: !self.writable || self.offline || pending > 0,
        }
    }

    fn refresh(
        &mut self,
        ui: &MainWindow,
        views: &SharedViews,
        attachment_rows: bool,
    ) -> Result<()> {
        if attachment_rows {
            self.attachments.refresh(
                ui,
                &self.local,
                &Connection {
                    relay: &self.relay,
                    space: self.space,
                    identity: &self.identity,
                    snapshot: self.snapshot.as_ref(),
                },
            )?;
        }
        ui.set_shared_can_undo(self.writable && self.local.can_undo_local());
        ui.set_shared_status(self.delivery_status().message.into());
        let history = self.local.history();
        ui.set_shared_changes(model(
            history
                .into_iter()
                .rev()
                .map(|revision| {
                    let state = if self.delivered.contains(&revision.id.to_string()) {
                        arx_i18n::tr!("Delivered")
                    } else {
                        arx_i18n::tr!("Pending delivery")
                    };
                    format!("{} · {}", state, change_label(&revision.message)).into()
                })
                .collect(),
        ));

        let Some(note) = self
            .local
            .objects()?
            .into_iter()
            .find(|object| object.kind == Kind::Arx)
        else {
            ui.set_shared_heading(arx_i18n::tr!("Shared note has not been created yet").into());
            ui.set_shared_blocks(model(vec![]));
            return Ok(());
        };
        ui.set_shared_heading(note.path.into());
        update_blocks(
            ui,
            project_blocks(&self.local, &note.id, views, BlockStyle::Shared)?,
        );
        Ok(())
    }
}

fn parse_profile(raw: &str) -> Result<ClientProfile> {
    let profile: ClientProfile = serde_json::from_str(raw)
        .map_err(|_| arx_i18n::tr!("Enter the participant profile JSON"))?;
    if !(profile.relay.starts_with("https://") || profile.relay.starts_with("http://")) {
        return Err(arx_i18n::tr!("Relay address must use HTTP or HTTPS").into());
    }
    Ok(profile)
}

pub(crate) fn project_blocks(
    replica: &Replica,
    note: &str,
    views: &SharedViews,
    style: BlockStyle,
) -> Result<Vec<BlockRow>> {
    let contents = replica.note_contents(note)?;
    let structure = crate::structures::Structure::new(&contents.blocks);
    contents
        .blocks
        .iter()
        .filter(|block| !structure.hidden(block))
        .map(|block| {
            if block.kind == "table" {
                return structure.table(note, block);
            }
            let mut row = project_block(replica, note, &contents.plugins, block, views, style)?;
            structure.decorate(note, block, &mut row);
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()
        .map(crate::structures::layout_columns)
}

pub(crate) fn project_block(
    replica: &Replica,
    note: &str,
    plugins: &Value,
    block: &arx_collaboration::NoteBlock,
    views: &SharedViews,
    style: BlockStyle,
) -> Result<BlockRow> {
    let kind = block.kind.as_str();
    if kind == "live_block" && views.contains_key(kind) {
        return Ok(
            crate::documents::live_projection(replica, note, block, views, style).unwrap_or_else(
                |error| BlockRow {
                    id: serde_json::to_string(&(note, &block.id))
                        .expect("string pair")
                        .into(),
                    kind: kind.into(),
                    extension_view: true,
                    label: error.to_string().into(),
                    ..Default::default()
                },
            ),
        );
    }
    let (label, rows) = if block.editable_text && matches!(kind, "paragraph" | "heading") {
        (
            String::new(),
            vec![FieldRow {
                fields: model(vec![field(
                    "text",
                    if kind == "heading" {
                        arx_i18n::tr!("Heading")
                    } else {
                        arx_i18n::tr!("Paragraph")
                    },
                    &block.text,
                )]),
            }],
        )
    } else if let Some(handler) = views.get(kind) {
        (handler.draw)(
            replica,
            SharedBlock {
                note,
                plugins,
                item: block,
                style,
            },
        )
        .unwrap_or_else(|error| (error.to_string(), vec![]))
    } else {
        let label = if style == BlockStyle::Shared {
            block.raw["attrs"]["path"].as_str().unwrap_or(kind)
        } else {
            kind
        };
        (label.into(), vec![])
    };
    Ok(BlockRow {
        id: serde_json::to_string(&(note, &block.id))?.into(),
        kind: kind.into(),
        extension_view: views.contains_key(kind),
        heading_level: block.raw["attrs"]["level"]
            .as_u64()
            .unwrap_or(1)
            .clamp(1, 6) as i32,
        label: label.into(),
        rows: model(rows),
        runs: if block.editable_text && kind == "code_block" {
            crate::text_editors::source_runs(
                block.raw["attrs"]["language"].as_str().unwrap_or_default(),
                &block.text,
            )
        } else if block.editable_text && matches!(kind, "paragraph" | "heading") {
            inline_runs(&block.raw)
        } else {
            Default::default()
        },
        paragraph_position: if block.editable_text && kind == "paragraph" {
            match block.path.as_slice() {
                [index] => i32::try_from(index + 1).unwrap_or_default(),
                _ => 0,
            }
        } else {
            0
        },
        ..Default::default()
    })
}

pub(super) fn web_link(href: &str) -> bool {
    (href.starts_with("https://") || href.starts_with("http://"))
        && !href.chars().any(|c| c.is_control())
}

pub(super) fn inline_runs(block: &Value) -> slint::ModelRc<InlineRun> {
    let Some(content) = block["content"].as_array() else {
        return Default::default();
    };
    let mut formatted = false;
    let mut runs = Vec::new();
    let mut link_number = 0;
    for node in content {
        let text = if node["type"] == "hard_break" {
            "\n"
        } else if let Some(text) = node["text"].as_str() {
            text
        } else {
            continue;
        };
        let mut run = InlineRun {
            text: text.into(),
            ..Default::default()
        };
        for mark in node["marks"].as_array().into_iter().flatten() {
            let flag = match mark["type"].as_str() {
                Some("strong") => &mut run.bold,
                Some("em") => &mut run.italic,
                Some("strike") => &mut run.strike,
                Some("underline") => &mut run.underline,
                Some("highlight") => &mut run.highlight,
                Some("link") => {
                    if mark["attrs"]["href"]
                        .as_str()
                        .is_some_and(|href| href.starts_with('/'))
                    {
                        link_number += 1;
                        run.link_number = link_number;
                    } else if let Some(href) =
                        mark["attrs"]["href"].as_str().filter(|href| web_link(href))
                    {
                        run.external_url = href.into();
                    }
                    &mut run.link
                }
                Some("inline_math") => &mut run.formula,
                Some("code") => &mut run.code,
                _ => continue,
            };
            *flag = true;
            formatted = true;
        }
        runs.push(run);
    }
    if formatted {
        model(runs)
    } else {
        Default::default()
    }
}

pub(crate) fn edit_block(
    replica: &mut Replica,
    id: &str,
    key: &str,
    value: &str,
    views: &SharedViews,
    style: BlockStyle,
) -> Result<()> {
    let (note, id): (String, String) = serde_json::from_str(id)?;
    if key == "toggle-task" {
        replica.execute_block(
            &note,
            arx_collaboration::BlockCommand::Context {
                action: arx_collaboration::StructuralAction::ToggleTask,
                selection: arx_collaboration::BlockSelection::Text {
                    block: id,
                    start: 0,
                    end: 0,
                },
            },
        )?;
        return Ok(());
    }
    if key == "checked" {
        let task = replica
            .open_note_block(&note, &id)?
            .ok_or(arx_i18n::tr!("Block unavailable"))?;
        if task.kind != "task_item" {
            return Err(arx_i18n::tr!("Command unavailable").into());
        }
        replica.execute_block(
            &note,
            arx_collaboration::BlockCommand::SetAttributes {
                block: id,
                attrs: [("checked".into(), serde_json::json!(value == "true"))]
                    .into_iter()
                    .collect(),
            },
        )?;
        return Ok(());
    }
    let contents = replica.note_contents(&note)?;
    let block = contents
        .blocks
        .iter()
        .find(|block| block.id == id)
        .ok_or(arx_i18n::tr!("Block unavailable"))?;
    if block.editable_text
        && matches!(block.kind.as_str(), "heading" | "paragraph")
        && key == "text"
    {
        return Ok(replica.edit_text_block_by_id(&note, &id, value)?);
    }
    let handler = views
        .get(block.kind.as_str())
        .ok_or(arx_i18n::tr!("Block unavailable"))?;
    (handler.edit)(
        replica,
        SharedBlock {
            note: &note,
            plugins: &contents.plugins,
            item: block,
            style,
        },
        key,
        value,
    )
}

fn change_label(message: &str) -> &str {
    match message {
        "add object" => arx_i18n::tr!("Object added"),
        "link objects" => arx_i18n::tr!("Link added"),
        "rename object" => arx_i18n::tr!("Object renamed"),
        "edit paragraph" => arx_i18n::tr!("Paragraph edited"),
        "edit cell" => arx_i18n::tr!("Cell edited"),
        "insert row" => arx_i18n::tr!("Row inserted"),
        "restore paragraph" => arx_i18n::tr!("Paragraph restored"),
        "restore cell" => arx_i18n::tr!("Cell restored"),
        _ => arx_i18n::tr!("Document changed"),
    }
}

fn update_blocks(ui: &MainWindow, blocks: Vec<BlockRow>) {
    let existing = ui.get_shared_blocks();
    let next = model(blocks);
    if !sync_block_rows(&existing, &next) {
        ui.set_shared_blocks(next);
    }
}

pub(super) fn sync_block_rows(
    old: &slint::ModelRc<BlockRow>,
    next: &slint::ModelRc<BlockRow>,
) -> bool {
    old.row_count() == next.row_count()
        && old
            .iter()
            .zip(next.iter())
            .enumerate()
            .all(|(index, (a, mut b))| {
                if a.collapsed != b.collapsed
                    || a.table_full_width != b.table_full_width
                    || a.extension_view != b.extension_view
                    || a.id != b.id
                    || a.kind != b.kind
                    || a.label != b.label
                    || !sync_fields(&a.rows, &b.rows)
                {
                    return false;
                }
                let same_table = crate::structures::sync_table(&a.table_rows, &b.table_rows);
                if same_table {
                    b.table_rows = a.table_rows.clone();
                }
                if a.kind == "live_block"
                    && a.live_children
                        .iter()
                        .map(|p| p.id)
                        .eq(b.live_children.iter().map(|p| p.id))
                {
                    for (i, (old, next)) in a
                        .live_children
                        .iter()
                        .zip(b.live_children.iter())
                        .enumerate()
                    {
                        if old.text != next.text || !old.runs.iter().eq(next.runs.iter()) {
                            a.live_children.set_row_data(i, next);
                        }
                    }
                    b.live_children = a.live_children.clone();
                }
                if a.live_source != b.live_source
                    || a.live_revision != b.live_revision
                    || a.live_kind != b.live_kind
                    || !a.runs.iter().eq(b.runs.iter())
                    || a.paragraph_position != b.paragraph_position
                    || a.paragraph_text != b.paragraph_text
                    || a.paragraph_formatted != b.paragraph_formatted
                    || a.paragraphs.row_count() != b.paragraphs.row_count()
                    || !a.paragraphs.iter().zip(b.paragraphs.iter()).all(|(a, b)| {
                        a.id == b.id && a.text == b.text && a.runs.iter().eq(b.runs.iter())
                    })
                    || a.drag_scope != b.drag_scope
                    || a.section_depth != b.section_depth
                    || a.column_group != b.column_group
                    || a.column_index != b.column_index
                    || a.column_id != b.column_id
                    || a.column_weight != b.column_weight
                    || !a.column_ranges.iter().eq(b.column_ranges.iter())
                    || a.container_handle != b.container_handle
                    || a.quote_id != b.quote_id
                    || a.quote_depth != b.quote_depth
                    || a.callout != b.callout
                    || a.indent != b.indent
                    || a.marker != b.marker
                    || a.task_block != b.task_block
                    || a.task != b.task
                    || !a.table_targets.iter().eq(b.table_targets.iter())
                    || !a.table_links.iter().eq(b.table_links.iter())
                    || !same_table
                {
                    b.rows = a.rows;
                    old.set_row_data(index, b);
                }
                true
            })
}

pub(super) fn sync_fields(old: &slint::ModelRc<FieldRow>, next: &slint::ModelRc<FieldRow>) -> bool {
    old.row_count() == next.row_count()
        && old.iter().zip(next.iter()).all(|(a, b)| {
            a.fields.row_count() == b.fields.row_count()
                && a.fields
                    .iter()
                    .zip(b.fields.iter())
                    .enumerate()
                    .all(|(i, (old, new))| {
                        if old.key != new.key {
                            return false;
                        }
                        if old != new {
                            a.fields.set_row_data(i, new);
                        }
                        true
                    })
        })
}

pub(crate) struct AttachmentUpload {
    pub relay: String,
    pub identity: Identity,
    pub space: SpaceId,
    pub key: arx_relay::SpaceKey,
}

#[derive(Clone, Debug)]
pub struct SharedSpaceEntry {
    pub id: String,
    pub name: String,
    pub ready: bool,
    pub writable: bool,
}

pub struct DeliveryStatus {
    pub message: String,
    pub active: bool,
}

#[derive(Clone)]
pub struct SharedSpaces(Rc<RefCell<Connections>>);

struct Connections {
    store: Store,
    known: BTreeSet<String>,
    sessions: BTreeMap<String, SharedSession>,
    active: Option<String>,
    downloading: Option<String>,
    rendered: Option<String>,
    listener: Option<Rc<dyn Fn()>>,
}

impl Connections {
    fn update_exit_guard(&mut self) {
        guard_browser_exit(
            self.sessions
                .values_mut()
                .any(SharedSession::needs_exit_guard),
        );
    }
}

impl SharedSpaces {
    fn new(store: Store, known: BTreeSet<String>) -> Self {
        Self(Rc::new(RefCell::new(Connections {
            store,
            known,
            sessions: BTreeMap::new(),
            active: None,
            downloading: None,
            rendered: None,
            listener: None,
        })))
    }

    pub fn entries(&self) -> Vec<SharedSpaceEntry> {
        let state = self.0.borrow();
        let ids = state
            .known
            .iter()
            .chain(state.sessions.keys())
            .collect::<BTreeSet<_>>();
        ids.into_iter()
            .map(|id| {
                let session = state.sessions.get(id);
                SharedSpaceEntry {
                    id: id.clone(),
                    name: arx_i18n::tr!("Space {}", &id[..8]),
                    ready: session.is_some_and(|session| session.ready),
                    writable: session.is_some_and(|session| session.writable),
                }
            })
            .collect()
    }

    pub fn on_change(&self, callback: impl Fn() + 'static) {
        self.0.borrow_mut().listener = Some(Rc::new(callback));
    }

    fn notify(&self) {
        let callback = self.0.borrow().listener.clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    pub fn set_active(&self, id: &str) -> Result<()> {
        let mut state = self.0.try_borrow_mut()?;
        if !state.known.contains(id) && !state.sessions.contains_key(id) {
            return Err(arx_i18n::tr!("Space unavailable").into());
        }
        state.active = Some(id.into());
        Ok(())
    }

    pub fn delivery_status(&self, id: &str) -> Option<DeliveryStatus> {
        let mut state = self.0.try_borrow_mut().ok()?;
        if let Some(session) = state.sessions.get_mut(id) {
            return Some(session.delivery_status());
        }
        state.known.contains(id).then(|| DeliveryStatus {
            message: arx_i18n::tr!("Connect a participant profile").into(),
            active: true,
        })
    }

    pub(crate) fn attachment_upload(&self, id: &str) -> Result<AttachmentUpload> {
        let state = self.0.try_borrow()?;
        let session = state
            .sessions
            .get(id)
            .filter(|session| session.writable && !session.offline)
            .ok_or(arx_i18n::tr!("Connect to a shared vault to send a file"))?;
        let snapshot = session
            .snapshot
            .as_ref()
            .ok_or(arx_i18n::tr!("Connect to the relay to send a file"))?;
        Ok(AttachmentUpload {
            relay: session.relay.clone(),
            identity: Identity::import_secret(session.identity.export_secret()),
            space: session.space,
            key: session.identity.open_key(session.space, snapshot)?,
        })
    }

    pub(crate) fn attachment_location(
        &self,
        id: &str,
        path: &str,
    ) -> Result<crate::attachments::CacheLocation> {
        let state = self.0.try_borrow()?;
        let session = state
            .sessions
            .get(id)
            .filter(|s| s.ready)
            .ok_or(arx_i18n::tr!("Vault unavailable"))?;
        let obj = crate::documents::attachment_object(&session.local, path)?;
        let pointer = arx_space::lfs_format::parse_pointer(&session.local.file(&obj.id)?)?;
        crate::attachments::CacheLocation::new(session.space, &session.identity, pointer)
    }

    pub fn download(&self, id: &str, object: &str, ui: &MainWindow) -> Result<()> {
        let mut state = self.0.try_borrow_mut()?;
        if state
            .downloading
            .as_deref()
            .is_some_and(|space| space != id)
        {
            return Err(arx_i18n::tr!("Wait for the download to finish").into());
        }
        let session = state
            .sessions
            .get_mut(id)
            .filter(|session| session.ready)
            .ok_or(arx_i18n::tr!("Space is not open yet"))?;
        let connection = Connection {
            relay: &session.relay,
            space: session.space,
            identity: &session.identity,
            snapshot: session.snapshot.as_ref(),
        };
        session
            .attachments
            .refresh(ui, &session.local, &connection)?;
        session.attachments.manual(ui, &connection, object)?;
        state.downloading = Some(id.into());
        Ok(())
    }

    pub fn with_replica<T>(&self, id: &str, read: impl FnOnce(&Replica) -> Result<T>) -> Result<T> {
        let state = self.0.try_borrow()?;
        let session = state
            .sessions
            .get(id)
            .filter(|session| session.ready)
            .ok_or(arx_i18n::tr!("Space is not open yet"))?;
        read(&session.local)
    }

    pub fn edit_replica<T>(
        &self,
        id: &str,
        edit: impl FnOnce(&mut Replica) -> Result<T>,
    ) -> Result<T> {
        self.edit_session(id, |session| edit(&mut session.local))
    }

    pub fn commit_action<T>(
        &self,
        id: &str,
        edit: impl FnOnce(&mut Replica) -> Result<T>,
    ) -> Result<T> {
        let result = {
            let mut state = self.0.try_borrow_mut()?;
            let session = state
                .sessions
                .get_mut(id)
                .filter(|s| s.writable)
                .ok_or(arx_i18n::tr!("Space unavailable for editing"))?;
            let mut branch = session.local.fork();
            let result = edit(&mut branch)?;
            if let Some(cache) = &session.cache {
                cache.save(&mut branch, &session.delivered)?;
            }
            session.local.merge_local_edit(&mut branch)?;
            session.cache_dirty = false;
            state.update_exit_guard();
            result
        };
        self.notify();
        Ok(result)
    }

    fn edit_session<T>(
        &self,
        id: &str,
        edit: impl FnOnce(&mut SharedSession) -> Result<T>,
    ) -> Result<T> {
        let (outcome, changed) = {
            let mut state = self.0.try_borrow_mut()?;
            let session = state
                .sessions
                .get_mut(id)
                .filter(|session| session.writable)
                .ok_or(arx_i18n::tr!("Space unavailable for editing"))?;
            let previous = session.local.heads();
            let outcome = edit(session);
            let changed = session.local.heads() != previous;
            let persistence = if changed {
                session.persist_edit()
            } else {
                Ok(())
            };
            state.update_exit_guard();
            (
                outcome.and_then(|value| persistence.map(|()| value)),
                changed,
            )
        };
        if changed {
            self.notify();
        }
        outcome
    }

    pub fn import<R: std::io::Read + std::io::Seek>(
        &self,
        id: &str,
        archive: &mut arx_siyuan::ImportArchive<R>,
    ) -> Result<arx_siyuan::ApplyReport> {
        #[cfg(target_arch = "wasm32")]
        if !archive.plan.assets.is_empty() {
            return Err(arx_i18n::tr!("This archive contains attachments. Import them from the desktop app or with arx-space import-siyuan").into());
        }
        self.edit_session(id, |session| {
            let mut candidate = session.local.fork();
            let report = archive.plan.apply(&mut candidate)?;
            #[cfg(not(target_arch = "wasm32"))]
            if !archive.plan.assets.is_empty() {
                let snapshot = session
                    .snapshot
                    .as_ref()
                    .ok_or(arx_i18n::tr!("Connect to the relay to import attachments"))?;
                let key = session.identity.open_key(session.space, snapshot)?;
                let lfs =
                    arx_relay::LfsClient::new(&session.relay, &session.identity, session.space);
                arx_space::siyuan::upload_assets(archive, &mut candidate, &lfs, &key)
                    .map_err(|error| error.to_string())?;
            }
            session.local.merge(&mut candidate)?;
            Ok(report)
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn import_browser<R: std::io::Read + std::io::Seek>(
        &self,
        id: &str,
        archive: &mut arx_siyuan::ImportArchive<R>,
    ) -> Result<arx_siyuan::ApplyReport> {
        if archive.plan.assets.is_empty() {
            return self.import(id, archive);
        }
        let (relay, space, identity, key, mut occupied) = {
            let state = self.0.try_borrow()?;
            let session = state
                .sessions
                .get(id)
                .filter(|session| session.writable)
                .ok_or(arx_i18n::tr!("Space unavailable for editing"))?;
            let snapshot = session
                .snapshot
                .as_ref()
                .ok_or(arx_i18n::tr!("Connect to the relay to import attachments"))?;
            let key = session.identity.open_key(session.space, snapshot)?;
            let objects = session
                .local
                .objects()?
                .into_iter()
                .map(|object| (object.path, object.id))
                .collect::<BTreeMap<_, _>>();
            for asset in &archive.plan.assets {
                if let Some(id) = objects.get(&asset.path)
                    && arx_space::lfs_format::parse_pointer(&session.local.file(id)?)?.bytes()
                        != asset.size
                {
                    return Err(arx_i18n::tr!(
                        "Import will not overwrite the existing attachment {}",
                        asset.path
                    )
                    .into());
                }
            }
            (
                session.relay.clone(),
                session.space,
                Identity::import_secret(session.identity.export_secret()),
                key,
                objects.into_keys().collect::<BTreeSet<_>>(),
            )
        };
        let mut uploaded = Vec::new();
        for asset in archive.plan.assets.clone() {
            if !occupied.insert(asset.path.clone()) {
                continue;
            }
            let upload = arx_relay::PreparedUpload::new(space, &key, archive.open_asset(&asset)?)?;
            let pointer = upload
                .put(
                    &identity,
                    &key,
                    archive.open_asset(&asset)?,
                    async |request| {
                        arx_space::web::fetch_upload(&relay, &request)
                            .await
                            .map_err(arx_relay::Error::Unavailable)
                    },
                )
                .await?;
            uploaded.push((asset.path, pointer));
        }
        self.edit_replica(id, |replica| {
            let mut candidate = replica.fork();
            let report = archive.plan.apply(&mut candidate)?;
            let current = candidate
                .objects()?
                .into_iter()
                .map(|object| (object.path, object.id))
                .collect::<BTreeMap<_, _>>();
            for (path, pointer) in uploaded {
                if let Some(id) = current.get(&path) {
                    if arx_space::lfs_format::parse_pointer(&candidate.file(id)?)? != pointer {
                        return Err(
                            arx_i18n::tr!("Attachment changed during import: {path}"; path).into(),
                        );
                    }
                } else {
                    candidate.create(&path, pointer.to_string().as_bytes())?;
                }
            }
            replica.merge(&mut candidate)?;
            Ok(report)
        })
    }

    fn edit_active(&self, edit: impl FnOnce(&mut Replica) -> Result<()>) -> Result<()> {
        let id = self.0.borrow().active.clone();
        if let Some(id) = id {
            self.edit_replica(&id, edit)?;
        }
        Ok(())
    }

    fn render(&self, ui: &MainWindow, views: &SharedViews, force: bool) -> Result<()> {
        let mut state = self.0.try_borrow_mut()?;
        let active = state.active.clone();
        if !force && state.rendered == active {
            return Ok(());
        }
        if state.rendered != active {
            ui.set_attachment_status("".into());
            ui.set_attachment_busy(false);
        }
        state.rendered = active.clone();
        let attachment_rows = state.downloading.is_none() || state.downloading == active;
        let session = active.as_ref().and_then(|id| state.sessions.get_mut(id));
        ui.set_shared_connected(session.as_ref().is_some_and(|session| session.ready));
        if let Some(session) = session.filter(|session| session.ready) {
            session.refresh(ui, views, attachment_rows)?;
        } else {
            ui.set_shared_heading("".into());
            ui.set_shared_blocks(model(vec![]));
            ui.set_shared_changes(model(vec![]));
            ui.set_attachments(model(vec![]));
            ui.set_attachment_local(0);
            ui.set_shared_can_undo(false);
        }
        Ok(())
    }

    fn install(
        &self,
        ui: &MainWindow,
        views: &SharedViews,
        next: Result<SharedSession>,
    ) -> Result<()> {
        let mut next = next?;
        let id = next.space.address();
        let result = next.poll();
        {
            let mut state = self.0.try_borrow_mut()?;
            state.active = Some(id.clone());
            state.sessions.insert(id, next);
            state.update_exit_guard();
        }
        ui.set_shared_sync_active(true);
        ui.set_shared_status(arx_i18n::tr!("Connecting…").into());
        self.render(ui, views, true)?;
        self.notify();
        result.map(|_| ())
    }

    fn poll(
        &self,
        ui: &MainWindow,
        views: &SharedViews,
        limit: &impl Fn() -> Result<u64>,
    ) -> Result<()> {
        let (refresh, changed, status) = {
            let mut state = self.0.try_borrow_mut()?;
            let active = state.active.clone();
            let downloading = state.downloading.clone();
            let attachment_target = downloading.as_ref().or(active.as_ref());
            let mut download_finished = false;
            let mut refresh = false;
            let mut changed = false;
            let mut status = None;
            let mut discovered = Vec::new();
            for (id, session) in &mut state.sessions {
                let selected = active.as_ref() == Some(id);
                let before = (
                    session.ready,
                    session.writable,
                    session.offline,
                    session.delivered.len(),
                    session.local.heads(),
                );
                if attachment_target == Some(id) {
                    let previous_local = session.attachments.local_count();
                    if let Err(error) = session.attachments.poll(
                        ui,
                        &Connection {
                            relay: &session.relay,
                            space: session.space,
                            identity: &session.identity,
                            snapshot: session.snapshot.as_ref(),
                        },
                        || {
                            if downloading.is_some() {
                                Ok(0)
                            } else {
                                limit()
                            }
                        },
                    ) {
                        ui.set_attachment_status(error.to_string().into());
                    }
                    if session.attachments.local_count() != previous_local {
                        let controls = ui.global::<crate::EditorControls>();
                        controls.set_shared_assets_revision(
                            controls.get_shared_assets_revision().wrapping_add(1),
                        );
                    }
                    download_finished = downloading.is_some() && !session.attachments.downloading();
                }
                match session.poll() {
                    Ok(updated) => refresh |= selected && updated,
                    Err(error) if selected => {
                        session.offline = true;
                        let message = if session.ready {
                            arx_i18n::tr!(
                                "Connection interrupted. Local changes are kept in this session"
                            )
                        } else {
                            arx_i18n::tr!("Could not connect")
                        };
                        status = Some(format!("{message} · {error}"));
                    }
                    Err(_) => session.offline = true,
                }
                changed |= before
                    != (
                        session.ready,
                        session.writable,
                        session.offline,
                        session.delivered.len(),
                        session.local.heads(),
                    );
                if session.ready {
                    discovered.push(id.clone());
                }
            }
            if download_finished {
                state.downloading = None;
            }
            for id in discovered {
                if !state.known.contains(&id) {
                    match catalog::remember(&state.store, &id) {
                        Ok(()) => {
                            state.known.insert(id);
                        }
                        Err(error) => {
                            if active.as_ref() == Some(&id) {
                                status = Some(error.to_string());
                            }
                        }
                    }
                }
            }
            state.update_exit_guard();
            (refresh, changed, status)
        };
        self.render(ui, views, refresh)?;
        if let Some(status) = status {
            ui.set_shared_status(status.into());
        }
        if changed {
            self.notify();
        }
        Ok(())
    }
}

impl SharedUi {
    pub fn wire(
        &self,
        ui: &MainWindow,
        views: Rc<RefCell<SharedViews>>,
        download_limit: impl Fn() -> Result<u64> + 'static,
    ) -> SharedSpaces {
        ui.set_shared_available(true);
        let known = catalog::load(&self.0).unwrap_or_else(|error| {
            ui.set_shared_status(error.to_string().into());
            BTreeSet::new()
        });
        let spaces = SharedSpaces::new(self.0.clone(), known);
        wire(
            ui,
            self.0.clone(),
            self.1.clone(),
            &spaces,
            views,
            download_limit,
        );
        spaces
    }
}

fn wire(
    ui: &MainWindow,
    store: Store,
    formats: FormatRegistry,
    spaces: &SharedSpaces,
    views: Rc<RefCell<SharedViews>>,
    download_limit: impl Fn() -> Result<u64> + 'static,
) {
    ui.set_shared_cache_optional(cfg!(target_arch = "wasm32"));
    let window = ui.as_weak();
    let state = spaces.clone();
    let handlers = views.clone();
    ui.on_begin_shared_connection(move || {
        let Some(ui) = window.upgrade() else { return };
        state.0.borrow_mut().active = None;
        let status = match state.render(&ui, &handlers.borrow(), true) {
            Ok(()) => String::new(),
            Err(error) => error.to_string(),
        };
        ui.set_shared_status(status.into());
    });
    let window = ui.as_weak();
    let state = spaces.clone();
    let handlers = views.clone();
    #[cfg(target_arch = "wasm32")]
    let opening = Rc::new(std::cell::Cell::new(false));
    ui.on_shared_connect(move |raw, keep| {
        let Some(ui) = window.upgrade() else { return };
        let profile = match parse_profile(&raw) {
            Ok(profile) => profile,
            Err(error) => {
                ui.set_shared_status(error.to_string().into());
                return;
            }
        };
        let id = profile.space.address();
        let already_connected = state.0.borrow().sessions.contains_key(&id);
        if already_connected {
            let result = state
                .set_active(&id)
                .and_then(|()| state.render(&ui, &handlers.borrow(), true));
            if let Err(error) = result {
                ui.set_shared_status(error.to_string().into());
            }
            state.notify();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(error) = state.install(
            &ui,
            &handlers.borrow(),
            SharedSession::new(profile, store.clone(), formats.clone(), keep),
        ) {
            ui.set_shared_status(error.to_string().into());
        }
        #[cfg(target_arch = "wasm32")]
        {
            if opening.replace(true) {
                return;
            }
            let (store, formats) = (store.clone(), formats.clone());
            let (window, state, handlers) = (window.clone(), state.clone(), handlers.clone());
            let opening = opening.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let next = SharedSession::new(profile, store, formats, keep).await;
                opening.set(false);
                if let Some(ui) = window.upgrade()
                    && let Err(error) = state.install(&ui, &handlers.borrow(), next)
                {
                    ui.set_shared_status(error.to_string().into());
                }
            });
        }
    });
    let window = ui.as_weak();
    let state = spaces.clone();
    let handlers = views.clone();
    ui.on_shared_edit(move |id, key, value| {
        let Some(ui) = window.upgrade() else { return };
        let result = state
            .edit_active(|replica| {
                edit_block(
                    replica,
                    &id,
                    &key,
                    &value,
                    &handlers.borrow(),
                    BlockStyle::Shared,
                )
            })
            .and_then(|()| state.render(&ui, &handlers.borrow(), true));
        if let Err(error) = result {
            ui.set_shared_status(error.to_string().into());
        }
    });
    let window = ui.as_weak();
    let state = spaces.clone();
    let handlers = views.clone();
    ui.on_shared_refresh(move || {
        let Some(ui) = window.upgrade() else { return };
        if let Err(error) = state.render(&ui, &handlers.borrow(), true) {
            ui.set_shared_status(error.to_string().into());
        }
    });
    let window = ui.as_weak();
    let state = spaces.clone();
    let handlers = views.clone();
    ui.on_shared_undo(move || {
        let Some(ui) = window.upgrade() else { return };
        let result = state
            .edit_active(|replica| {
                replica.undo_local()?;
                Ok(())
            })
            .and_then(|()| state.render(&ui, &handlers.borrow(), true));
        if let Err(error) = result {
            ui.set_shared_status(error.to_string().into());
        }
    });
    let window = ui.as_weak();
    let state = spaces.clone();
    ui.on_download(move |id| {
        let Some(ui) = window.upgrade() else { return };
        let active = state.0.borrow().active.clone();
        if let Some(active) = active
            && let Err(error) = state.download(&active, &id, &ui)
        {
            ui.set_attachment_status(error.to_string().into());
        }
    });
    let window = ui.as_weak();
    let state = spaces.clone();
    ui.on_shared_poll(move || {
        let Some(ui) = window.upgrade() else { return };
        if let Err(error) = state.poll(&ui, &views.borrow(), &download_limit) {
            ui.set_shared_status(error.to_string().into());
        }
    });
}

type Reply = mpsc::Sender<std::result::Result<Response, String>>;

#[cfg(not(target_arch = "wasm32"))]
fn send(url: String, requests: Vec<SignedRequest>, reply: Reply) {
    std::thread::spawn(move || {
        let result = requests
            .into_iter()
            .try_fold(Response::Accepted, |_, request| {
                arx_relay::send(&url, &request).map_err(|error| error.to_string())
            });
        let _ = reply.send(result);
    });
}

#[cfg(target_arch = "wasm32")]
fn send(url: String, requests: Vec<SignedRequest>, reply: Reply) {
    use wasm_bindgen_futures::spawn_local;

    spawn_local(async move {
        let result = async {
            let mut last = Response::Accepted;
            for request in requests {
                last = arx_space::web::fetch(&url, &request).await?;
            }
            Ok(last)
        }
        .await;
        let _ = reply.send(result);
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use arx_editor::SHEET_BLOCK;

    #[test]
    fn formatted_paragraph_updates_runs_without_replacing_its_editable_field() -> Result<()> {
        let mut replica = Replica::new();
        let note = replica.create(
            "Formatted.arx",
            br#"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph","content":[
                {"type":"text","text":"Plain "},
                {"type":"text","text":"marked","marks":[{"type":"strong"},{"type":"em"},{"type":"underline"}]}
            ]}]}}"#,
        )?;
        let mut projected = project_blocks(&replica, &note, &BTreeMap::new(), BlockStyle::Shared)?;
        let old_field_rows = projected[0].rows.clone();
        let initial_mark = projected[0].runs.row_data(1).unwrap();
        assert!(initial_mark.bold && initial_mark.italic && initial_mark.underline);
        assert_eq!(initial_mark.text, "marked");
        let existing = model(projected.clone());
        projected[0].runs = model(vec![InlineRun {
            text: "Plain marked".into(),
            code: true,
            ..Default::default()
        }]);
        assert!(sync_block_rows(&existing, &model(projected)));
        let current = existing.row_data(0).unwrap();
        assert_eq!(current.rows, old_field_rows);
        assert!(current.runs.row_data(0).unwrap().code);
        Ok(())
    }

    #[test]
    fn edits_and_catalog_use_the_public_space_address() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store {
            dir: dir.path().into(),
        };
        let spaces = SharedSpaces::new(store.clone(), BTreeSet::new());
        let identity = Identity::generate()?;
        let mut ids = Vec::new();
        for _ in 0..2 {
            let space = SpaceId::generate(identity.member())?;
            let id = space.address();
            let profile = ClientProfile {
                relay: "http://127.0.0.1:4178/commands".into(),
                space,
                identity: identity.export_secret(),
            };
            let mut session =
                SharedSession::new(profile, store.clone(), FormatRegistry::builtins(), true)?;
            session.ready = true;
            session.writable = true;
            spaces.0.borrow_mut().sessions.insert(id.clone(), session);
            catalog::remember(&store, &id)?;
            ids.push(id);
        }
        let weak = Rc::downgrade(&spaces.0);
        spaces.on_change(move || assert_eq!(weak.upgrade().unwrap().borrow().sessions.len(), 2));
        spaces.set_active(&ids[0])?;
        let note = spaces.edit_replica(&ids[1], |replica| {
            Ok(replica.create(
                "Note.arx",
                include_bytes!("../../editor/fixtures/Заметка.arx"),
            )?)
        })?;
        assert!(spaces.with_replica(&ids[0], |replica| Ok(replica.objects()?.is_empty()))?);
        assert_eq!(
            spaces.with_replica(&ids[1], |replica| Ok(replica.object(&note)?.path))?,
            "Note.arx"
        );
        let pending = spaces.delivery_status(&ids[1]).unwrap();
        assert!(pending.active && pending.message.contains("on this device"));
        let delivered = spaces.delivery_status(&ids[0]).unwrap();
        assert!(!delivered.active);
        assert_eq!(delivered.message, "All changes delivered");
        let reopened = SharedSpaces::new(store.clone(), catalog::load(&store)?);
        assert_eq!(reopened.entries().len(), 2);
        assert!(
            reopened
                .entries()
                .iter()
                .all(|entry| !entry.ready && !entry.writable)
        );
        Ok(())
    }

    #[test]
    fn shared_projection_respects_order_range_and_the_optional_sheets_plugin() -> Result<()> {
        let mut replica = Replica::new();
        let mut data: Value =
            serde_json::from_slice(include_bytes!("../../editor/fixtures/Заметка.arx"))?;
        let content = data["doc"]["content"]
            .as_array_mut()
            .expect("fixture content");
        content.insert(
            1,
            serde_json::json!({ "type": "future_block", "attrs": { "version": 2 } }),
        );
        content[2]["attrs"]["range"] = "B2:B3".into();
        let note = replica.create("Заметка.arx", &serde_json::to_vec(&data)?)?;
        let book = replica.create(
            "План.arxs",
            include_bytes!("../../editor/fixtures/План.arxs"),
        )?;
        replica.link(&note, &book)?;
        replica.rename(&book, "Архив.arxs")?;

        let dir = tempfile::tempdir()?;
        let store = Store {
            dir: dir.path().into(),
        };
        let enabled = crate::boot(store.clone(), true, &[])?;
        let disabled_runtime = crate::boot(store.clone(), false, &[])?;
        let enabled = views(enabled.services());
        let disabled_views = views(disabled_runtime.services());
        let blocks = project_blocks(&replica, &note, &enabled, BlockStyle::Shared)?;
        let kinds: Vec<_> = blocks.iter().map(|block| block.kind.as_str()).collect();
        assert_eq!(
            kinds,
            ["paragraph", "future_block", SHEET_BLOCK, "paragraph"]
        );
        assert_eq!(blocks[1].rows.row_count(), 0);
        assert_eq!(blocks[2].label, "Архив.arxs");
        let fields: Vec<_> = blocks[2]
            .rows
            .iter()
            .flat_map(|row| row.fields.iter().collect::<Vec<_>>())
            .collect();
        assert_eq!(
            fields
                .iter()
                .map(|field| field.label.as_str())
                .collect::<Vec<_>>(),
            ["B2", "B3"]
        );
        assert_eq!(fields[0].value, "3");
        let disabled = project_blocks(&replica, &note, &disabled_views, BlockStyle::Shared)?;
        assert_eq!(disabled[2].rows.row_count(), 0);
        assert_eq!(disabled[2].label, "Архив.arxs");

        let before = replica.file(&book)?;
        assert!(
            edit_block(
                &mut replica,
                &blocks[2].id,
                &fields[0].key,
                "99",
                &disabled_views,
                BlockStyle::Shared,
            )
            .is_err()
        );
        assert_eq!(replica.file(&book)?, before);
        edit_block(
            &mut replica,
            &blocks[2].id,
            &fields[0].key,
            "99",
            &enabled,
            BlockStyle::Shared,
        )?;
        assert_eq!(
            project_blocks(&replica, &note, &enabled, BlockStyle::Shared)?[2]
                .rows
                .row_data(0)
                .unwrap()
                .fields
                .row_data(0)
                .unwrap()
                .value,
            "99"
        );
        Ok(())
    }
}
