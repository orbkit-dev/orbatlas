//! The key map: which key reaches which command. It is data, read from a file (assets/keys.ron
//! by default), and every command is reachable without it, by the palette (ATL-55.11: no menu bar).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::shell::COMMANDS;

/// The key map orbatlas ships.
pub const DEFAULT: &str = include_str!("../assets/keys.ron");

/// The keys the default map may use: the platform's standard ones.
pub const STANDARD: &[&str] = &[
    "Cmd+S",
    "Cmd+Q",
    "Cmd+Z",
    "Shift+Cmd+Z",
    "Cmd+F",
    "Cmd+K",
    // ATL-55.5: the queue, as the board names it (Ctrl+L, the platform's Cmd).
    "Cmd+L",
    "Cmd+C",
    "Cmd+A",
    "Cmd+OpenBracket",
    "Alt+ArrowLeft",
    "Escape",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "Enter",
    // ATL-39: Rename, as the platforms' file browsers and editors bind it.
    "F2",
];

/// A command's keys in the map's text: one, or a list.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Keys {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyMap {
    binds: Vec<(String, KeyboardShortcut)>,
}

/// `Cmd+S`, `Shift+Cmd+P`, `Enter`: a shortcut, or why it is none. A bare letter or digit is
/// refused.
pub fn chord(text: &str) -> Result<KeyboardShortcut, String> {
    let mut modifiers = Modifiers::NONE;
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = parts.pop().filter(|k| !k.is_empty()).ok_or("no key")?;
    for m in parts {
        modifiers |= match m {
            "Cmd" | "Command" => Modifiers::COMMAND,
            "Ctrl" => Modifiers::CTRL,
            "Shift" => Modifiers::SHIFT,
            "Alt" | "Option" => Modifiers::ALT,
            other => return Err(format!("{other:?} is no modifier")),
        };
    }
    let key = Key::from_name(key).ok_or_else(|| format!("{key:?} is no key"))?;
    let bare = modifiers.is_none() || modifiers == Modifiers::SHIFT;
    let typed = key.name().chars().count() == 1
        || matches!(key, Key::Space | Key::Tab | Key::Backspace | Key::Delete);
    if bare && typed {
        return Err(format!(
            "{text:?} is a key typed as text: a shortcut needs Cmd, Ctrl or Alt"
        ));
    }
    Ok(KeyboardShortcut::new(modifiers, key))
}

impl KeyMap {
    /// A key map's text: a RON map of a command's id to its key, or to a list of its keys
    /// (ATL-55.13, docs/ui/redesign.md 12.8: Back is both `Cmd+OpenBracket` and `Alt+ArrowLeft`).
    /// An id no command has, a key that is none, an empty list and one key for two commands are
    /// refused.
    pub fn parse(text: &str) -> Result<KeyMap, String> {
        let raw: BTreeMap<String, Keys> =
            ron::from_str(text).map_err(|e| format!("the key map does not read: {e}"))?;
        let mut binds: Vec<(String, KeyboardShortcut)> = Vec::new();
        for (id, keys) in raw {
            if !COMMANDS.iter().any(|c| c.id == id) {
                return Err(format!("{id:?} is no command"));
            }
            let keys = match keys {
                Keys::One(k) => vec![k],
                Keys::Many(k) if k.is_empty() => return Err(format!("{id}: no key")),
                Keys::Many(k) => k,
            };
            for key in keys {
                let shortcut = chord(&key).map_err(|e| format!("{id}: {e}"))?;
                if let Some((other, _)) = binds.iter().find(|(_, s)| *s == shortcut) {
                    return Err(format!("{key:?} is the key of {other} and of {id}"));
                }
                binds.push((id.clone(), shortcut));
            }
        }
        Ok(KeyMap { binds })
    }

    pub fn load(path: &Path) -> Result<KeyMap, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        KeyMap::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The viewer's key map: `$ORBATLAS_KEYS`, else ~/.config/orbatlas/keys.ron, where one is;
    /// else the default.
    pub fn of_viewer() -> Result<KeyMap, String> {
        match viewer_path() {
            Some(path) if path.is_file() => KeyMap::load(&path),
            _ => Ok(KeyMap::default()),
        }
    }

    /// The key of the command `id`, where it has one: its first, where it has several.
    pub fn shortcut(&self, id: &str) -> Option<KeyboardShortcut> {
        self.binds.iter().find(|(c, _)| c == id).map(|(_, s)| *s)
    }

    /// The key of `id` as the platform writes it (⌘S on a Mac); its keys joined by "or" where it
    /// has several.
    pub fn words(&self, ctx: &egui::Context, id: &str) -> Option<String> {
        let keys: Vec<String> = self
            .binds
            .iter()
            .filter(|(c, _)| c == id)
            .map(|(_, s)| key_words(&ctx.format_shortcut(s)))
            .collect();
        (!keys.is_empty()).then(|| keys.join(" or "))
    }

