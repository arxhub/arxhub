use arx_core::runtime::{Runtime, ServicePlugin};
use arx_hotkeys::{Binding, Bindings, Layer, Layers, Registry, format_chord, normalize_chord};
use std::cell::Cell;
use std::rc::Rc;

fn command(id: &str, layer: &str, chord: &str) -> Binding {
    Binding::new(id, layer, chord, id)
}

#[test]
fn normalization_and_labels_support_standalone_keys_and_punctuation() {
    assert_eq!(normalize_chord("shift-cmd-k").unwrap(), "Mod+Shift+K");
    assert_eq!(normalize_chord("Mod--").unwrap(), "Mod+-");
    assert_eq!(format_chord("Control+Alt+Shift+K", true), "⌘⌥⇧K");
    assert_eq!(format_chord("Mod+Shift+Return", false), "Ctrl+Shift+Enter");
    assert_eq!(format_chord("Shift+ArrowUp", true), "⇧↑");
    assert_eq!(format_chord("Control+LeftArrow", false), "Ctrl+←");
    let r = Registry::default();
    for invalid in ["Ctrl", "Super+D", "abc", "Mod+Ctrl+a"] {
        assert!(
            r.register("bad", Bindings(vec![command("x", "shell", invalid)]))
                .is_err(),
            "{invalid}"
        );
    }
    assert!(r.list().is_empty());
    for (spec, key) in [
        ("Shift-A", "Shift+A"),
        ("Mod+Shift+C", "Mod+Shift+C"),
        ("b", "B"),
        ("Mod+Equal", "Mod+="),
        ("Mod++", "Mod++"),
        ("Cmd+W", "Mod+W"),
    ] {
        assert_eq!(arx_hotkeys::validate_assignment(spec).unwrap(), key);
    }
}

#[test]
fn overrides_are_atomic_portable_and_keep_preferences_of_absent_plugins() {
    let r = Registry::default();
    r.register(
        "one",
        Bindings(vec![
            command("a", "cells", "Mod+K"),
            command("b", "cells", "Mod+B"),
            command("text.k", "text", "Mod+K"),
        ]),
    )
    .unwrap();
    let snapshot = r.overrides_json();
    assert!(r.rebind("b", Some("Ctrl+k")).is_err());
    assert_eq!(r.overrides_json(), snapshot);
    r.replace("b", Some("Cmd+k")).unwrap();
    assert_eq!(r.resolve(&["cells"], "Mod+k").unwrap().id, "b");
    assert_eq!(r.default_binding(&["cells"], "Mod+K").unwrap().id, "a");
    assert!(r.resolve(&["cells"], "Mod+B").is_none());
    assert_eq!(r.resolve(&["text", "cells"], "Mod+K").unwrap().id, "text.k");
    assert_eq!(
        r.list().into_iter().find(|b| b.id == "a").unwrap().chord,
        ""
    );
    let snapshot = r.overrides_json();
    assert!(r.reset("a").is_err());
    assert!(r.load_overrides(r#"{"b":"Mod+K"}"#).is_err());
    assert!(
        r.load_overrides(r#"{"a":"Mod+J","x":"AltGraph+A"}"#)
            .is_err()
    );
    assert_eq!(snapshot, r.overrides_json());
    r.unregister("one");
    r.load_overrides(&snapshot).unwrap();
    r.register(
        "one",
        Bindings(vec![
            command("b", "cells", "Mod+B"),
            command("a", "cells", "Mod+K"),
        ]),
    )
    .unwrap();
    assert_eq!(r.resolve(&["cells"], "Mod+K").unwrap().id, "b");
    r.reset("b").unwrap();
    r.reset("a").unwrap();
    assert_eq!(r.overrides_json(), "{}");
}

#[test]
fn external_runtime_contribution_has_a_focus_lifetime_and_disposes_cleanly() {
    let count = Rc::new(Cell::new(0));
    let calls = count.clone();
    let external = ServicePlugin::new("third-party", move |ctx| {
        ctx.contribute("third-party", Layers(vec![Layer::new("plot", "График")]))?;
        ctx.contribute(
            "third-party",
            Bindings(vec![command("plot.mark", "plot", "Mod+K").on_run(
                move || {
                    calls.set(calls.get() + 1);
                    true
                },
            )]),
        )
    })
    .contributes::<Layers>()
    .contributes::<Bindings>();
    let rt = Runtime::launch(vec![arx_hotkeys::plugin(), external], &[arx_hotkeys::ID]).unwrap();
    let r = rt.services().get::<Registry>().unwrap().clone();
    assert_eq!(r.layer_title("plot"), "График");
    let first = r.activate("plot").unwrap();
    let second = r.activate("plot").unwrap();
    drop(first);
    assert_eq!(r.active_layers(), ["plot"]);
    assert_eq!(r.resolve(&["plot"], "Mod+K").unwrap().run(), Some(true));
    assert_eq!(count.get(), 1);
    assert!(r.resolve(&["modal"], "Mod+K").is_none());
    r.unregister("third-party");
    drop(second);
    assert!(r.active_layers().is_empty());
    assert!(r.resolve(&["plot"], "Mod+K").is_none());
    assert!(r.activate("plot").is_err());
    assert!(rt.stop().is_empty());
}

#[test]
fn foreign_binding_stops_resolution_and_a_disabled_predicate_yields_to_the_next_layer() {
    let r = Registry::default();
    let focus = r.clone();
    r.register(
        "two",
        Bindings(vec![
            command("app.copy", "app", "Mod+C"),
            Binding::native("text.copy", "text", "Mod+C", "Копировать")
                .when(move || !focus.overridden("app.copy")),
        ]),
    )
    .unwrap();
    let winner = r.resolve(&["text", "app"], "Mod+C").unwrap();
    assert!(winner.native && winner.run().is_none());
    r.rebind("app.copy", Some("Mod+X")).unwrap();
    assert!(r.resolve(&["text", "app"], "Mod+C").is_none());
    assert_eq!(r.resolve(&["text", "app"], "Mod+X").unwrap().id, "app.copy");
    assert!(
        r.register(
            "bad",
            Bindings(vec![
                command("fresh", "text", "Mod+A"),
                command("collision", "app", "Mod+C")
            ])
        )
        .is_err()
    );
    assert!(r.default_chord("fresh").is_none());
    assert!(r.conflicts()[0].contains("app.copy"));
}

#[test]
fn runtime_rejects_one_colliding_declaration_and_keeps_other_commands_in_the_batch() {
    fn provider(id: &'static str, bindings: Vec<Binding>) -> ServicePlugin {
        ServicePlugin::new(id, move |ctx| ctx.contribute(id, Bindings(bindings)))
            .contributes::<Bindings>()
    }
    let rt = Runtime::launch(
        vec![
            provider(
                "z",
                vec![
                    command("collision", "app", "Ctrl+K"),
                    command("valid", "app", "F7"),
                ],
            ),
            arx_hotkeys::plugin(),
            provider("a", vec![command("first", "app", "Mod+k")]),
        ],
        &[arx_hotkeys::ID],
    )
    .unwrap();
    let r = rt.services().get::<Registry>().unwrap();
    assert_eq!(r.resolve(&["app"], "Mod+K").unwrap().id, "first");
    assert_eq!(r.resolve(&["app"], "F7").unwrap().id, "valid");
    assert!(r.conflicts()[0].contains("collision") && r.conflicts()[0].contains("first"));
}
