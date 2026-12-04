use super::*;
use std::collections::{BTreeMap, BTreeSet};

type Id = SharedString;

#[derive(Clone, Copy)]
struct Bounds {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Bounds {
    fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
    fn overlaps(self, l: f32, t: f32, r: f32, b: f32) -> bool {
        self.x <= r && self.x + self.w >= l && self.y <= b && self.y + self.h >= t
    }
}

#[derive(Default)]
struct Selection {
    anchor: Id,
    coverage: Option<Coverage>,
    geometry: BTreeMap<Id, BTreeMap<(Id, bool), Bounds>>,
    visible: BTreeMap<Id, Rc<BTreeSet<Id>>>,
    visible_revision: Option<i32>,
    projection: Option<(Id, i32, Rc<Vec<arx_collaboration::NoteBlock>>)>,
    marquee_start: f32,
    marquee_rows: Vec<(String, Bounds)>,
}

struct Coverage {
    file: Id,
    revision: i32,
    roots: slint::ModelRc<Id>,
    descendants: BTreeSet<Id>,
}

impl Selection {
    fn rows(
        &mut self,
        ui: &MainWindow,
        session: &Session,
        file: &Id,
    ) -> Result<Rc<Vec<arx_collaboration::NoteBlock>>> {
        let version = ui.global::<crate::BlockSelectionControls>().get_revision();
        if let Some((cached, stamp, rows)) = &self.projection
            && cached == file
            && *stamp == version
        {
            return Ok(rows.clone());
        }
        let (space, note) = address(file);
        let rows = session.with_replica(space, |r| Ok(Rc::new(r.note_blocks(note)?)))?;
        self.projection = Some((file.clone(), version, rows.clone()));
        Ok(rows)
    }
}

fn selectable(block: &arx_collaboration::NoteBlock) -> bool {
    !matches!(
        block.kind.as_str(),
        "properties" | "page_properties" | "column" | "table_cell" | "table_row" | "table_header"
    )
}

fn encode(note: &str, id: &str) -> Id {
    serde_json::to_string(&(note, id))
        .expect("pair of strings")
        .into()
}

impl Selection {
    fn visible(&mut self, ui: &MainWindow, file: &Id) -> Rc<BTreeSet<Id>> {
        let version = ui.global::<crate::BlockSelectionControls>().get_revision();
        if self.visible_revision != Some(version) {
            self.visible.clear();
            for panel in ui.get_vault_panels().iter() {
                let mut visible = BTreeSet::new();
                for b in panel.blocks.iter() {
                    visible.insert(b.id);
                    if !b.container_handle.is_empty() {
                        visible.insert(b.container_handle);
                    }
                    visible.extend(b.paragraphs.iter().map(|p| p.id));
                }
                self.visible.insert(panel.current.id, Rc::new(visible));
            }
            self.geometry.retain(|file, rows| {
                let Some(live) = self.visible.get(file) else {
                    return false;
                };
                rows.retain(|(id, _), _| live.contains(id));
                true
            });
            self.visible_revision = Some(version);
        }
        self.visible.get(file).cloned().unwrap_or_default()
    }
}

fn publish(
    ui: &MainWindow,
    file: &Id,
    note: &str,
    rows: &[arx_collaboration::NoteBlock],
    wanted: &BTreeSet<String>,
) {
    let mut chosen: Vec<&arx_collaboration::NoteBlock> = Vec::new();
    for row in rows {
        if wanted.contains(&row.id)
            && selectable(row)
            && chosen
                .last()
                .is_none_or(|parent| !row.path.starts_with(&parent.path))
        {
            chosen.push(row);
        }
    }
    let ctrl = ui.global::<crate::BlockSelectionControls>();
    ctrl.set_file(file.clone());
    let ids: Vec<_> = chosen.into_iter().map(|r| encode(note, &r.id)).collect();
    if !ctrl.get_ids().iter().eq(ids.iter().cloned()) {
        ctrl.set_ids(model(ids));
    }
}

fn range_ids(rows: &[arx_collaboration::NoteBlock], a: &str, b: &str) -> BTreeSet<String> {
    let Some(a) = rows.iter().find(|r| r.id == a) else {
        return Default::default();
    };
    let Some(b) = rows.iter().find(|r| r.id == b) else {
        return Default::default();
    };
    if a.path == b.path {
        return [a.id.clone()].into();
    }
    let common = a
        .path
        .iter()
        .zip(&b.path)
        .take_while(|(a, b)| a == b)
        .count();
    let depth = common.min(a.path.len() - 1).min(b.path.len() - 1);
    let prefix = &a.path[..depth];
    if rows
        .iter()
        .any(|row| row.path == prefix && row.kind == "columns")
    {
        let (start, end) = if a.path < b.path {
            (&a.path, &b.path)
        } else {
            (&b.path, &a.path)
        };
        return rows
            .iter()
            .filter(|row| &row.path >= start && &row.path <= end && selectable(row))
            .map(|row| row.id.clone())
            .collect();
    }
    let (start, end) = (a.path[depth], b.path[depth]);
    rows.iter()
        .filter(|r| {
            r.path.len() == depth + 1
                && &r.path[..depth] == prefix
                && (start.min(end)..=start.max(end)).contains(&r.path[depth])
                && selectable(r)
        })
        .map(|r| r.id.clone())
        .collect()
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let ctrl = ui.global::<crate::BlockSelectionControls>();
    let cache = Rc::new(RefCell::new(Selection::default()));
    let geo = cache.clone();
    ctrl.on_bounds(move |file, id, root, x, y, w, h| {
        if file.is_empty() || id.is_empty() {
            return;
        }
        let mut cache = geo.borrow_mut();
        let rows = cache.geometry.entry(file).or_default();
        let key = (id, !root.is_empty());
        if w > 0. && h > 0. {
            rows.insert(key, Bounds { x, y, w, h });
        } else {
            rows.remove(&key);
        }
    });
    let geo = cache.clone();
    let win = ui.as_weak();
    ctrl.on_hit(move |file, x, y| {
        let Some(ui) = win.upgrade() else {
            return Id::default();
        };
        let mut geo = geo.borrow_mut();
        let live = geo.visible(&ui, &file);
        let Some(rows) = geo.geometry.get(&file) else {
            return Id::default();
        };
        rows.iter()
            .filter(|((id, _), r)| live.contains(id) && r.contains(x, y))
            .min_by(|((_, a), ra), ((_, b), rb)| {
                b.cmp(a)
                    .then_with(|| (ra.w * ra.h).total_cmp(&(rb.w * rb.h)))
            })
            .map(|((id, _), _)| id.clone())
            .unwrap_or_default()
    });
    let state = cache.clone();
    let win = ui.as_weak();
    let db = session.clone();
    ctrl.on_has(move |file, id, ids| {
        let Some(ui) = win.upgrade() else {
            return false;
        };
        let ctr = ui.global::<crate::BlockSelectionControls>();
        if ctr.get_file() != file || ids.row_count() == 0 {
            return false;
        }
        if ids.iter().any(|selected| selected == id) {
            return true;
        }
        let Ok(mut state) = state.try_borrow_mut() else {
            return false;
        };
        let revision = ctr.get_revision();
        if let Some(c) = &state.coverage
            && c.file == file
            && c.revision == revision
            && c.roots == ids
        {
            return c.descendants.contains(&id);
        }
        let (_, note) = address(&file);
        let Ok(db) = db.try_borrow() else {
            return false;
        };
        let Ok(rows) = state.rows(&ui, &db, &file) else {
            return false;
        };
        let wanted: BTreeSet<_> = ids.iter().filter_map(|s| block_id(note, &s).ok()).collect();
        let mut current: Option<&[usize]> = None;
        let mut descendants = BTreeSet::new();
        for row in rows.iter() {
            if wanted.contains(&row.id) {
                current = Some(&row.path);
            } else if current.is_some_and(|parent| row.path.starts_with(parent)) {
                descendants.insert(encode(note, &row.id));
            } else {
                current = None;
            }
        }
        let contains = descendants.contains(&id);
        state.coverage = Some(Coverage {
            file,
            revision,
            roots: ids,
            descendants,
        });
        contains
    });
    let win = ui.as_weak();
    let state = cache.clone();
    let db = session.clone();
    ctrl.on_pick(move |file, id, mode| {
        let Some(ui) = win.upgrade() else { return };
        let controls = ui.global::<crate::BlockSelectionControls>();
        if mode == "clear" {
            let mut s = state.borrow_mut();
            s.anchor = Id::default();
            s.coverage = None;
            drop(s);
            controls.set_ids(model(vec![]));
            controls.set_picking(false);
            controls.set_file(Id::default());
            return;
        }
        let mut s = state.borrow_mut();
        let same = controls.get_file() == file;
        let (_, note) = address(&file);
        let Ok(id) = block_id(note, &id) else { return };
        let Ok(rows) = s.rows(&ui, &db.borrow(), &file) else {
            return;
        };
        let mut wanted: BTreeSet<_> = if same {
            controls
                .get_ids()
                .iter()
                .filter_map(|s| block_id(note, &s).ok())
                .collect()
        } else {
            Default::default()
        };
        match mode.as_str() {
            "toggle" => {
                if !wanted.remove(&id) {
                    wanted.insert(id.clone());
                }
                s.anchor = encode(note, &id);
            }
            "extend" if same && !s.anchor.is_empty() => {
                wanted = range_ids(&rows, &block_id(note, &s.anchor).unwrap_or_default(), &id);
            }
            _ => {
                wanted = [id.clone()].into();
                s.anchor = encode(note, &id);
            }
        }
        publish(&ui, &file, note, &rows, &wanted);
    });
    let win = ui.as_weak();
    let state = cache.clone();
    let db = session.clone();
    ctrl.on_range(move |file, a, b| {
        let Some(ui) = win.upgrade() else { return };
        let (_, note) = address(&file);
        let (Ok(anchor), Ok(tip)) = (block_id(note, &a), block_id(note, &b)) else {
            return;
        };
        let mut s = state.borrow_mut();
        let Ok(rows) = s.rows(&ui, &db.borrow(), &file) else {
            return;
        };
        s.anchor = a;
        publish(&ui, &file, note, &rows, &range_ids(&rows, &anchor, &tip));
    });
    let win = ui.as_weak();
    let state = cache;
    let db = session.clone();
    ctrl.on_marquee(move |file, x, y, u, v| {
        let Some(ui) = win.upgrade() else { return };

        let (_, note) = address(&file);
        let mut s = state.borrow_mut();
        let Ok(rows) = s.rows(&ui, &db.borrow(), &file) else {
            return;
        };
        if !ui.global::<crate::BlockSelectionControls>().get_dragging() {
            s.marquee_start = y;
            let live = s.visible(&ui, &file);
            s.marquee_rows = s
                .geometry
                .get(&file)
                .into_iter()
                .flat_map(|rows| rows.iter())
                .filter(|((id, _), _)| live.contains(id))
                .filter_map(|((id, _), rect)| Some((block_id(note, id).ok()?, *rect)))
                .collect();
        }
        // Keep the original bounds in document coordinates. Offscreen delegates may stop notifying
        // changes to absolute position while their rows are clipped during autoscroll.
        let start = s.marquee_start;
        let tip = v - (y - start);
        let hits = s
            .marquee_rows
            .iter()
            .filter(|(_, r)| r.overlaps(x.min(u), start.min(tip), x.max(u), start.max(tip)))
            .map(|(id, _)| id.clone())
            .collect::<BTreeSet<_>>();
        if let Some(first) = rows.iter().find(|r| hits.contains(&r.id)) {
            s.anchor = encode(note, &first.id);
        }
        publish(&ui, &file, note, &rows, &hits);
    });
    let win = ui.as_weak();
    ctrl.on_command(move |file, target, action| {
        let Some(ui) = win.upgrade() else {
            return false;
        };
        let ctr = ui.global::<crate::BlockSelectionControls>();
        if action == "clear" {
            let (space, note) = address(&file);
            let first = ctr
                .get_ids()
                .row_data(0)
                .and_then(|id| block_id(note, &id).ok());
            let editable = session
                .borrow()
                .with_replica(space, |r| {
                    let rows = r.note_blocks(note)?;
                    Ok(first
                        .and_then(|id| rows.iter().find(|row| row.id == id))
                        .and_then(|root| {
                            rows.iter()
                                .find(|row| row.editable_text && row.path.starts_with(&root.path))
                        })
                        .map(|row| encode(note, &row.id)))
                })
                .ok()
                .flatten();
            ctr.invoke_pick(file.clone(), Id::default(), "clear".into());
            if let Some(block) = editable {
                restore_focus(
                    &ui,
                    crate::BlockFocus {
                        file,
                        block,
                        anchor: 0,
                        cursor: 0,
                    },
                );
            }
            return true;
        }
        if action == "select-all" {
            let (space, note) = address(&file);
            let Ok(rows) = session
                .borrow()
                .with_replica(space, |r| Ok(r.note_blocks(note)?))
            else {
                return false;
            };
            let roots = rows
                .iter()
                .filter(|row| row.path.len() == 1 && selectable(row))
                .map(|row| row.id.clone())
                .collect::<BTreeSet<_>>();
            if roots.is_empty() {
                return false;
            }
            if let Some(first) = rows.iter().find(|r| roots.contains(&r.id)) {
                ctr.invoke_pick(file.clone(), encode(note, &first.id), "single".into());
            }
            publish(&ui, &file, note, &rows, &roots);
            ctr.set_focus_serial(ctr.get_focus_serial().wrapping_add(1));
            return true;
        }
        if action == "select" {
            ctr.set_picking(true);
            ctr.invoke_pick(file, target, "single".into());
            ctr.set_focus_serial(ctr.get_focus_serial().wrapping_add(1));
            return true;
        }
        if matches!(action.as_str(), "copy" | "cut" | "paste") {
            let ids = ctr.get_ids();
            let target = if action == "paste" && ctr.get_file() == file && ids.row_count() > 0 {
                ids.row_data(ids.row_count() - 1).unwrap_or(target)
            } else {
                target
            };
            return ui
                .global::<crate::BlockClipboard>()
                .invoke_run(file, target, action);
        }
        let (space, note) = address(&file);
        let ids = current(&ui, &file, note);
        if ids.is_empty() {
            return false;
        }
        let result = update(&session, &win, |s, ui| {
            if !focus(s, ui, &file) {
                return Ok(false);
            }
            let inserted = s.change_replica(space, |r| match action.as_str() {
                "delete" => {
                    r.delete_block_group(note, &ids)?;
                    Ok(Vec::new())
                }
                "indent" | "outdent" => Ok(r.indent_list_items(note, &ids, action == "outdent")?),
                "duplicate" => Ok(r.duplicate_block_group(note, &ids)?),
                "up" | "down" => {
                    let rows = r.note_blocks(note)?;
                    let roots: Vec<_> = rows.iter().filter(|row| ids.contains(&row.id)).collect();
                    let edge = if action == "up" {
                        roots.first()
                    } else {
                        roots.last()
                    }
                    .ok_or(arx_i18n::tr!("Blocks unavailable"))?;
                    let parent = &edge.path[..edge.path.len() - 1];
                    if !roots
                        .iter()
                        .all(|row| &row.path[..row.path.len() - 1] == parent)
                    {
                        return Err(arx_i18n::tr!("Blocks are in different containers").into());
                    }
                    let mut siblings = rows.iter().filter(|row| {
                        row.path.len() == parent.len() + 1
                            && &row.path[..parent.len()] == parent
                            && selectable(row)
                    });
                    let dest = if action == "up" {
                        siblings
                            .rfind(|row| row.path < edge.path)
                            .map(|r| arx_collaboration::BlockDestination::Before(r.id.clone()))
                    } else {
                        siblings
                            .find(|row| row.path > edge.path)
                            .map(|r| arx_collaboration::BlockDestination::After(r.id.clone()))
                    };
                    if let Some(dest) = dest {
                        r.move_block_group(note, &ids, dest)?;
                    }
                    Ok(ids.clone())
                }
                _ => Err(arx_i18n::tr!("Unknown selection command").into()),
            })?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            ctr.set_ids(model(inserted.iter().map(|id| encode(note, id)).collect()));
            Ok(true)
        });
        if result && action == "delete" {
            ctr.invoke_pick(file, Id::default(), "clear".into());
        }
        result
    });
}

pub(in crate::documents) fn reconcile(session: &Session, ui: &MainWindow) -> Result<()> {
    let ctrl = ui.global::<crate::BlockSelectionControls>();
    ctrl.set_revision(ctrl.get_revision().wrapping_add(1));
    let ids = ctrl.get_ids();
    let file = ctrl.get_file();
    if file.is_empty() || ids.row_count() == 0 {
        return Ok(());
    }
    let panel = ui.get_vault_panels().iter().find(|p| p.current.id == file);
    if let Some(panel) = panel {
        let (space, note) = address(&file);
        let rows = session.with_replica(space, |r| Ok(r.note_blocks(note)?))?;
        let visible: BTreeSet<_> = panel
            .blocks
            .iter()
            .flat_map(|b| {
                std::iter::once(b.id)
                    .chain(b.paragraphs.iter().map(|p| p.id))
                    .collect::<Vec<_>>()
            })
            .filter_map(|id| block_id(note, &id).ok())
            .collect();
        let paths: BTreeSet<&[usize]> = rows
            .iter()
            .filter(|row| visible.contains(&row.id))
            .flat_map(|row| (1..=row.path.len()).map(|n| &row.path[..n]))
            .collect();
        let live: BTreeSet<_> = rows
            .iter()
            .filter(|row| paths.contains(row.path.as_slice()))
            .map(|row| encode(note, &row.id))
            .collect();
        let kept: Vec<_> = ids.iter().filter(|id| live.contains(id)).collect();
        if kept.len() == ids.row_count() {
            return Ok(());
        }
        if !kept.is_empty() {
            ctrl.set_ids(model(kept));
            return Ok(());
        }
    }
    ctrl.invoke_pick(file, Id::default(), "clear".into());
    Ok(())
}

pub(super) fn current(ui: &MainWindow, file: &str, note: &str) -> Vec<String> {
    let ctr = ui.global::<crate::BlockSelectionControls>();
    if ctr.get_file() != file {
        return vec![];
    }
    ctr.get_ids()
        .iter()
        .filter_map(|id| block_id(note, &id).ok())
        .collect()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use slint::{
        LogicalPosition, LogicalSize,
        platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations},
    };

