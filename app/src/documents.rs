use super::*;
use crate::{shared::SharedSpaces, vault_store::LocalVault};
use arx_collaboration::{FormatRegistry, Replica};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[path = "asset_previews.rs"]
mod asset_previews;
#[path = "block_clipboard.rs"]
mod block_clipboard;
#[path = "compose_assets.rs"]
mod compose_assets;
#[cfg(not(target_os = "android"))]
#[path = "document_pointer.rs"]
mod document_pointer;
#[path = "document_tables.rs"]
mod document_tables;
#[path = "document_editors.rs"]
mod editors;
#[path = "media_playback.rs"]
mod media_playback;
#[path = "note_navigation.rs"]
mod note_navigation;
pub(crate) use note_navigation::live_projection;
#[path = "page_properties.rs"]
mod page_properties;
#[path = "slash.rs"]
mod slash;

const PHONE_FILE: &str = "arxhub.device.phone-document";

pub const DEMO: &str = "demo";
pub struct Documents {
    pub demo_edited: bool,
    retry: Option<PhoneAction>,
    pub local: BTreeMap<String, LocalVault>,
    pub shared: Option<SharedSpaces>,
    toggled: BTreeSet<String>,
    target: BTreeMap<String, String>,
    live_history: Option<(String, String)>,
    link_history: Vec<(String, String, String)>,
    collapsed_sections: BTreeMap<String, BTreeSet<String>>,
    markdown_source: BTreeSet<String>,
    json_syntax: std::cell::RefCell<arx_editor::syntax::JsonSession>,
    selection_directions: VecDeque<(editors::SelectionDirection, bool)>,
}

impl Documents {
    pub fn load(store: &Store, formats: &FormatRegistry) -> Result<Self> {
        Ok(Self {
            demo_edited: false,
            retry: None,
            local: LocalVault::load_all(store, formats)?,
            shared: None,
            toggled: Default::default(),
            target: Default::default(),
            link_history: Vec::new(),
            live_history: None,
            collapsed_sections: Default::default(),
            markdown_source: BTreeSet::new(),
            json_syntax: Default::default(),
            selection_directions: VecDeque::new(),
        })
    }
}

pub(crate) fn attachment_object(
    replica: &Replica,
    path: &str,
) -> Result<arx_collaboration::Object> {
    // Composed attachments address the object ID. SiYuan note images carry the original content digest.
    let key = path.strip_prefix("attachments/");
    let legacy = compose_assets::digest(path).map(|d| format!("Siyuan/assets/{d}/"));
    replica
        .objects()?
        .into_iter()
        .find(|object| {
            object.format == "arxlfs"
                && (Some(object.id.as_str()) == key
                    || object.path == path
                    || legacy.as_ref().is_some_and(|p| object.path.starts_with(p)))
        })
        .ok_or_else(|| arx_i18n::tr!("Attachment file unavailable").into())
}

fn qualified(space: &str, id: &str) -> String {
    if space == DEMO {
        id.to_owned()
    } else {
        format!("{space}/{id}")
    }
}

fn address(key: &str) -> (&str, &str) {
    key.split_once('/').unwrap_or((DEMO, key))
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: BTreeMap<(String, String), FileView>,
}

impl Folder {
    fn insert(&mut self, path: &str, id: String, kind: FileView) {
        let mut dir = self;
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                dir.files.insert((part.into(), id), kind);
                return;
            }
            dir = dir.folders.entry(part.into()).or_default();
        }
    }

    fn rows(
        &self,
        out: &mut Vec<VaultTreeRow>,
        space: &str,
        path: &str,
        depth: i32,
        expanded_folders: &BTreeSet<String>,
    ) {
        for (name, dir) in &self.folders {
            let folder = format!("{path}/{name}");
            let key = format!("folder:{space}:{folder}");
            let expanded = expanded_folders.contains(&key);
            out.push(VaultTreeRow {
                id: key.into(),
                label: name.into(),
                vault: space.into(),
                depth,
                expanded,
                folder: true,
                ..Default::default()
            });
            if expanded {
                dir.rows(out, space, &folder, depth + 1, expanded_folders);
            }
        }
        for ((name, id), view) in &self.files {
            out.push(VaultTreeRow {
                id: id.into(),
                label: name.into(),
                vault: space.into(),
                depth,
                view: *view,
                ..Default::default()
            });
        }
    }
}

impl Session {
    fn remember_phone_file(&self, ui: &MainWindow) -> Result<()> {
        if ui.get_mobile() {
            let key = match self.panels.active() {
                Some(id) if id == self.workspace.note_id => "demo/note",
                Some(id) if id == self.workspace.workbook_id => "demo/workbook",
                key => key.unwrap_or(""),
            };
            self.app
                .services()
                .get::<Store>()?
                .set_device_value(PHONE_FILE, key)?;
        }
        Ok(())
    }

