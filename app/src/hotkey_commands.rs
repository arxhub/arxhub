use arx_core::runtime::ServicePlugin;
use arx_hotkeys::{Binding, Bindings, Layer, Layers};

pub(super) fn plugin() -> ServicePlugin {
    ServicePlugin::new("workspace-keymap", |ctx| {
        let layers = [
            ("app", arx_i18n::msgid!("Application")),
            ("document", arx_i18n::msgid!("Note")),
            ("workbook", arx_i18n::msgid!("Workbook")),
            ("source", arx_i18n::msgid!("File source")),
            ("prose", arx_i18n::msgid!("Paragraph editing")),
            ("blocks", arx_i18n::msgid!("Selected blocks")),
            ("cells", arx_i18n::msgid!("Cell range")),
            ("text", arx_i18n::msgid!("Text field")),
            ("dialog-text", arx_i18n::msgid!("Dialog text")),
            ("dialog", arx_i18n::msgid!("Dialog")),
            ("menu", arx_i18n::msgid!("Menu")),
            ("navigator", arx_i18n::msgid!("Note navigation")),
            ("slash", arx_i18n::msgid!("Block insertion")),
        ];
        ctx.contribute(
            "workspace",
            Layers(
                layers
                    .iter()
                    .map(|(id, name)| Layer::new(id, name))
                    .collect(),
            ),
        )?;
        let mut bindings = Vec::new();
        let mut add = |layer: &str, action: &str, chord: &str, label: &str, native: bool| {
            let id = format!("{layer}.{action}");
            bindings.push(if native {
                Binding::native(&id, layer, chord, label)
            } else {
                Binding::new(&id, layer, chord, label)
            });
        };
        for layer in ["blocks", "cells", "text", "dialog-text"] {
            for (action, key, label) in [
                ("copy", "Mod+C", arx_i18n::msgid!("Copy")),
                ("cut", "Mod+X", arx_i18n::msgid!("Cut")),
                ("paste", "Mod+V", arx_i18n::msgid!("Paste")),
                ("select-all", "Mod+A", arx_i18n::msgid!("Select all")),
            ] {
                add(
                    layer,
                    action,
                    key,
                    label,
                    matches!(layer, "text" | "dialog-text"),
                );
            }
        }
        for layer in ["document", "workbook", "source", "text", "dialog-text"] {
            for (action, key, label) in [
                ("undo", "Mod+Z", arx_i18n::msgid!("Undo")),
                ("redo", "Mod+Shift+Z", arx_i18n::msgid!("Redo")),
                ("redo-alt", "Mod+Y", arx_i18n::msgid!("Redo (alternative)")),
            ] {
                add(
                    layer,
                    action,
                    key,
                    label,
                    matches!(layer, "text" | "dialog-text"),
                );
            }
        }
        let apple = i_slint_core::is_apple_platform();
        let word = if apple { "Alt+" } else { "Mod+" };
        let (line_mod, line_start, line_end, text_start, text_end) = if apple {
            ("Mod+", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown")
        } else {
            ("", "Home", "End", "Home", "End")
        };
        for layer in ["text", "dialog-text"] {
            for (direction, modifier, key, label) in [
                (
                    "left",
                    "",
                    "ArrowLeft",
                    arx_i18n::msgid!("one character left"),
                ),
                (
                    "right",
                    "",
                    "ArrowRight",
                    arx_i18n::msgid!("one character right"),
                ),
                ("up", "", "ArrowUp", arx_i18n::msgid!("one line up")),
                ("down", "", "ArrowDown", arx_i18n::msgid!("one line down")),
                ("page-up", "", "PageUp", arx_i18n::msgid!("one page up")),
                (
                    "page-down",
                    "",
                    "PageDown",
                    arx_i18n::msgid!("one page down"),
                ),
                (
                    "word-left",
                    word,
                    "ArrowLeft",
                    arx_i18n::msgid!("one word left"),
                ),
                (
                    "word-right",
                    word,
                    "ArrowRight",
                    arx_i18n::msgid!("one word right"),
                ),
                (
                    "paragraph-start",
                    word,
                    "ArrowUp",
                    arx_i18n::msgid!("to paragraph start"),
                ),
                (
                    "paragraph-end",
                    word,
                    "ArrowDown",
                    arx_i18n::msgid!("to paragraph end"),
                ),
                (
                    "line-start",
                    line_mod,
                    line_start,
                    arx_i18n::msgid!("to line start"),
                ),
                (
                    "line-end",
                    line_mod,
                    line_end,
                    arx_i18n::msgid!("to line end"),
                ),
                (
                    "text-start",
                    "Mod+",
                    text_start,
                    arx_i18n::msgid!("to text start"),
                ),
                (
                    "text-end",
                    "Mod+",
                    text_end,
                    arx_i18n::msgid!("to text end"),
                ),
            ] {
                for (action, shift, verb) in [
                    ("move", "", arx_i18n::msgid!("Move cursor")),
                    ("select", "Shift+", arx_i18n::msgid!("Extend selection")),
                ] {
                    add(
                        layer,
                        &format!("{action}-{direction}"),
                        &format!("{modifier}{shift}{key}"),
                        &format!("{verb} {label}"),
                        true,
                    );
                }
            }
        }
        for (layer, action, key, label) in [
            ("app", "save", "Mod+S", arx_i18n::msgid!("Save changes")),
            ("app", "back", "Escape", arx_i18n::msgid!("Back")),
            (
                "dialog",
                "close",
                "Escape",
                arx_i18n::msgid!("Close dialog"),
            ),
            ("menu", "close", "Escape", arx_i18n::msgid!("Close menu")),
            (
                "document",
                "find",
                "Mod+F",
                arx_i18n::msgid!("Find in note"),
            ),
            ("document", "next", "F3", arx_i18n::msgid!("Next match")),
            (
                "document",
                "previous",
                "Shift+F3",
                arx_i18n::msgid!("Previous match"),
            ),
            (
                "blocks",
                "duplicate",
                "Mod+D",
                arx_i18n::msgid!("Duplicate blocks"),
            ),
            (
                "blocks",
                "clear",
                "Escape",
                arx_i18n::msgid!("Clear selection"),
            ),
            (
                "blocks",
                "delete",
                "Delete",
                arx_i18n::msgid!("Delete blocks"),
            ),
            (
                "blocks",
                "backspace",
                "Backspace",
                arx_i18n::msgid!("Delete blocks (Backspace)"),
            ),
            (
                "cells",
                "clear",
                "Escape",
                arx_i18n::msgid!("Clear cell selection"),
            ),
            ("prose", "strong", "Mod+B", arx_i18n::msgid!("Bold")),
            ("prose", "em", "Mod+I", arx_i18n::msgid!("Italic")),
            ("prose", "underline", "Mod+U", arx_i18n::msgid!("Underline")),
            ("prose", "code", "Mod+E", arx_i18n::msgid!("Monospace")),
            ("prose", "link", "Mod+K", arx_i18n::msgid!("Link")),
            (
                "prose",
                "strike",
                "Mod+Shift+X",
                arx_i18n::msgid!("Strikethrough"),
            ),
            (
                "prose",
                "highlight",
                "Mod+Shift+H",
                arx_i18n::msgid!("Highlight"),
            ),
            (
                "prose",
                "inline_math",
                "Mod+Shift+E",
                arx_i18n::msgid!("Inline formula"),
            ),
            (
                "prose",
                "enter",
                "Enter",
                arx_i18n::msgid!("Split paragraph"),
            ),
            (
                "prose",
                "after",
                "Mod+Enter",
                arx_i18n::msgid!("Leave container"),
            ),
            (
                "prose",
                "indent",
                "Tab",
                arx_i18n::msgid!("Indent or go to next cell"),
            ),
            (
                "prose",
                "outdent",
                "Shift+Tab",
                arx_i18n::msgid!("Outdent or go to previous cell"),
            ),
            (
                "prose",
                "left",
                "ArrowLeft",
                arx_i18n::msgid!("Cursor left"),
            ),
            (
                "prose",
                "right",
                "ArrowRight",
                arx_i18n::msgid!("Cursor right"),
            ),
            (
                "prose",
                "backspace",
                "Backspace",
                arx_i18n::msgid!("Delete left"),
            ),
            (
                "prose",
                "delete",
                "Delete",
                arx_i18n::msgid!("Delete right"),
            ),
        ] {
            add(layer, action, key, label, false);
        }
        add(
            "slash",
            "complete",
            "Tab",
            arx_i18n::msgid!("Accept completion"),
            false,
        );
        for layer in ["source", "blocks"] {
            add(layer, "indent", "Tab", arx_i18n::msgid!("Indent"), false);
            add(
                layer,
                "outdent",
                "Shift+Tab",
                arx_i18n::msgid!("Outdent"),
                false,
            );
        }
        for layer in ["navigator", "slash", "menu"] {
            for (action, key, label) in [
                ("previous", "ArrowUp", arx_i18n::msgid!("Previous item")),
                ("next", "ArrowDown", arx_i18n::msgid!("Next item")),
                ("choose", "Enter", arx_i18n::msgid!("Select item")),
            ] {
                add(layer, action, key, label, layer == "menu");
            }
        }
        add(
            "slash",
            "close",
            "Escape",
            arx_i18n::msgid!("Close insertion menu"),
            false,
        );
        ctx.contribute("workspace", Bindings(bindings))
    })
    .contributes::<Layers>()
    .contributes::<Bindings>()
}
