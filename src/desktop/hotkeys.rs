use std::collections::{BTreeMap, BTreeSet};
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

use super::{Config, Event};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Chord {
    mods: u32,
    key: u16,
}

fn key_code(key: &str) -> Option<u16> {
    Some(match key {
        "SPACE" => VK_SPACE,
        "TAB" => VK_TAB,
        "ENTER" | "RETURN" => VK_RETURN,
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "BACKSPACE" => VK_BACK,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PGUP" | "PAGEUP" => VK_PRIOR,
        "PGDN" | "PAGEDOWN" => VK_NEXT,
        "INS" | "INSERT" => VK_INSERT,
        "DEL" | "DELETE" => VK_DELETE,
        "," | "COMMA" => VK_OEM_COMMA,
        "." | "PERIOD" => VK_OEM_PERIOD,
        "-" | "MINUS" => VK_OEM_MINUS,
        "=" | "PLUS" => VK_OEM_PLUS,
        ";" => VK_OEM_1,
        "/" => VK_OEM_2,
        "`" => VK_OEM_3,
        "[" => VK_OEM_4,
        "\\" => VK_OEM_5,
        "]" => VK_OEM_6,
        "'" => VK_OEM_7,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0] as u16,
        s if s.starts_with('F') => {
            let n = s[1..].parse::<u16>().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            VK_F1 + n - 1
        }
        _ => return None,
    })
}

fn parse(text: &str) -> Result<Chord, &'static str> {
    let mut mods = 0;
    let mut key = None;
    for part in text.to_ascii_uppercase().split('+').map(str::trim) {
        let bit = match part {
            "CTRL" | "CONTROL" => MOD_CONTROL,
            "ALT" => MOD_ALT,
            "SHIFT" => MOD_SHIFT,
            "WIN" | "WINDOWS" => MOD_WIN,
            s => {
                if key.is_some() {
                    return Err("Use only one non-modifier key.");
                }
                key = Some(key_code(s).ok_or("Unknown key. Try Ctrl+Alt+Space.")?);
                continue;
            }
        };
        if mods & bit != 0 {
            return Err("A modifier appears twice.");
        }
        mods |= bit;
    }
    let key = key.ok_or("Choose a key after the modifiers.")?;
    if key == VK_F12 {
        return Err("Windows reserves F12 for debugging.");
    }
    if mods == 0 {
        return Err("Include Ctrl, Alt, Shift or Win.");
    }
    Ok(Chord { mods, key })
}

#[derive(Clone)]
struct Binding {
    chord: Chord,
    action: Option<String>,
    label: String,
}

fn bindings(cfg: &Config) -> Result<Vec<Binding>, String> {
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    let mut insert =
        |name: &str, text: &str, action: Option<String>, enabled: bool| -> Result<(), String> {
            if text.trim().is_empty() {
                return Ok(());
            }
            let chord = parse(text).map_err(|why| format!("{name} hotkey · {why}"))?;
            if enabled {
                if !seen.insert(chord) {
                    return Err(format!("{name} hotkey · {text} is already assigned."));
                }
                out.push(Binding {
                    chord,
                    action,
                    label: text.into(),
                });
            }
            Ok(())
        };
    insert("Panel", &cfg.hotkey, None, true)?;
    for action in &cfg.actions {
        insert(
            &action.name,
            &action.hotkey,
            Some(action.id.clone()),
            action.enabled,
        )?;
    }
    Ok(out)
}

pub fn validate_hotkeys(cfg: &Config) -> Result<(), String> {
    bindings(cfg).map(|_| ())
}

#[derive(Default)]
pub(super) struct Hotkeys {
    live: BTreeMap<i32, Binding>,
    pub paused: bool,
}