    #[test]
    fn drag_a_selection_between_open_notes_and_undo_from_its_destination() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let session = Rc::new(RefCell::new(Session::open(crate::storage::Store {
            dir: temp.path().into(),
        })?));
        let ui = MainWindow::new()?;
        crate::documents::wire(&ui, session.clone())?;
        let space = session.borrow_mut().create_vault(&ui, "Маршруты")?;
        let controls = ui.global::<EditorControls>();
        assert!(controls.invoke_create_file(space.as_str().into(), "Первая.arx".into()));
        let panel = |i| ui.get_vault_panels().row_data(i).unwrap();
        let source = panel(0).current.id;
        let first = panel(0).blocks.row_data(0).unwrap().id;
        controls.invoke_run_block_action(source.clone(), first.clone(), "insert-code".into());
        let next = panel(0).blocks.row_data(1).unwrap().id;
        assert!(controls.invoke_create_file(space.as_str().into(), "Вторая.arx".into()));
        let target = panel(0).current.id;
        let anchor = panel(0).blocks.row_data(0).unwrap().id;
        ui.invoke_split_right();
        ui.invoke_open_file(source.clone());
        assert_eq!(panel(0).current.id, source);
        assert_eq!(panel(1).current.id, target);
        let selection = ui.global::<crate::BlockSelectionControls>();
        selection.invoke_range(source.clone(), next.clone(), first.clone());
        let drag = controls.invoke_drag_block(
            source.clone(),
            "".into(),
            first.clone(),
            selection.get_ids(),
        );
        selection.invoke_pick(source.clone(), next.clone(), "single".into());
        assert!(controls.invoke_can_drop_block(
            drag.clone(),
            target.clone(),
            "".into(),
            anchor.clone()
        ));
        assert!(controls.invoke_move_block(drag, target.clone(), anchor, true));
        let (s, t) = (address(&source).1, address(&target).1);
        let id = block_id(s, &first)?;
        assert_eq!(selection.get_file(), target);
        assert!(session.borrow().with_replica(&space, |r| Ok(
            r.resolve_block_owner(s, &id)?.as_deref() == Some(t)
        ))?);
        ui.invoke_undo_file(target);
        assert_eq!(panel(0).blocks.row_data(0).unwrap().id, first);
        assert_eq!(panel(0).blocks.row_data(1).unwrap().id, next);
        assert_eq!(panel(1).blocks.row_count(), 1);
        Ok(())
    }

    #[test]
    fn holding_a_marquee_at_viewport_edges_scrolls_and_shrinks_the_same_range() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let session = Rc::new(RefCell::new(Session::open(crate::storage::Store {
            dir: temp.path().into(),
        })?));
        let note = session.borrow().workspace.note_id.clone();
        let content:Vec<_>=(0..35).map(|i| serde_json::json!({"type":"heading","attrs":{"level":2,"arxId":format!("h{i}")},"content":[{"type":"text","text":format!("Этап {}",i+1)}]})).collect();
        let source = serde_json::json!({"version":1,"doc":{"type":"doc","content":content}});
        session
            .borrow_mut()
            .workspace
            .replica
            .apply_external(&note, &serde_json::to_vec(&source)?)?;
        let ui = MainWindow::new()?;
        crate::wire_navigation(&ui, session.clone())?;
        crate::documents::wire(&ui, session.clone())?;
        ui.show()?;
        ui.window().set_size(LogicalSize::new(1060., 740.));
        ui.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        let tick = || {
            update_timers_and_animations();
            ui.window().take_snapshot().unwrap();
        };
        tick();
        let ctrl = ui.global::<crate::BlockSelectionControls>();
        let file = ui.get_vault_panels().row_data(0).unwrap().current.id;
        let y = (100..500)
            .find(|y| ctrl.invoke_hit(file.clone(), 420., *y as f32) == encode(&note, "h0"))
            .unwrap() as f32
            + 8.;
        let button = PointerEventButton::Left;
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: LogicalPosition::new(996., y),
            button,
        });
        let fly = |y| {
            ui.window().dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(450., y),
            });
            tick();
        };
        std::thread::sleep(std::time::Duration::from_millis(110));
        tick();
        fly(724.);
        let initial = ctrl.get_ids().row_count();
        assert!(initial > 2);
        let edge = || {
            for _ in 0..14 {
                std::thread::sleep(std::time::Duration::from_millis(35));
                tick();
            }
        };
        edge();
        assert!(ctrl.get_ids().row_count() > initial + 2);
        assert_eq!(ctrl.get_ids().row_data(0).unwrap(), encode(&note, "h0"));
        fly(85.);
        edge();
        assert!(ctrl.get_ids().row_count() < initial);
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: LogicalPosition::new(450., 85.),
            button,
        });
        assert!(!ctrl.get_dragging());
        Ok(())
    }

    #[test]
    fn drag_from_page_margin_selects_and_reverses_real_blocks_and_duplicates_together() -> Result<()>
    {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let session = Rc::new(RefCell::new(Session::open(crate::storage::Store {
            dir: temp.path().into(),
        })?));
        let note = session.borrow().workspace.note_id.clone();
        let data = serde_json::json!({"version":1,"doc":{"type":"doc","content":[
            {"type":"heading","attrs":{"level":2,"arxId":"plan"},"content":[{"type":"text","text":"План экспедиции"}]},
            {"type":"paragraph","attrs":{"arxId":"route"},"content":[{"type":"text","text":"Сверить маршрут и прогноз погоды."}]},
            {"type":"paragraph","attrs":{"arxId":"team"},"content":[{"type":"text","text":"Согласовать время встречи с группой."}]},
            {"type":"heading","attrs":{"level":2,"arxId":"gear"},"content":[{"type":"text","text":"Снаряжение"}]},
            {"type":"paragraph","attrs":{"arxId":"bag"},"content":[{"type":"text","text":"Проверить содержимое рюкзака."}]}
        ]}});
        session
            .borrow_mut()
            .workspace
            .replica
            .apply_external(&note, &serde_json::to_vec(&data)?)?;
        let ui = MainWindow::new()?;
        crate::wire_navigation(&ui, session.clone())?;
        crate::documents::wire(&ui, session.clone())?;
        ui.show()?;
        ui.window().set_size(LogicalSize::new(1060., 740.));
        ui.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        let shot = || {
            update_timers_and_animations();
            ui.window().take_snapshot().unwrap()
        };
        shot();
        let ctrl = ui.global::<crate::BlockSelectionControls>();
        let file = ui.get_vault_panels().row_data(0).unwrap().current.id;
        let text_x = 420.;
        let find = |id: &str| {
            let encoded = encode(&note, id);
            (100..500)
                .find(|y| ctrl.invoke_hit(file.clone(), text_x, *y as f32) == encoded)
                .unwrap_or_else(|| panic!("missing rendered block {id}")) as f32
                + 3.
        };
        let (first, second, third, last) =
            (find("plan"), find("route"), find("team"), find("gear"));
        let right_edge = (420..1050)
            .rev()
            .find(|x| ctrl.invoke_hit(file.clone(), *x as f32, first) == encode(&note, "plan"))
            .unwrap() as f32;
        let start = LogicalPosition::new(right_edge + 10., first);
        let move_to = |x, y| {
            ui.window().dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(x, y),
            });
            update_timers_and_animations();
        };
        let button = PointerEventButton::Left;
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: start,
            button,
        });
        std::thread::sleep(std::time::Duration::from_millis(110));
        update_timers_and_animations();
        move_to(text_x, second);
        move_to(text_x, last);
        let selected = || {
            ctrl.get_ids()
                .iter()
                .map(|id| block_id(&note, &id).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(selected(), ["plan", "route", "team", "gear"]);
        move_to(text_x, third);
        assert_eq!(selected(), ["plan", "route", "team"]);
        let snapshot = shot();
        if let Some(path) = std::env::var_os("ARX_BLOCK_SELECTION_PNG") {
            let pixels = snapshot
                .as_slice()
                .iter()
                .flat_map(|p| [p.r, p.g, p.b, p.a])
                .collect::<Vec<_>>();
            image::save_buffer(
                path,
                &pixels,
                snapshot.width(),
                snapshot.height(),
                image::ColorType::Rgba8,
            )?;
        }
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: LogicalPosition::new(text_x, third),
            button,
        });
        let key = |key: SharedString| {
            ui.window()
                .dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text: key });
            update_timers_and_animations();
        };
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        key("d".into());
        ui.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        let ids = || {
            session
                .borrow()
                .workspace
                .replica
                .note_blocks(&note)
                .unwrap()
                .into_iter()
                .map(|b| b.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids().len(), 8);
        ui.invoke_undo_file(file.clone());
        assert_eq!(ids(), ["plan", "route", "team", "gear", "bag"]);
        ctrl.invoke_pick(file.clone(), encode(&note, "route"), "single".into());
        ctrl.invoke_pick(file.clone(), encode(&note, "gear"), "extend".into());
        assert_eq!(selected(), ["route", "team", "gear"]);
        ctrl.invoke_pick(file.clone(), encode(&note, "team"), "toggle".into());
        assert_eq!(selected(), ["route", "gear"]);
        let menu = ui
            .global::<EditorControls>()
            .invoke_block_actions(file.clone(), encode(&note, "route"));
        assert!(menu.iter().any(|entry| entry.id == "group-down"));
        ui.global::<EditorControls>().invoke_run_block_action(
            file.clone(),
            encode(&note, "route"),
            "group-down".into(),
        );
        assert_eq!(ids(), ["plan", "team", "bag", "route", "gear"]);
        ui.invoke_undo_file(file);
        assert_eq!(ids(), ["plan", "route", "team", "gear", "bag"]);
        Ok(())
    }
}
