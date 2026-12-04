use arx_core::runtime::ServicePlugin;
use arx_hotkeys::{Binding, Bindings, Layer, Layers};

pub(super) fn plugin() -> ServicePlugin {
    ServicePlugin::new("workspace-keymap", |ctx| {
        let layers = [
            ("app", "Приложение"),
            ("document", "Заметка"),
            ("workbook", "Рабочая книга"),
            ("source", "Исходный текст файла"),
            ("prose", "Редактирование абзаца"),
            ("blocks", "Выбранные блоки"),
            ("cells", "Диапазон ячеек"),
            ("text", "Текстовое поле"),
            ("dialog-text", "Текст в диалоге"),
            ("dialog", "Диалог"),
            ("menu", "Меню"),
            ("navigator", "Навигация по заметке"),
            ("slash", "Вставка блока"),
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
                ("copy", "Mod+C", "Копировать"),
                ("cut", "Mod+X", "Вырезать"),
                ("paste", "Mod+V", "Вставить"),
                ("select-all", "Mod+A", "Выделить всё"),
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
                ("undo", "Mod+Z", "Отменить"),
                ("redo", "Mod+Shift+Z", "Повторить"),
                ("redo-alt", "Mod+Y", "Повторить (второе сочетание)"),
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
                ("left", "", "ArrowLeft", "на символ влево"),
                ("right", "", "ArrowRight", "на символ вправо"),
                ("up", "", "ArrowUp", "на строку вверх"),
                ("down", "", "ArrowDown", "на строку вниз"),
                ("page-up", "", "PageUp", "на страницу вверх"),
                ("page-down", "", "PageDown", "на страницу вниз"),
                ("word-left", word, "ArrowLeft", "на слово влево"),
                ("word-right", word, "ArrowRight", "на слово вправо"),
                ("paragraph-start", word, "ArrowUp", "к началу абзаца"),
                ("paragraph-end", word, "ArrowDown", "к концу абзаца"),
                ("line-start", line_mod, line_start, "к началу строки"),
                ("line-end", line_mod, line_end, "к концу строки"),
                ("text-start", "Mod+", text_start, "к началу текста"),
                ("text-end", "Mod+", text_end, "к концу текста"),
            ] {
                for (action, shift, verb) in [
                    ("move", "", "Переместить курсор"),
                    ("select", "Shift+", "Расширить выделение"),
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
            ("app", "save", "Mod+S", "Сохранить изменения"),
            ("app", "back", "Escape", "Назад"),
            ("dialog", "close", "Escape", "Закрыть диалог"),
            ("menu", "close", "Escape", "Закрыть меню"),
            ("document", "find", "Mod+F", "Найти в заметке"),
            ("document", "next", "F3", "Следующее совпадение"),
            ("document", "previous", "Shift+F3", "Предыдущее совпадение"),
            ("blocks", "duplicate", "Mod+D", "Дублировать блоки"),
            ("blocks", "clear", "Escape", "Снять выделение"),
            ("blocks", "delete", "Delete", "Удалить блоки"),
            (
                "blocks",
                "backspace",
                "Backspace",
                "Удалить блоки (Backspace)",
            ),
            ("cells", "clear", "Escape", "Снять выделение ячеек"),
            ("prose", "strong", "Mod+B", "Полужирный"),
            ("prose", "em", "Mod+I", "Курсив"),
            ("prose", "underline", "Mod+U", "Подчеркнуть"),
            ("prose", "code", "Mod+E", "Моноширинный"),
            ("prose", "link", "Mod+K", "Ссылка"),
            ("prose", "strike", "Mod+Shift+X", "Зачеркнуть"),
            ("prose", "highlight", "Mod+Shift+H", "Выделить цветом"),
            ("prose", "inline_math", "Mod+Shift+E", "Строчная формула"),
            ("prose", "enter", "Enter", "Разделить абзац"),
            ("prose", "after", "Mod+Enter", "Выйти из контейнера"),
            (
                "prose",
                "indent",
                "Tab",
                "Увеличить отступ или перейти к следующей ячейке",
            ),
            (
                "prose",
                "outdent",
                "Shift+Tab",
                "Уменьшить отступ или вернуться к ячейке",
            ),
            ("prose", "left", "ArrowLeft", "Курсор влево"),
            ("prose", "right", "ArrowRight", "Курсор вправо"),
            ("prose", "backspace", "Backspace", "Удалить слева"),
            ("prose", "delete", "Delete", "Удалить справа"),
        ] {
            add(layer, action, key, label, false);
        }
        for layer in ["navigator", "slash", "menu"] {
            for (action, key, label) in [
                ("previous", "ArrowUp", "Предыдущий пункт"),
                ("next", "ArrowDown", "Следующий пункт"),
                ("choose", "Enter", "Выбрать пункт"),
            ] {
                add(layer, action, key, label, layer == "menu");
            }
        }
        add("slash", "close", "Escape", "Закрыть меню вставки", false);
        ctx.contribute("workspace", Bindings(bindings))
    })
    .contributes::<Layers>()
    .contributes::<Bindings>()
}