    fn restore_phone_file(&mut self, ui: &MainWindow) -> Result<()> {
        let Some(key) = self
            .app
            .services()
            .get::<Store>()?
            .device_value(PHONE_FILE)?
        else {
            return Ok(());
        };
        let key = match key.as_str() {
            "demo/note" => &self.workspace.note_id,
            "demo/workbook" => &self.workspace.workbook_id,
            "" => return Ok(()),
            _ => &key,
        };
        if let Ok(entry) = self.entry(key)
            && entry.view != FileView::Unavailable
        {
            let space = address(key).0;
            let mut path = entry.path.as_str();
            while let Some((folder, _)) = path.rsplit_once('/') {
                self.documents
                    .toggled
                    .insert(format!("folder:{space}:/{folder}"));
                path = folder;
            }
            self.panels.open(key);
            ui.set_active_vault(space.into());
            ui.invoke_show_mobile_file();
        }
        Ok(())
    }

    pub(super) fn create_vault(&mut self, ui: &MainWindow, name: &str) -> Result<String> {
        let mut vault =
            LocalVault::new(name, self.app.services().get::<FormatRegistry>()?.clone())?;
        let id = vault.id();
        vault.save(self.app.services().get::<Store>()?)?;
        self.documents.local.insert(id.clone(), vault);
        ui.set_active_vault(id.as_str().into());
        self.refresh_tree(ui)?;
        Ok(id)
    }

    pub(super) fn reveal_root(&mut self, id: &str) {
        self.documents.toggled.remove(id);
    }

    fn with_replica<T>(&self, space: &str, read: impl FnOnce(&Replica) -> Result<T>) -> Result<T> {
        if space == DEMO {
            return read(&self.workspace.replica);
        }
        if let Some(vault) = self.documents.local.get(space) {
            return read(&vault.replica);
        }
        self.documents
            .shared
            .as_ref()
            .ok_or(arx_i18n::tr!("Not connected"))?
            .with_replica(space, read)
    }

    fn commit_action<T>(
        &mut self,
        space: &str,
        edit: impl FnOnce(&mut Replica) -> Result<T>,
    ) -> Result<T> {
        if space == DEMO {
            // The committed heads exclude manual drafts, even those in this same note.
            let mut branch = self.workspace.replica.fork_at(&self.saved_heads)?;
            let result = edit(&mut branch)?;
            std::mem::swap(&mut self.workspace.replica, &mut branch);
            let saved = Self::snapshot(&self.workspace).and_then(|data| self.save_workspace(data));
            std::mem::swap(&mut self.workspace.replica, &mut branch);
            saved?;
            self.workspace.replica.merge_local_edit(&mut branch)?;
            return Ok(result);
        }
        if let Some(vault) = self.documents.local.get_mut(space) {
            return vault.commit_action(self.app.services().get::<Store>()?, edit);
        }
        self.documents
            .shared
            .as_ref()
            .ok_or(arx_i18n::tr!("Not connected"))?
            .commit_action(space, edit)
    }

    fn change_replica<T>(
        &mut self,
        space: &str,
        edit: impl FnOnce(&mut Replica) -> Result<T>,
    ) -> Result<T> {
        if space == DEMO {
            self.documents.demo_edited = true;
            return edit(&mut self.workspace.replica);
        }
        if let Some(vault) = self.documents.local.get_mut(space) {
            let before = vault.replica.heads();
            let result = vault
                .replica
                .track_object_edits(&mut vault.dirty_objects, edit);
            vault.dirty |= vault.replica.heads() != before;
            return result;
        }
        self.documents
            .shared
            .as_ref()
            .ok_or(arx_i18n::tr!("Not connected"))?
            .edit_replica(space, edit)
    }

    fn viewer(&self, format: &str) -> FileView {
        let services = self.app.services();
        services
            .contribution::<FileView>(format)
            .or_else(|| {
                if services
                    .get::<FormatRegistry>()
                    .ok()?
                    .is_source_extension(format)
                {
                    services.contribution::<FileView>("@source")
                } else {
                    None
                }
            })
            .copied()
            .unwrap_or(FileView::Unavailable)
    }