impl Hotkeys {
    // Reuse unchanged registrations, even when actions are reordered. While saving
    // Settings, acquire all new chords before releasing any existing registration.
    pub fn update(&mut self, hwnd: HWND, cfg: &Config, strict: bool) -> Result<(), String> {
        let desired = bindings(cfg)?;
        if self.paused {
            return Ok(());
        }
        let previous: BTreeMap<_, _> = self.live.iter().map(|(id, b)| (b.chord, *id)).collect();
        let mut next = BTreeMap::new();
        let mut new_ids = vec![];
        let mut free = (1..=0xbfff).filter(|id| !self.live.contains_key(id));
        let mut problem = None;
        for binding in desired {
            let chord = binding.chord;
            if let Some(&id) = previous.get(&chord) {
                next.insert(id, binding);
                continue;
            }
            // SAFETY: hwnd belongs to this thread and the id isn't currently used.
            let id = free.next().filter(|&id| unsafe {
                RegisterHotKey(hwnd, id, chord.mods | MOD_NOREPEAT, chord.key as u32) != 0
            });
            if let Some(id) = id {
                new_ids.push(id);
                next.insert(id, binding);
            } else {
                let error = format!(
                    "Hotkey {} is unavailable. Choose a different shortcut in Settings.",
                    binding.label
                );
                if strict {
                    for id in new_ids {
                        unsafe {
                            UnregisterHotKey(hwnd, id);
                        }
                    }
                    return Err(error);
                }
                problem.get_or_insert(error);
            }
        }
        for &id in self.live.keys() {
            if !next.contains_key(&id) {
                unsafe {
                    UnregisterHotKey(hwnd, id);
                }
            }
        }
        self.live = next;
        problem.map_or(Ok(()), Err)
    }

    pub fn toggle(&mut self, hwnd: HWND, cfg: &Config) -> Result<(), String> {
        self.paused = !self.paused;
        if !self.paused {
            return self.update(hwnd, cfg, false);
        }
        for &id in self.live.keys() {
            unsafe {
                UnregisterHotKey(hwnd, id);
            }
        }
        self.live.clear();
        Ok(())
    }

    pub fn event(&self, id: usize, code: isize) -> Option<Event> {
        let binding = self.live.get(&i32::try_from(id).ok()?)?;
        let expected = ((binding.chord.key as u32) << 16) | binding.chord.mods;
        // MOD_NOREPEAT is a registration option, never a keyboard modifier.
        if expected != (code as u32 & !MOD_NOREPEAT) {
            return None;
        }
        Some(match &binding.action {
            Some(id) => Event::Action(id.clone()),
            None => Event::Show,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Action;

    #[test]
    fn normalize_chord_order_and_aliases() {
        assert_eq!(parse("WIN+control+space"), parse("Ctrl + Win + Space"));
        assert_eq!(parse("alt+f24").unwrap().key, VK_F24);
        assert_eq!(parse("ctrl+f").unwrap().key, VK_F);
        assert_eq!(parse("Ctrl+,").unwrap().key, VK_OEM_COMMA);
    }

    #[test]
    fn reject_ambiguous_or_reserved_shortcuts() {
        for s in [
            "Alt+",
            " ",
            "Ctrl",
            "a",
            "Shift+Shift+2",
            "Alt+H+J",
            "Ctrl+F12",
            "Ctrl+F25",
            "Win+???",
        ] {
            assert!(parse(s).is_err(), "{s:?}");
        }
    }

    #[test]
    fn enabled_actions_cannot_steal_panel_chord() {
        let mut cfg = Config {
            hotkey: "Ctrl+Alt+Space".into(),
            actions: vec![Action {
                hotkey: "ALT+control+space".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(validate_hotkeys(&cfg).is_err());
        cfg.actions[0].enabled = false;
        assert!(validate_hotkeys(&cfg).is_ok());
        cfg.hotkey.clear();
        assert!(bindings(&cfg).unwrap().is_empty());
    }

    #[test]
    fn stale_messages_do_not_run_new_binding() {
        let mut hotkeys = Hotkeys::default();
        let binding = Binding {
            chord: parse("Ctrl+Alt+Space").unwrap(),
            action: Some("example".into()),
            label: String::new(),
        };
        hotkeys.live.insert(7, binding);
        assert!(hotkeys.event(7, 0).is_none());
        let code = ((VK_SPACE as isize) << 16) | (MOD_CONTROL | MOD_ALT) as isize;
        assert!(matches!(hotkeys.event(7,code), Some(Event::Action(s)) if s == "example"));
        assert!(hotkeys.event(7, code | MOD_NOREPEAT as isize).is_some());
    }
}
