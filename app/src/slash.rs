use super::*;
use crate::{BlockFocus, SlashPicker, block_actions};

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let picker = ui.global::<SlashPicker>();
    picker.on_suffix(|source, label| {
        let Some(query) = source.strip_prefix('/').filter(|s| !s.is_empty()) else {
            return Default::default();
        };
        let end = label
            .char_indices()
            .nth(query.chars().count())
            .map_or(label.len(), |(i, _)| i);
        if label[..end].to_lowercase() == query.to_lowercase() {
            label[end..].into()
        } else {
            Default::default()
        }
    });
    picker.on_prefix_action(|value, cursor| {
        if usize::try_from(cursor) != Ok(value.len()) {
            return Default::default();
        }
        match value.as_str() {
            "#" => "insert-heading",
            "##" => "insert-heading-2",
            "###" => "insert-heading-3",
            "-" | "*" | "+" => "insert-list",
            "1." => "insert-ordered-list",
            "[]" | "[ ]" => "insert-tasks",
            "\"" => "insert-quote",
            ">" => "section",
            source if block_actions::fence_language(source).is_some() => "insert-code",
            _ => "",
        }
        .into()
    });
    picker.on_valid_query(|value, cursor| {
        usize::try_from(cursor) == Ok(value.len())
            && value
                .strip_prefix('/')
                .is_some_and(|query| !query.contains(['/', '\n', '\r']))
    });
    let state = session.clone();
    picker.on_candidates(move |source| {
        model(block_actions::insertions(
            state.borrow().app.services(),
            source.strip_prefix('/').unwrap_or(&source),
        ))
    });
    let window = ui.as_weak();
    picker.on_apply(move |key, encoded, source, from_button, action| {
        editors::update(&session, &window, |s, ui| {
            if !focus(s, ui, &key) {
                return Ok(false);
            }
            let (space, note) = address(&key);
            let block = editors::block_id(note, &encoded)?;
            let action = block_actions::resolve(s.app.services(), &action)?;
            let next = s.change_replica(space, |r| {
                action.insert_at(r, note, &block, (!from_button).then_some(source.as_str()))
            })?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            if let Some(next) = next {
                editors::restore_focus(
                    ui,
                    BlockFocus {
                        file: key.clone(),
                        block: serde_json::to_string(&(note, next))?.into(),
                        anchor: 0,
                        cursor: 0,
                    },
                );
            }
            Ok(true)
        })
    });
}