    fn entry(&self, key: &str) -> Result<FileEntry> {
        let (space, id) = address(key);
        let object = self.with_replica(space, |r| Ok(r.object(id)?))?;
        let title = std::path::Path::new(&object.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&object.path)
            .to_owned();
        Ok(FileEntry {
            ambiguous: false,
            id: key.into(),
            view: self.viewer(&object.format),
            path: object.path.as_str().into(),
            vault_name: Default::default(),
            label: object
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&object.path)
                .into(),
            title: title.into(),
        })
    }

    pub(super) fn refresh_tree(&self, ui: &MainWindow) -> Result<()> {
        let mut roots = vec![(
            DEMO.to_owned(),
            arx_i18n::tr!("Working folder").to_owned(),
            false,
            false,
            true,
        )];
        roots.extend(
            self.documents
                .local
                .iter()
                .map(|(id, v)| (id.clone(), v.name.clone(), false, true, true)),
        );
        if let Some(shared) = &self.documents.shared {
            roots.extend(
                shared
                    .entries()
                    .into_iter()
                    .map(|v| (v.id, v.name, true, v.writable, v.ready)),
            );
        }
        let mut rows = vec![];
        let mut choices = vec![];
        let mut library = vec![];
        for (space, name, shared, writable, ready) in roots {
            let expanded = !self.documents.toggled.contains(&space);
            rows.push(VaultTreeRow {
                id: space.as_str().into(),
                vault: space.as_str().into(),
                label: name.as_str().into(),
                folder: true,
                root_node: true,
                expanded,
                ..Default::default()
            });
            choices.push(VaultChoice {
                id: space.as_str().into(),
                label: name.as_str().into(),
                shared,
                writable,
                ready,
                delivery: self
                    .documents
                    .shared
                    .as_ref()
                    .filter(|_| shared)
                    .and_then(|sessions| sessions.delivery_status(&space))
                    .map(|status| status.message)
                    .unwrap_or_default()
                    .into(),
            });
            if !ready || (!expanded && !ui.get_mobile()) {
                continue;
            }
            let mut folder = Folder::default();
            let mut add = |path: &str, key: String, view| {
                if ui.get_mobile() {
                    library.push(FileEntry {
                        id: key.as_str().into(),
                        path: path.into(),
                        label: path.into(),
                        vault_name: name.as_str().into(),
                        view,
                        ..Default::default()
                    });
                }
                if expanded {
                    folder.insert(path, key, view);
                }
            };
            self.with_replica(&space, |r| {
                for o in r.objects()? {
                    add(&o.path, qualified(&space, &o.id), self.viewer(&o.format));
                }
                Ok(())
            })?;
            if let Some(v) = self.documents.local.get(&space) {
                for path in v.assets.keys() {
                    add(
                        path,
                        qualified(&space, &format!("asset:{path}")),
                        FileView::Unavailable,
                    );
                }
            }
            folder.rows(&mut rows, &space, "", 1, &self.documents.toggled);
        }
        if ui.get_mobile() && !ui.get_phone_library().iter().eq(library.iter().cloned()) {
            ui.set_phone_library(model(library));
        }
        if !ui.get_vaults().iter().eq(choices.iter().cloned()) {
            ui.set_vaults(model(choices));
        }
        if !ui.get_vault_tree().iter().eq(rows.iter().cloned()) {
            ui.set_vault_tree(model(rows));
        }
        Ok(())
    }

    fn project_panel(&self, current: FileEntry, tabs: Vec<FileEntry>) -> Result<VaultPanel> {
        let (space, id) = address(current.id.as_str());
        let mut panel = VaultPanel {
            current: current.clone(),
            tabs: model(tabs),
            target: self
                .documents
                .target
                .get(current.id.as_str())
                .cloned()
                .unwrap_or_default()
                .into(),
            ..Default::default()
        };
        self.with_replica(space, |replica| {
            let undo_owner = self
                .documents
                .live_history
                .as_ref()
                .filter(|(host, _)| host == current.id.as_str())
                .map_or(id, |(_, original)| original.as_str());
            panel.can_undo = replica.can_undo_local_for(undo_owner);
            panel.can_redo = replica.can_redo_local_for(undo_owner);
            match current.view {
                FileView::Markdown | FileView::Text => {
                    let source = replica.read_source(arx_collaboration::TextSource::File(id))?;
                    self.project_text(&mut panel, replica, id, source.into())?;
                }
                FileView::Note => {
                    let (blocks, properties) = document_rows(
                        replica,
                        id,
                        &shared::views(self.app.services()),
                        space,
                        self.documents.collapsed_sections.get(current.id.as_str()),
                    )?;
                    panel.properties = properties;
                    if let Some(table) = crate::structures::table_for_target(&blocks, &panel.target)
                    {
                        panel.target = table.id.clone();
                    }
                    panel.blocks = model(blocks);
                }
                FileView::Workbook => match sheets_ui::workbook(replica, id) {
                    Ok(book) => {
                        panel.sheet = WorkbookSurface {
                            rows: model(book.rows),
                            columns: model(book.columns.into_iter().map(Into::into).collect()),
                            label: book.name.into(),
                            range: book.range.into(),
                            size: format!("{} × {}", book.height, book.width).into(),
                            error: Default::default(),
                        }
                    }
                    Err(e) => panel.sheet.error = e.to_string().into(),
                },
                FileView::Unavailable => {}
            }
            Ok(())
        })?;
        Ok(panel)
    }

    fn project_text(
        &self,
        panel: &mut VaultPanel,
        replica: &Replica,
        id: &str,
        source: slint::SharedString,
    ) -> Result<()> {
        let visual = panel.current.view == FileView::Markdown
            && !self
                .documents
                .markdown_source
                .contains(panel.current.id.as_str());
        let current = panel.text_content.row_data(0);
        let mut content = current.clone().unwrap_or_default();
        if visual && (!panel.visual || content.source != source) {
            let rows = text_editors::preview_rows(&source)?;
            if !text_editors::sync_preview_rows(&content.preview_rows, &rows) {
                content.preview_rows = rows;
            }
        } else if !visual {
            content.preview_rows = Default::default();
        }
        if !visual {
            let suffix = panel
                .current
                .path
                .rsplit_once('.')
                .map_or("", |(_, ext)| ext);
            content.source_runs = if arx_editor::syntax::is_json(suffix) {
                let mut session = self.documents.json_syntax.borrow_mut();
                text_editors::syntax_runs(&source, 0..source.len(), session.update(&source))
            } else {
                text_editors::syntax_runs(
                    &source,
                    0..source.len(),
                    &arx_editor::syntax::highlight_file(&panel.current.path, &source),
                )
            };
        }
        content.source = source;
        if current.is_none() {
            panel.text_content = model(vec![content]);
        } else if current.as_ref() != Some(&content) {
            panel.text_content.set_row_data(0, content);
        }
        panel.visual = visual;
        panel.can_undo = replica.can_undo_local_for(id);
        panel.can_redo = replica.can_redo_local_for(id);
        Ok(())
    }

    pub(super) fn refresh_documents(&self, ui: &MainWindow) -> Result<()> {
        let mut entries = BTreeMap::new();
        let mut counts = BTreeMap::new();
        for group in self.panels.groups() {
            for id in group.tabs() {
                if entries.contains_key(id) {
                    continue;
                }
                let entry = self.entry(id)?;
                *counts.entry(entry.label.clone()).or_insert(0) += 1;
                entries.insert(id, entry);
            }
        }
        let mut folders = BTreeMap::new();
        for entry in entries.values() {
            let folder = entry.path.rsplit_once('/').map_or("", |(dir, _)| dir);
            *folders
                .entry((entry.label.clone(), folder.to_owned()))
                .or_insert(0) += 1;
        }
        for (id, entry) in &mut entries {
            let (space, _) = address(id);
            let name = ui
                .get_vaults()
                .iter()
                .find(|r| r.id == space)
                .map(|r| r.label)
                .unwrap_or_default();
            entry.vault_name = name.clone();
            if counts[&entry.label] > 1 {
                let folder = entry.path.rsplit_once('/').map_or("", |(dir, _)| dir);
                let context = if folder.is_empty() {
                    name.to_string()
                } else if folders[&(entry.label.clone(), folder.to_owned())] > 1 {
                    format!("{name} / {folder}")
                } else {
                    folder.to_owned()
                };
                entry.ambiguous = true;
                entry.title = format!("{} · {context}", entry.title).into();
                entry.label = format!("{} · {context}", entry.label).into();
            }
        }
        if ui.get_mobile() {
            let recent = self
                .panels
                .recent()
                .iter()
                .filter_map(|id| entries.get(id).cloned())
                .collect::<Vec<_>>();
            if !ui.get_phone_recent().iter().eq(recent.iter().cloned()) {
                ui.set_phone_recent(model(recent));
            }
        }
        let mut panels = vec![];
        for group in self.panels.groups() {
            if let Some(key) = group.active() {
                let tabs = group.tabs().iter().map(|id| entries[id].clone()).collect();
                panels.push(self.project_panel(entries[&key.to_owned()].clone(), tabs)?);
            }
        }
        let current = ui.get_vault_panels();
        if current.row_count() != panels.len() {
            ui.set_vault_panels(model(panels));
        } else {
            for (idx, (old, mut next)) in current.iter().zip(panels).enumerate() {
                if old.current.id == next.current.id {
                    if old.properties.id == next.properties.id
                        && shared::sync_fields(&old.properties.rows, &next.properties.rows)
                    {
                        next.properties.rows = old.properties.rows.clone();
                    }
                    if let (Some(previous), Some(mut content)) =
                        (old.text_content.row_data(0), next.text_content.row_data(0))
                    {
                        if text_editors::sync_preview_rows(
                            &previous.preview_rows,
                            &content.preview_rows,
                        ) {
                            content.preview_rows = previous.preview_rows.clone();
                        }
                        if previous != content {
                            old.text_content.set_row_data(0, content);
                        }
                        next.text_content = old.text_content.clone();
                    }
                    if old.tabs.iter().eq(next.tabs.iter()) {
                        next.tabs = old.tabs.clone();
                    }
                    if old.sheet.columns.iter().eq(next.sheet.columns.iter()) {
                        next.sheet.columns = old.sheet.columns.clone();
                    }
                    if shared::sync_fields(&old.sheet.rows, &next.sheet.rows) {
                        next.sheet.rows = old.sheet.rows.clone();
                    }
                    if editors::sync_note_rows(&old.blocks, &next.blocks) {
                        next.blocks = old.blocks.clone();
                    }
                }
                if old != next {
                    current.set_row_data(idx, next);
                }
            }
        }
        editors::reconcile(self, ui)?;
        ui.set_focused_group(self.panels.active_group() as i32);
        Ok(())
    }
}