    /// The first key of `id` as the platform writes it: what a hint beside a button shows, where
    /// the shortcut sheet says every key.
    pub fn first_words(&self, ctx: &egui::Context, id: &str) -> Option<String> {
        self.shortcut(id)
            .map(|s| key_words(&ctx.format_shortcut(&s)))
    }

    /// Every command bound, with its key.
    pub fn binds(&self) -> &[(String, KeyboardShortcut)] {
        &self.binds
    }
}

impl Default for KeyMap {
    fn default() -> KeyMap {
        // The default is part of the build: a test holds it to parse and to STANDARD.
        KeyMap::parse(DEFAULT).unwrap_or(KeyMap { binds: Vec::new() })
    }
}

/// A key as the boards write it (ATL-55.11, board `Palette`): `Ctrl+[`, not egui's
/// `Ctrl+OpenBracket`; `Esc`, not `Escape`.
pub fn key_words(formatted: &str) -> String {
    let words = [
        ("OpenBracket", "["),
        ("CloseBracket", "]"),
        ("Escape", "Esc"),
        // egui's arrows on a Mac, which the face lacks: the arrows of the boards (12.8: Alt+←).
        ("⏴", "←"),
        ("⏵", "→"),
        ("⏶", "↑"),
        ("⏷", "↓"),
    ]
    .iter()
    .fold(formatted.to_string(), |w, (name, word)| {
        w.replace(name, word)
    });
    // An arrow with a modifier as the boards write it (Alt+←); a bare arrow keeps its name.
    if !formatted.contains('+') {
        return words;
    }
    words
        .split('+')
        .map(|part| match part {
            "Left" => "←",
            "Right" => "→",
            "Up" => "↑",
            "Down" => "↓",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn viewer_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ORBATLAS_KEYS") {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var_os("HOME")?;
    Some(Path::new(&home).join(".config/orbatlas/keys.ron"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of a map's text that are not standard.
    fn not_standard(text: &str) -> Vec<String> {
        let map = KeyMap::parse(text).expect("the map reads");
        let standard: Vec<KeyboardShortcut> = STANDARD
            .iter()
            .map(|s| chord(s).expect("standard"))
            .collect();
        map.binds()
            .iter()
            .filter(|(_, s)| !standard.contains(s))
            .map(|(id, _)| id.clone())
            .collect()
    }

    #[test]
    fn the_default_map_reads_and_uses_standard_keys_only() {
        assert!(KeyMap::parse(DEFAULT).is_ok());
        assert_eq!(not_standard(DEFAULT), Vec::<String>::new());
        // Control: a default with a key of its own is found.
        let planted = DEFAULT.replace("\"Cmd+K\"", "\"Cmd+P\"");
        assert_eq!(not_standard(&planted), vec!["view.palette".to_string()]);
    }

    #[test]
    fn a_bare_letter_is_refused_and_one_with_cmd_is_not() {
        assert!(chord("y").is_err());
        assert!(chord("Shift+U").is_err());
        assert!(KeyMap::parse(r#"{"file.save": "y"}"#).is_err());
        // Control: the same letter with Cmd is a shortcut.
        assert_eq!(
            chord("Cmd+Y"),
            Ok(KeyboardShortcut::new(Modifiers::COMMAND, Key::Y))
        );
        assert_eq!(
            chord("Enter"),
            Ok(KeyboardShortcut::new(Modifiers::NONE, Key::Enter))
        );
    }

    /// ATL-55.13 (12.8): a command takes a list of keys; Back has two by default. The controls: an
    /// empty list, and a key of the list another command has, are refused.
    #[test]
    fn a_command_takes_a_list_of_keys() {
        let back = |m: &KeyMap| m.binds().iter().filter(|(c, _)| c == "go.back").count();
        assert_eq!(back(&KeyMap::default()), 2);
        let two = KeyMap::parse(r#"{"go.back": ["Cmd+OpenBracket", "Alt+ArrowLeft"]}"#);
        assert_eq!(two.as_ref().map(back), Ok(2));
        assert!(KeyMap::parse(r#"{"go.back": []}"#).is_err());
        assert!(
            KeyMap::parse(r#"{"go.back": ["Alt+ArrowLeft", "Cmd+S"], "file.save": "Cmd+S"}"#)
                .is_err()
        );
    }

    #[test]
    fn a_map_of_no_command_or_one_key_twice_is_refused() {
        assert!(KeyMap::parse(r#"{"file.nothing": "Cmd+S"}"#).is_err());
        assert!(KeyMap::parse(r#"{"file.save": "Cmd+S", "edit.find": "Cmd+S"}"#).is_err());
        // Control: two keys for two commands read.
        assert!(KeyMap::parse(r#"{"file.save": "Cmd+S", "edit.find": "Cmd+F"}"#).is_ok());
    }
}
