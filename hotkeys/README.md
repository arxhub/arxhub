# Горячие клавиши Rust-приложения

`arx-hotkeys` публикует `Registry` через `arx_core::runtime::Runtime`. Каждый плагин объявляет команды с постоянными идентификаторами и может добавить именованную область для своего окна или инструмента. Область активна, пока владелец фокуса удерживает `ActiveLayer`.

```rust
use arx_core::runtime::{Runtime, ServicePlugin};
use arx_hotkeys::{Binding, Bindings, Layer, Layers, Registry};
use std::cell::Cell;
use std::rc::Rc;

let zoom = Rc::new(Cell::new(1.0));
let view = zoom.clone();
let graph = ServicePlugin::new("graph", move |ctx| {
    ctx.contribute("graph", Layers(vec![Layer::new("graph", "График")]))?;
    let reset = Binding::new("graph.reset-zoom", "graph", "Mod+0", "Сбросить масштаб")
        .on_run(move || { view.set(1.0); true });
    ctx.contribute("graph", Bindings(vec![reset]))
}).contributes::<Layers>().contributes::<Bindings>();

let app = Runtime::launch(vec![graph, arx_hotkeys::plugin()], &[arx_hotkeys::ID])?;
let keys = app.services().get::<Registry>()?;
let focus = keys.activate("graph")?;
zoom.set(2.0);
let layers = keys.active_layers();
let stack: Vec<_> = layers.iter().map(String::as_str).chain(["app"]).collect();
let command = keys.resolve(&stack, "Ctrl+0").unwrap();
assert_eq!(command.run(), Some(true));
assert_eq!(zoom.get(), 1.0);
drop(focus);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Композиция включает `hotkeys` в список обязательных плагинов. Оконный адаптер передаёт в `resolve` области в порядке приоритета. Когда открыт диалог или меню, стек ограничен его командами. Команда `Binding::native` передаёт действие сфокусированному текстовому контролу. Условие `.when(...)` проверяется при нажатии.

В настройках `rebind(id, Some("Mod+Shift+K"))` изменяет сочетание, `rebind(id, None)` отключает и `reset(id)` возвращает значение по умолчанию. При конфликте в одной области `rebind` возвращает ошибку, а подтверждённое пользователем `replace` атомарно снимает прежнее назначение. `load_overrides` проверяет весь JSON до применения. Выключенные плагины сохраняют свои настройки. Для подсказки используйте `chord(id)` и `format_chord`.

После динамического отключения вызовите `unregister(owner)` с идентификатором вклада, чтобы снять команды и активные области. При запуске дублирующее назначение видно в `conflicts()`. Плагины с разными областями могут использовать одинаковое сочетание.