fn document_rows(
    replica: &Replica,
    id: &str,
    views: &shared::SharedViews,
    space: &str,
    collapsed: Option<&BTreeSet<String>>,
) -> Result<(Vec<BlockRow>, BlockRow)> {
    let style = if space == DEMO {
        shared::BlockStyle::Local
    } else {
        shared::BlockStyle::Shared
    };
    let contents = replica.note_contents(id)?;
    let structure = crate::structures::Structure::new(&contents.blocks);
    let mut result = vec![];
    let mut properties = BlockRow::default();
    for b in &contents.blocks {
        if structure.hidden(b) || collapsed.is_some_and(|ids| structure.inside_collapsed(b, ids)) {
            continue;
        }
        if b.path == [0] && b.kind == "properties" {
            properties = page_properties::project(b).unwrap_or_else(|error| BlockRow {
                id: b.id.as_str().into(),
                kind: "properties".into(),
                label: error.to_string().into(),
                ..Default::default()
            });
            continue;
        }
        if b.kind == "table" {
            result.push(structure.table(id, b)?);
            continue;
        }
        let key = serde_json::to_string(&(id, &b.id))?;
        if space == DEMO
            || b.editable_paragraph
            || b.kind == "horizontal_rule"
            || views.contains_key(&*b.kind)
        {
            let mut row = shared::project_block(replica, id, &contents.plugins, b, views, style)?;
            row.collapsed = collapsed.is_some_and(|ids| ids.contains(&b.id));
            structure.decorate(id, b, &mut row);
            result.push(row);
            continue;
        }
        let first = result.len();
        let links = crate::structures::document_links(&b.raw).collect::<Vec<_>>();
        let link_only = links.len() == 1 && links[0].0 == b.text;
        if !link_only && b.editable_text {
            result.push(shared::project_block(
                replica,
                id,
                &contents.plugins,
                b,
                views,
                style,
            )?);
        }
        if link_only {
            result.push(BlockRow {
                id: key.clone().into(),
                kind: "document_link".into(),
                label: links[0].0.into(),
                ..Default::default()
            });
        }
        if !link_only && !b.editable_text {
            let text = if b.text.is_empty() {
                crate::structures::readable(&b.raw)
            } else {
                b.text.clone()
            };
            result.push(BlockRow {
                id: key.clone().into(),
                kind: "read_only".into(),
                label: text.into(),
                ..Default::default()
            });
        }
        if !link_only && !b.editable_text {
            for (index, (label, _)) in links.iter().enumerate() {
                result.push(BlockRow {
                    id: serde_json::to_string(&(id, &b.id, index))?.into(),
                    kind: "document_link".into(),
                    label: (*label).into(),
                    ..Default::default()
                });
            }
        }
        for row in &mut result[first..] {
            structure.decorate(id, b, row);
        }
    }
    Ok((
        crate::structures::layout_columns(editors::paragraph_groups(result)),
        properties,
    ))
}

