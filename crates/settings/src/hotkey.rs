//! Горячие клавиши: разбор, запись, проверка (FR-21).
//!
//! Глобальная горячая клавиша не должна ломать набор текста: одиночная буква или цифра, а также
//! Shift+буква не допускаются, нужен хотя бы один из Ctrl, Alt, Win. Клавиши Pause, Scroll Lock,
//! Print Screen и F1…F24 допустимы и сами по себе.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Letter(char),
    Digit(char),
    Function(u8),
    Pause,
    ScrollLock,
    PrintScreen,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Space,
}

impl Key {
    /// Разрешена ли клавиша без Ctrl, Alt и Win.
    fn standalone_ok(self) -> bool {
        matches!(
            self,
            Key::Function(_) | Key::Pause | Key::ScrollLock | Key::PrintScreen
        )
    }

    /// Код виртуальной клавиши Windows.
    pub fn windows_vk(self) -> u16 {
        match self {
            Key::Letter(c) => c as u16,
            Key::Digit(c) => c as u16,
            Key::Function(n) => 0x6F + n as u16,
            Key::Pause => 0x13,
            Key::ScrollLock => 0x91,
            Key::PrintScreen => 0x2C,
            Key::Insert => 0x2D,
            Key::Delete => 0x2E,
            Key::Home => 0x24,
            Key::End => 0x23,
            Key::PageUp => 0x21,
            Key::PageDown => 0x22,
            Key::Up => 0x26,
            Key::Down => 0x28,
            Key::Left => 0x25,
            Key::Right => 0x27,
            Key::Space => 0x20,
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Letter(c) | Key::Digit(c) => write!(f, "{c}"),
            Key::Function(n) => write!(f, "F{n}"),
            Key::Pause => f.write_str("Pause"),
            Key::ScrollLock => f.write_str("ScrollLock"),
            Key::PrintScreen => f.write_str("PrintScreen"),
            Key::Insert => f.write_str("Insert"),
            Key::Delete => f.write_str("Delete"),
            Key::Home => f.write_str("Home"),
            Key::End => f.write_str("End"),
            Key::PageUp => f.write_str("PageUp"),
            Key::PageDown => f.write_str("PageDown"),
            Key::Up => f.write_str("Up"),
            Key::Down => f.write_str("Down"),
            Key::Left => f.write_str("Left"),
            Key::Right => f.write_str("Right"),
            Key::Space => f.write_str("Space"),
        }
    }
}

fn parse_key(s: &str) -> Option<Key> {
    let lower = s.to_ascii_lowercase();
    let named = match lower.as_str() {
        "pause" | "break" => Some(Key::Pause),
        "scrolllock" | "scroll" => Some(Key::ScrollLock),
        "printscreen" | "prtsc" | "print" => Some(Key::PrintScreen),
        "insert" | "ins" => Some(Key::Insert),
        "delete" | "del" => Some(Key::Delete),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" | "pgup" => Some(Key::PageUp),
        "pagedown" | "pgdn" => Some(Key::PageDown),
        "up" => Some(Key::Up),
        "down" => Some(Key::Down),
        "left" => Some(Key::Left),
        "right" => Some(Key::Right),
        "space" => Some(Key::Space),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then_some(Key::Function(n));
    }
    let mut chars = s.chars();
    let (c, rest) = (chars.next()?, chars.next());
    if rest.is_some() {
        return None;
    }
    if c.is_ascii_alphabetic() {
        Some(Key::Letter(c.to_ascii_uppercase()))
    } else if c.is_ascii_digit() {
        Some(Key::Digit(c))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: Key,
}

impl Hotkey {
    pub const fn new(key: Key) -> Self {
        Hotkey {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key,
        }
    }

    pub fn parse(text: &str) -> Result<Hotkey, String> {
        let mut hk = Hotkey::new(Key::Space);
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            if part.is_empty() {
                return Err(format!("пустая часть в «{text}»"));
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hk.ctrl = true,
                "alt" => hk.alt = true,
                "shift" => hk.shift = true,
                "win" | "super" | "meta" => hk.win = true,
                _ => {
                    if key.is_some() {
                        return Err(format!("в «{text}» больше одной основной клавиши"));
                    }
                    key = Some(
                        parse_key(part).ok_or_else(|| format!("неизвестная клавиша «{part}»"))?,
                    );
                }
            }
        }
        hk.key = key.ok_or_else(|| format!("в «{text}» нет основной клавиши"))?;
        hk.validate()?;
        Ok(hk)
    }

    /// Не ломает ли сочетание обычный набор.
    pub fn validate(&self) -> Result<(), String> {
        if self.key.standalone_ok() || self.ctrl || self.alt || self.win {
            Ok(())
        } else {
            Err(format!(
                "«{self}» мешало бы обычному набору: добавьте Ctrl, Alt или Win"
            ))
        }
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.ctrl {
            f.write_str("Ctrl+")?;
        }
        if self.alt {
            f.write_str("Alt+")?;
        }
        if self.shift {
            f.write_str("Shift+")?;
        }
        if self.win {
            f.write_str("Win+")?;
        }
        write!(f, "{}", self.key)
    }
}

impl Serialize for Hotkey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Hotkey::parse(&text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_canonically() {
        let hk = Hotkey::parse("shift + ctrl+alt+p").unwrap();
        assert_eq!(hk.to_string(), "Ctrl+Alt+Shift+P");
        assert_eq!(hk.key.windows_vk(), 0x50);
        assert_eq!(Hotkey::parse(&hk.to_string()).unwrap(), hk);
    }

    #[test]
    fn standalone_keys() {
        for ok in ["Pause", "F9", "ScrollLock", "Shift+F12", "PrintScreen"] {
            assert!(Hotkey::parse(ok).is_ok(), "{ok}");
        }
        assert_eq!(Hotkey::parse("F13").unwrap().key.windows_vk(), 0x7C);
    }

    #[test]
    fn rejects_combos_that_break_typing() {
        for bad in ["A", "Shift+A", "5", "Space", "Delete", "Shift+Left"] {
            assert!(Hotkey::parse(bad).is_err(), "{bad}");
        }
        assert!(Hotkey::parse("Ctrl+Space").is_ok());
        assert!(Hotkey::parse("Win+Left").is_ok());
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "",
            "Ctrl+",
            "Ctrl+A+B",
            "Ctrl+Фф",
            "Ctrl+F25",
            "Ctrl+Unknown",
            "+",
        ] {
            assert!(Hotkey::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn json_roundtrip() {
        let hk = Hotkey::parse("Ctrl+Alt+Pause").unwrap();
        let json = serde_json::to_string(&hk).unwrap();
        assert_eq!(json, "\"Ctrl+Alt+Pause\"");
        assert_eq!(serde_json::from_str::<Hotkey>(&json).unwrap(), hk);
    }
}
