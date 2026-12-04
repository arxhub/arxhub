const NAMED: &[(&str, &str)] = &[
    ("Return", "Enter"),
    ("Comma", ","),
    ("Period", "."),
    ("Minus", "-"),
    ("Equal", "="),
    ("Slash", "/"),
    ("Backslash", "\\"),
    ("BracketLeft", "["),
    ("BracketRight", "]"),
    ("Semicolon", ";"),
    ("Quote", "'"),
    ("Backquote", "`"),
    ("Plus", "+"),
    ("Esc", "Escape"),
    ("Del", "Delete"),
    ("LeftArrow", "ArrowLeft"),
    ("RightArrow", "ArrowRight"),
    ("UpArrow", "ArrowUp"),
    ("DownArrow", "ArrowDown"),
];

const KEYS: &[&str] = &[
    "Enter",
    "Tab",
    "Escape",
    "Backspace",
    "Delete",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Insert",
    "Space",
    "Back",
    "ContextMenu",
    "PrintScreen",
    "Pause",
];

/// Chords are stored independent of platform and keyboard layout. An input adapter supplies
/// the physical Latin letter for a letter key and leaves IME/dead key events untouched.
pub fn normalize_chord(spec: &str) -> Result<String, String> {
    let mut rest = if spec == " " { "Space" } else { spec.trim() };
    let mut held = [false; 3];
    while let Some(at) = rest.find(['+', '-']).filter(|&at| at > 0) {
        let name = &rest[..at];
        let index = match name.trim().to_ascii_lowercase().as_str() {
            "mod" | "cmd" | "ctrl" | "control" | "meta" | "command" => 0,
            "alt" | "option" => 1,
            "shift" => 2,
            _ => return Err(arx_i18n::tr!("Unknown modifier “{name}”"; name)),
        };
        if held[index] {
            return Err(arx_i18n::tr!("Repeated modifier “{name}”"; name));
        }
        held[index] = true;
        rest = rest[at + 1..].trim_start();
    }
    let key = if rest.chars().count() == 1 && !rest.chars().any(char::is_control) {
        rest.to_ascii_uppercase()
    } else if let Some((_, name)) = NAMED
        .iter()
        .find(|(alias, _)| rest.eq_ignore_ascii_case(alias))
    {
        name.to_string()
    } else if let Some(name) = KEYS.iter().find(|name| rest.eq_ignore_ascii_case(name)) {
        name.to_string()
    } else if let Some(n) = rest
        .to_ascii_uppercase()
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=24).contains(n))
    {
        format!("F{n}")
    } else {
        return Err(arx_i18n::tr!("Unknown key “{rest}”"; rest));
    };
    let mut result = String::new();
    for (down, label) in held.into_iter().zip(["Mod+", "Alt+", "Shift+"]) {
        if down {
            result.push_str(label);
        }
    }
    result.push_str(&key);
    Ok(result)
}

// Printable keys are valid outside text inputs. Platform reservations and composition
// belong to the native input adapter, which knows which events actually reached it.
pub use normalize_chord as validate_assignment;

pub fn format_chord(spec: &str, mac: bool) -> String {
    let Ok(chord) = normalize_chord(spec) else {
        return String::new();
    };
    let chord = chord
        .replace("ArrowLeft", "←")
        .replace("ArrowRight", "→")
        .replace("ArrowUp", "↑")
        .replace("ArrowDown", "↓");
    if mac {
        chord
            .replace("Mod+", "⌘")
            .replace("Alt+", "⌥")
            .replace("Shift+", "⇧")
    } else {
        chord.replace("Mod+", "Ctrl+")
    }
}