fn focus(state: &mut Session, ui: &MainWindow, key: &str) -> bool {
    state.documents.live_history = None;
    if state
        .panels
        .groups()
        .iter()
        .any(|g| g.active() == Some(key))
    {
        if ui.get_mobile() && state.panels.recent().last().is_some_and(|last| last != key) {
            let mut rows = ui.get_phone_recent().iter().collect::<Vec<_>>();
            if let Some(index) = rows.iter().position(|row| row.id == key) {
                let current = rows.remove(index);
                rows.push(current);
                ui.set_phone_recent(model(rows));
            }
        }
        state.panels.focus(key);
        ui.set_focused_group(state.panels.active_group() as i32);
        true
    } else {
        false
    }
}

fn resolve_conflict(r: &mut Replica, note: &str, block: String, value: &str) -> Result<()> {
    use arx_collaboration::{BlockCommand, ConflictChoice};
    let choice = match value {
        "local" => ConflictChoice::Local,
        "remote" => ConflictChoice::Remote,
        "both" => ConflictChoice::Both,
        _ => return Err(arx_i18n::tr!("Unknown resolution option").into()),
    };
    r.execute_block(note, BlockCommand::ResolveConflict { block, choice })?;
    Ok(())
}

// Use the same browser lock as manual saves. A failed operation stays available for retry.
type PhoneAction = Rc<dyn Fn(&mut Session, &MainWindow) -> Result<()>>;

fn run_phone_action(
    state: &Rc<RefCell<Session>>,
    window: &slint::Weak<MainWindow>,
    action: PhoneAction,
) -> bool {
    let state = state.clone();
    let window = window.clone();
    let run = move |locked: Result<()>| {
        let Some(ui) = window.upgrade() else {
            return false;
        };
        let mut s = state.borrow_mut();
        let result = locked.and_then(|()| action(&mut s, &ui));
        if result.is_err() {
            s.documents.retry = Some(action.clone());
        } else if s
            .documents
            .retry
            .as_ref()
            .is_some_and(|pending| Rc::ptr_eq(pending, &action))
        {
            s.documents.retry = None;
        }
        ui.set_phone_action_failed(s.documents.retry.is_some());
        let refreshed = s.refresh_documents(&ui).and_then(|_| s.sync_status(&ui));
        let success = result.is_ok() && refreshed.is_ok();
        if !success || s.documents.retry.is_none() {
            finish_save(&ui, result.and(refreshed));
        }
        success
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        run(Ok(()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(error) =
                arx_space::browser_lock::with_exclusive_lock(legacy::LOCAL_WORKSPACE_LOCK, || {
                    run(Ok(()))
                })
                .await
            {
                run(Err(error.into()));
            }
        });
        true
    }
}

