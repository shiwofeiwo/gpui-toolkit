use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyManager, HotKeyState};

/// Default summon shortcut. Works on Windows without taking Alt+Space
/// (that opens the window menu) or Win alone.
pub const DEFAULT_HOTKEY: &str = "ctrl+alt+space";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: Modifiers,
    pub code: Code,
    pub display: String,
}

pub fn parse_hotkey(spec: &str) -> Result<ParsedHotkey, String> {
    let mut modifiers = Modifiers::empty();
    let mut key: Option<String> = None;

    for part in spec.split('+') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => modifiers |= Modifiers::CONTROL,
            "alt" | "option" | "opt" => modifiers |= Modifiers::ALT,
            "shift" => modifiers |= Modifiers::SHIFT,
            "super" | "win" | "meta" | "cmd" | "command" => modifiers |= Modifiers::META,
            other => {
                if key.is_some() {
                    return Err(format!("more than one key in {spec:?}"));
                }
                key = Some(other.to_string());
            }
        }
    }

    let Some(key) = key else {
        return Err(format!("hotkey {spec:?} has no key"));
    };
    if modifiers.is_empty() {
        return Err(format!(
            "hotkey {spec:?} needs a modifier such as ctrl, alt, shift, or super"
        ));
    }
    let code = code_from_name(&key).ok_or_else(|| format!("unknown key {key:?}"))?;
    Ok(ParsedHotkey {
        modifiers,
        code,
        display: display_hotkey(modifiers, &key),
    })
}

pub fn register(hotkey: &ParsedHotkey) -> Result<GlobalHotKeyManager, String> {
    let manager = GlobalHotKeyManager::new().map_err(|err| err.to_string())?;
    let binding = HotKey::new(Some(hotkey.modifiers), hotkey.code);
    manager.register(binding).map_err(|err| err.to_string())?;
    Ok(manager)
}

/// True when the latest event on the global-hotkey channel is a key press.
pub fn take_press() -> bool {
    let mut pressed = false;
    while let Ok(event) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
        if event.state == HotKeyState::Pressed {
            pressed = true;
        }
    }
    pressed
}

/// Extra sentence for the footer on platforms where registration is limited.
pub fn platform_note() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|value| value.eq_ignore_ascii_case("wayland"))
                .unwrap_or(false);
        if wayland {
            return Some(
                "On Wayland this build cannot install a global hotkey (the registrar is X11-only). Launch the app to open the window.",
            );
        }
    }
    None
}

fn display_hotkey(modifiers: Modifiers, key: &str) -> String {
    let mut parts = Vec::new();
    if modifiers.contains(Modifiers::CONTROL) {
        parts.push("Ctrl");
    }
    if modifiers.contains(Modifiers::ALT) {
        parts.push(if cfg!(target_os = "macos") {
            "Option"
        } else {
            "Alt"
        });
    }
    if modifiers.contains(Modifiers::SHIFT) {
        parts.push("Shift");
    }
    if modifiers.contains(Modifiers::META) {
        parts.push(if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Win"
        });
    }
    parts.push(pretty_key(key));
    parts.join("+")
}

fn pretty_key(key: &str) -> &'static str {
    match key {
        "space" => "Space",
        "enter" => "Enter",
        "tab" => "Tab",
        "escape" | "esc" => "Esc",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "minus" => "-",
        "equal" => "=",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "quote" => "'",
        other if other.len() == 1 => match other {
            "a" => "A",
            "b" => "B",
            "c" => "C",
            "d" => "D",
            "e" => "E",
            "f" => "F",
            "g" => "G",
            "h" => "H",
            "i" => "I",
            "j" => "J",
            "k" => "K",
            "l" => "L",
            "m" => "M",
            "n" => "N",
            "o" => "O",
            "p" => "P",
            "q" => "Q",
            "r" => "R",
            "s" => "S",
            "t" => "T",
            "u" => "U",
            "v" => "V",
            "w" => "W",
            "x" => "X",
            "y" => "Y",
            "z" => "Z",
            "0" => "0",
            "1" => "1",
            "2" => "2",
            "3" => "3",
            "4" => "4",
            "5" => "5",
            "6" => "6",
            "7" => "7",
            "8" => "8",
            "9" => "9",
            _ => "Key",
        },
        other if other.starts_with('f') && other.len() <= 3 => match other {
            "f1" => "F1",
            "f2" => "F2",
            "f3" => "F3",
            "f4" => "F4",
            "f5" => "F5",
            "f6" => "F6",
            "f7" => "F7",
            "f8" => "F8",
            "f9" => "F9",
            "f10" => "F10",
            "f11" => "F11",
            "f12" => "F12",
            _ => "Key",
        },
        _ => "Key",
    }
}

fn code_from_name(name: &str) -> Option<Code> {
    Some(match name {
        "space" => Code::Space,
        "enter" | "return" => Code::Enter,
        "tab" => Code::Tab,
        "escape" | "esc" => Code::Escape,
        "up" => Code::ArrowUp,
        "down" => Code::ArrowDown,
        "left" => Code::ArrowLeft,
        "right" => Code::ArrowRight,
        "minus" => Code::Minus,
        "equal" => Code::Equal,
        "comma" => Code::Comma,
        "period" => Code::Period,
        "slash" => Code::Slash,
        "backslash" => Code::Backslash,
        "semicolon" => Code::Semicolon,
        "quote" => Code::Quote,
        "a" => Code::KeyA,
        "b" => Code::KeyB,
        "c" => Code::KeyC,
        "d" => Code::KeyD,
        "e" => Code::KeyE,
        "f" => Code::KeyF,
        "g" => Code::KeyG,
        "h" => Code::KeyH,
        "i" => Code::KeyI,
        "j" => Code::KeyJ,
        "k" => Code::KeyK,
        "l" => Code::KeyL,
        "m" => Code::KeyM,
        "n" => Code::KeyN,
        "o" => Code::KeyO,
        "p" => Code::KeyP,
        "q" => Code::KeyQ,
        "r" => Code::KeyR,
        "s" => Code::KeyS,
        "t" => Code::KeyT,
        "u" => Code::KeyU,
        "v" => Code::KeyV,
        "w" => Code::KeyW,
        "x" => Code::KeyX,
        "y" => Code::KeyY,
        "z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "f1" => Code::F1,
        "f2" => Code::F2,
        "f3" => Code::F3,
        "f4" => Code::F4,
        "f5" => Code::F5,
        "f6" => Code::F6,
        "f7" => Code::F7,
        "f8" => Code::F8,
        "f9" => Code::F9,
        "f10" => Code::F10,
        "f11" => Code::F11,
        "f12" => Code::F12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_default_hotkey() {
        let hotkey = parse_hotkey(DEFAULT_HOTKEY).unwrap();
        assert!(hotkey.modifiers.contains(Modifiers::CONTROL));
        assert!(hotkey.modifiers.contains(Modifiers::ALT));
        assert_eq!(hotkey.code, Code::Space);
        assert!(hotkey.display.contains("Ctrl"));
        assert!(hotkey.display.contains("Space"));
    }

    #[test]
    fn rejects_a_bare_key() {
        assert!(parse_hotkey("space").is_err());
    }

    #[test]
    fn accepts_super_and_letters() {
        let hotkey = parse_hotkey("super+shift+k").unwrap();
        assert!(hotkey.modifiers.contains(Modifiers::META));
        assert!(hotkey.modifiers.contains(Modifiers::SHIFT));
        assert_eq!(hotkey.code, Code::KeyK);
    }
}