pub fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) -> Result<()> {
    let retry_state = session.clone();
    let retry_window = ui.as_weak();
    ui.on_retry_phone_action(move || {
        let action = retry_state.borrow().documents.retry.clone();
        if let Some(action) = action {
            run_phone_action(&retry_state, &retry_window, action);
        }
    });
    ui.on_find_phone_files(|files, query| {
        let query = query.trim().to_lowercase();
        model(
            files
                .iter()
                .filter(|entry| {
                    entry.label.to_lowercase().contains(&query)
                        || entry.vault_name.to_lowercase().contains(&query)
                })
                .collect(),
        )
    });
    ui.set_vault_browser_enabled(true);
    ui.set_active_vault(DEMO.into());
    if ui.get_mobile() {
        session.borrow_mut().restore_phone_file(ui)?;
    }
    session.borrow().refresh_tree(ui)?;
    session.borrow().refresh_documents(ui)?;
    note_navigation::wire(ui, session.clone());
    document_tables::wire(ui, session.clone());
    #[cfg(not(target_os = "android"))]
    document_pointer::wire(ui);
    block_clipboard::wire(ui, session.clone());
    page_properties::wire(ui, session.clone());
    asset_previews::wire(ui, session.clone());
    media_playback::wire(ui, session.clone());
    compose_assets::wire(ui, session.clone());
    editors::wire(ui, session.clone());
    slash::wire(ui, session.clone());
    let handle = |action: fn(&mut Session, &MainWindow, &str) -> Result<()>| {
        let session = session.clone();
        let window = ui.as_weak();
        move |key: slint::SharedString| {
            if let Some(ui) = window.upgrade()
                && let Err(error) = action(&mut session.borrow_mut(), &ui, &key)
            {
                ui.set_activity(error.to_string().into());
            }
        }
    };
    ui.on_toggle_folder(handle(|s, ui, id| {
        if !s.documents.toggled.remove(id) {
            s.documents.toggled.insert(id.into());
        }
        s.refresh_tree(ui)
    }));
    ui.on_expand_vault(handle(|s, ui, id| {
        s.documents.toggled.remove(id);
        s.refresh_tree(ui)
    }));
    ui.on_select_vault(handle(|s, ui, id| {
        ui.set_active_vault(id.into());
        if let Some(shared) = &s.documents.shared
            && shared.entries().iter().any(|v| v.id == id && v.ready)
        {
            shared.set_active(id)?;
        }
        Ok(())
    }));
    ui.on_create_vault(handle(|s, ui, name| {
        s.create_vault(ui, name)?;
        ui.set_routine_status(arx_i18n::tr!("Vault created").into());
        Ok(())
    }));
    ui.on_open_file(handle(|s, ui, key| {
        let (space, id) = address(key);
        if let Some(path) = id.strip_prefix("asset:")
            && let Some(v) = s.documents.local.get(space)
        {
            let hash = v
                .assets
                .get(path)
                .ok_or(arx_i18n::tr!("Attachment unavailable"))?;
            return crate::vault_import::open_asset(
                s.app.services().get::<Store>()?,
                space,
                hash,
                path,
                ui,
            );
        }
        let entry = s.entry(key)?;
        if entry.label.ends_with(".arxlfs")
            && let Some(shared) = &s.documents.shared
        {
            return shared.download(space, id, ui);
        }
        ui.set_active_vault(space.into());
        if !focus(s, ui, key) {
            s.panels.open(key);
            s.refresh_documents(ui)?;
        }
        if ui.get_mobile() {
            ui.invoke_show_mobile_file();
        }
        s.remember_phone_file(ui)?;
        s.sync_status(ui)
    }));
    ui.on_close_tab(handle(|s, ui, key| {
        s.panels.close(key);
        if let Some(id) = s.panels.active() {
            ui.set_active_vault(address(id).0.into());
        }
        if ui.get_mobile() && s.panels.active().is_none() {
            ui.invoke_reveal_tree();
        }
        s.remember_phone_file(ui)?;
        s.refresh_documents(ui)
    }));
    ui.on_undo_file(handle(|s, ui, key| editors::history(s, ui, key, false)));
    let split = handle(|s, ui, _| {
        s.panels.split_right();
        s.refresh_documents(ui)
    });
    ui.on_split_right(move || split("".into()));
    let state = session.clone();
    let win = ui.as_weak();
    ui.global::<EditorControls>()
        .on_commit_field(move |file, block, field, value| {
            let Some(ui) = win.upgrade() else { return };
            if !focus(&mut state.borrow_mut(), &ui, &file) {
                return;
            }
            run_phone_action(
                &state,
                &win,
                Rc::new(move |s, _| {
                    let (space, id) = address(&file);
                    let block_id = editors::block_id(id, &block)?;
                    let views = shared::views(s.app.services());
                    let style = if space == DEMO {
                        shared::BlockStyle::Local
                    } else {
                        shared::BlockStyle::Shared
                    };
                    s.commit_action(space, |r| {
                        if field == "resolve-conflict" {
                            resolve_conflict(r, id, block_id, &value)
                        } else {
                            shared::edit_block(r, &block, &field, &value, &views, style)
                        }
                    })
                }),
            );
        });
    let edit = |workbook: bool| {
        let state = session.clone();
        let win = ui.as_weak();
        move |file: slint::SharedString,
              block: slint::SharedString,
              field: slint::SharedString,
              value: slint::SharedString| {
            let Some(ui) = win.upgrade() else { return };
            let mut s = state.borrow_mut();
            let result = (|| -> Result<()> {
                let (space, id) = address(&file);
                if !focus(&mut s, &ui, &file) {
                    return Err(arx_i18n::tr!("File panel already closed").into());
                }
                if workbook && s.viewer("arxs") != FileView::Workbook {
                    return Err(arx_i18n::tr!("Spreadsheet plugin disabled").into());
                }
                let views = shared::views(s.app.services());
                if !workbook && (field == "toggle-section" || field == "open-asset") {
                    let (owner, block_id): (String, String) = serde_json::from_str(&block)?;
                    if owner != id {
                        return Err(arx_i18n::tr!("Block belongs to another note").into());
                    }
                    let node = s.with_replica(space, |r| {
                        Ok(r.open_note_block(id, &block_id)?
                            .ok_or(arx_i18n::tr!("Block unavailable"))?)
                    })?;
                    if field == "toggle-section" && node.kind == "section" {
                        let folded = s
                            .documents
                            .collapsed_sections
                            .entry(file.to_string())
                            .or_default();
                        if !folded.remove(&block_id) {
                            folded.insert(block_id);
                        }
                        return s.refresh_documents(&ui);
                    }
                    if field == "open-asset" && compose_assets::accepts(&node.kind) {
                        let path = node.raw["attrs"]["path"].as_str().unwrap_or("");
                        let name = node.raw["attrs"]["name"]
                            .as_str()
                            .filter(|n| !n.is_empty())
                            .unwrap_or(path);
                        if space != DEMO && !s.documents.local.contains_key(space) {
                            let shared = s
                                .documents
                                .shared
                                .as_ref()
                                .ok_or(arx_i18n::tr!("Connect a shared vault"))?;
                            let pointer =
                                s.with_replica(space, |r| Ok(attachment_object(r, path)?.id))?;
                            return shared.download(space, &pointer, &ui);
                        }
                        let hash = compose_assets::hash(&s, space, path)
                            .ok_or(arx_i18n::tr!("Attachment unavailable in this vault"))?;
                        return crate::vault_import::open_asset(
                            s.app.services().get::<Store>()?,
                            space,
                            hash,
                            name,
                            &ui,
                        );
                    }
                    return Err(arx_i18n::tr!("Command unavailable").into());
                }
                if !workbook && field == "resolve-conflict" {
                    let block_id = editors::block_id(id, &block)?;
                    s.change_replica(space, |r| resolve_conflict(r, id, block_id, &value))?;
                    s.refresh_documents(&ui)?;
                    return s.sync_status(&ui);
                }
                if !workbook && field == "open-link" {
                    return s.follow_link(&ui, space, &block);
                }
                s.change_replica(space, |rep| {
                    if workbook {
                        return sheets_ui::edit_workbook(rep, id, &field, &value);
                    }
                    let (owner, _): (String, String) = serde_json::from_str(&block)?;
                    if owner != id {
                        return Err(arx_i18n::tr!("Block belongs to another note").into());
                    }
                    shared::edit_block(
                        rep,
                        &block,
                        &field,
                        &value,
                        &views,
                        if space == DEMO {
                            shared::BlockStyle::Local
                        } else {
                            shared::BlockStyle::Shared
                        },
                    )
                })?;
                if !workbook
                    && ui.get_vault_panels().iter().any(|panel| {
                        address(&panel.current.id).0 == space
                            && panel.blocks.iter().any(|b| b.kind == "live_block")
                    })
                {
                    s.refresh_documents(&ui)?;
                    return s.sync_status(&ui);
                }
                let panels = ui.get_vault_panels();
                for (index, mut panel) in panels.iter().enumerate() {
                    let editing = panel.current.id == file;
                    let (other_space, other_id) = address(&panel.current.id);
                    if other_space != space {
                        continue;
                    }
                    if panel.current.view == FileView::Workbook && (workbook || field != "text") {
                        s.with_replica(space, |r| {
                            if let Some(row) = sheets_ui::workbook(r, other_id)?
                                .rows
                                .iter()
                                .flat_map(|r| r.fields.iter())
                                .find(|f| f.key == field)
                            {
                                update_field(&panel.sheet.rows, &row.key, row.value);
                            }
                            Ok(())
                        })?;
                    } else if editing && !workbook {
                        if panel.blocks.iter().any(|row| {
                            (row.id == block
                                && row.extension_view
                                && row.kind != arx_editor::SHEET_BLOCK)
                                || row.paragraphs.iter().any(|part| part.id == block)
                        }) {
                            let next = model(s.with_replica(space, |r| {
                                document_rows(
                                    r,
                                    other_id,
                                    &views,
                                    space,
                                    s.documents
                                        .collapsed_sections
                                        .get(panel.current.id.as_str()),
                                )
                                .map(|(rows, _)| rows)
                            })?);
                            editors::sync_note_rows(&panel.blocks, &next);
                        } else if let Some(row) = panel.blocks.iter().find(|r| r.id == block) {
                            update_field(&row.rows, &field, value.clone());
                        }
                    } else if workbook && panel.current.view == FileView::Note {
                        let (next, _) = s.with_replica(space, |r| {
                            document_rows(
                                r,
                                other_id,
                                &views,
                                space,
                                s.documents
                                    .collapsed_sections
                                    .get(panel.current.id.as_str()),
                            )
                        })?;
                        for (a, b) in panel.blocks.iter().zip(next) {
                            if a.kind == arx_editor::SHEET_BLOCK
                                && let Some(cell) = b
                                    .rows
                                    .iter()
                                    .find_map(|r| r.fields.iter().find(|f| f.key == field))
                            {
                                update_field(&a.rows, &cell.key, cell.value);
                            }
                        }
                    }
                    if editing {
                        let (undo, redo) = s.with_replica(space, |r| {
                            Ok((r.can_undo_local_for(id), r.can_redo_local_for(id)))
                        })?;
                        if panel.can_undo != undo || panel.can_redo != redo {
                            panel.can_undo = undo;
                            panel.can_redo = redo;
                            panels.set_row_data(index, panel);
                        }
                    }
                }
                s.sync_status(&ui)
            })();
            if let Err(error) = result {
                ui.set_activity(error.to_string().into());
            }
        }
    };
    ui.on_edit_vault_block(edit(false));
    let cell = edit(true);
    ui.on_edit_vault_cell(move |file, key, value| cell(file, "".into(), key, value));
    let state = session.clone();
    let win = ui.as_weak();
    ui.on_back_document_link(move || {
        let Some(ui) = win.upgrade() else {
            return false;
        };
        let mut s = state.borrow_mut();
        let Some((from, _, _)) = s.documents.link_history.last() else {
            return false;
        };
        if s.panels.active() != Some(from.as_str()) {
            return false;
        }
        if let Some((_, previous, block)) = s.documents.link_history.pop() {
            s.documents.target.insert(previous.clone(), block);
            ui.set_active_vault(address(&previous).0.into());
            s.panels.open(previous);
            if let Err(e) = s
                .refresh_documents(&ui)
                .and_then(|_| s.remember_phone_file(&ui))
            {
                ui.set_activity(e.to_string().into());
            }
            return true;
        }
        false
    });
    crate::vault_import::wire(ui, session.clone());
    if let Some(shared) = &session.borrow().documents.shared {
        let state = Rc::downgrade(&session);
        let window = ui.as_weak();
        shared.on_change(move || {
            let (Some(state), Some(ui)) = (state.upgrade(), window.upgrade()) else {
                return;
            };
            if let Ok(s) = state.try_borrow()
                && let Err(error) = s
                    .refresh_tree(&ui)
                    .and_then(|_| s.refresh_documents(&ui))
                    .and_then(|_| s.sync_status(&ui))
            {
                ui.set_activity(error.to_string().into());
            }
        });
    }
    Ok(())
}

impl Session {
    fn follow_link(&mut self, ui: &MainWindow, space: &str, encoded: &str) -> Result<()> {
        let parts: serde_json::Value = serde_json::from_str(encoded)?;
        let owner = parts[0].as_str().ok_or(arx_i18n::tr!("Invalid link"))?;
        let source = parts[1]
            .as_str()
            .ok_or(arx_i18n::tr!("Missing block address"))?;
        let index = parts[2].as_u64().unwrap_or(0) as usize;
        let href = self.with_replica(space, |r| {
            let b = r
                .open_note_block(owner, source)?
                .ok_or(arx_i18n::tr!("Block unavailable"))?;
            Ok(crate::structures::document_links(&b.raw)
                .map(|(_, href)| href)
                .nth(index)
                .ok_or(arx_i18n::tr!("Link unavailable"))?
                .to_owned())
        })?;
        let path = percent_encoding::percent_decode_str(href.split('#').next().unwrap_or(""))
            .decode_utf8()?;
        if let Some(v) = self.documents.local.get(space)
            && let Some(hash) = v.assets.get(path.as_ref())
        {
            return crate::vault_import::open_asset(
                self.app.services().get::<Store>()?,
                space,
                hash,
                &path,
                ui,
            );
        }
        let (id, block) = self.with_replica(space, |r| note_navigation::resolve_href(r, &href))?;
        if path.ends_with(".arxlfs")
            && let Some(shared) = &self.documents.shared
        {
            return shared.download(space, &id, ui);
        }
        self.reveal_note(ui, space, &id, &block, owner, source)
    }

    fn reveal_note(
        &mut self,
        ui: &MainWindow,
        space: &str,
        id: &str,
        block: &str,
        owner: &str,
        source: &str,
    ) -> Result<()> {
        self.with_replica(space, |r| {
            r.object(id)?;
            if !block.is_empty() && r.open_note_block(id, block)?.is_none() {
                return Err(arx_i18n::tr!("Source block deleted").into());
            }
            Ok(())
        })?;
        let key = qualified(space, id);
        if !block.is_empty() && self.documents.collapsed_sections.contains_key(&key) {
            let ancestors = self.with_replica(space, |r| {
                let blocks = r.note_blocks(id)?;
                let target = blocks.iter().find(|b| b.id == block);
                Ok(blocks
                    .iter()
                    .filter(|b| {
                        b.kind == "section"
                            && target.is_some_and(|t| {
                                t.path.len() > b.path.len() && t.path.starts_with(&b.path)
                            })
                    })
                    .map(|b| b.id.clone())
                    .collect::<Vec<_>>())
            })?;
            if let Some(folded) = self.documents.collapsed_sections.get_mut(&key) {
                for ancestor in ancestors {
                    folded.remove(&ancestor);
                }
            }
        }
        if let Some(previous) = self.panels.active() {
            let previous_block = if source.is_empty() {
                self.documents
                    .target
                    .get(previous)
                    .cloned()
                    .unwrap_or_default()
            } else {
                serde_json::to_string(&(owner, source))?
            };
            self.documents
                .link_history
                .push((key.clone(), previous.to_owned(), previous_block));
        }
        self.documents
            .target
            .insert(key.clone(), serde_json::to_string(&(id, block))?);
        ui.set_active_vault(space.into());
        self.panels.open(key);
        self.remember_phone_file(ui)?;
        self.refresh_documents(ui)
    }
}
