//! Встроенные таблицы EN (US), RU и UA — для тестов, симулятора и запасного режима.
//! В программе настоящие таблицы приходят из системы (ADR-006) через `LayoutCatalog`.

use crate::ports::LayoutCatalog;
use crate::types::{KeyPos, LayoutId, Modifiers};

/// Скан-коды клавиш (набор 1), которые ядро знает.
pub mod scan {
    pub const ESC: u16 = 0x01;
    pub const BACKSPACE: u16 = 0x0E;
    pub const TAB: u16 = 0x0F;
    pub const ENTER: u16 = 0x1C;
    pub const CTRL: u16 = 0x1D;
    pub const LSHIFT: u16 = 0x2A;
    pub const RSHIFT: u16 = 0x36;
    pub const ALT: u16 = 0x38;
    pub const SPACE: u16 = 0x39;
    pub const CAPS: u16 = 0x3A;
    /// Delete (расширенная клавиша).
    pub const DELETE: u16 = 0x53;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
}

/// (скан-код, [en, EN, ru, RU, uk, UK]) — строчная и shift-раскладки.
const KEYS: &[(u16, [char; 6])] = &[
    (0x29, ['`', '~', 'ё', 'Ё', '\'', '₴']),
    (0x02, ['1', '!', '1', '!', '1', '!']),
    (0x03, ['2', '@', '2', '"', '2', '"']),
    (0x04, ['3', '#', '3', '№', '3', '№']),
    (0x05, ['4', '$', '4', ';', '4', ';']),
    (0x06, ['5', '%', '5', '%', '5', '%']),
    (0x07, ['6', '^', '6', ':', '6', ':']),
    (0x08, ['7', '&', '7', '?', '7', '?']),
    (0x09, ['8', '*', '8', '*', '8', '*']),
    (0x0A, ['9', '(', '9', '(', '9', '(']),
    (0x0B, ['0', ')', '0', ')', '0', ')']),
    (0x0C, ['-', '_', '-', '_', '-', '_']),
    (0x0D, ['=', '+', '=', '+', '=', '+']),
    (0x10, ['q', 'Q', 'й', 'Й', 'й', 'Й']),
    (0x11, ['w', 'W', 'ц', 'Ц', 'ц', 'Ц']),
    (0x12, ['e', 'E', 'у', 'У', 'у', 'У']),
    (0x13, ['r', 'R', 'к', 'К', 'к', 'К']),
    (0x14, ['t', 'T', 'е', 'Е', 'е', 'Е']),
    (0x15, ['y', 'Y', 'н', 'Н', 'н', 'Н']),
    (0x16, ['u', 'U', 'г', 'Г', 'г', 'Г']),
    (0x17, ['i', 'I', 'ш', 'Ш', 'ш', 'Ш']),
    (0x18, ['o', 'O', 'щ', 'Щ', 'щ', 'Щ']),
    (0x19, ['p', 'P', 'з', 'З', 'з', 'З']),
    (0x1A, ['[', '{', 'х', 'Х', 'х', 'Х']),
    (0x1B, [']', '}', 'ъ', 'Ъ', 'ї', 'Ї']),
    (0x1E, ['a', 'A', 'ф', 'Ф', 'ф', 'Ф']),
    (0x1F, ['s', 'S', 'ы', 'Ы', 'і', 'І']),
    (0x20, ['d', 'D', 'в', 'В', 'в', 'В']),
    (0x21, ['f', 'F', 'а', 'А', 'а', 'А']),
    (0x22, ['g', 'G', 'п', 'П', 'п', 'П']),
    (0x23, ['h', 'H', 'р', 'Р', 'р', 'Р']),
    (0x24, ['j', 'J', 'о', 'О', 'о', 'О']),
    (0x25, ['k', 'K', 'л', 'Л', 'л', 'Л']),
    (0x26, ['l', 'L', 'д', 'Д', 'д', 'Д']),
    (0x27, [';', ':', 'ж', 'Ж', 'ж', 'Ж']),
    (0x28, ['\'', '"', 'э', 'Э', 'є', 'Є']),
    (0x2B, ['\\', '|', '\\', '/', 'ґ', 'Ґ']),
    (0x2C, ['z', 'Z', 'я', 'Я', 'я', 'Я']),
    (0x2D, ['x', 'X', 'ч', 'Ч', 'ч', 'Ч']),
    (0x2E, ['c', 'C', 'с', 'С', 'с', 'С']),
    (0x2F, ['v', 'V', 'м', 'М', 'м', 'М']),
    (0x30, ['b', 'B', 'и', 'И', 'и', 'И']),
    (0x31, ['n', 'N', 'т', 'Т', 'т', 'Т']),
    (0x32, ['m', 'M', 'ь', 'Ь', 'ь', 'Ь']),
    (0x33, [',', '<', 'б', 'Б', 'б', 'Б']),
    (0x34, ['.', '>', 'ю', 'Ю', 'ю', 'Ю']),
    (0x35, ['/', '?', '.', ',', '.', ',']),
];

/// Клавиши основного блока, которые могут быть частью слова.
pub fn is_printable_scan(scan: u16) -> bool {
    KEYS.iter().any(|(s, _)| *s == scan)
}

/// Все скан-коды печатных клавиш (для генераторов и тестов).
pub fn printable_scans() -> impl Iterator<Item = u16> {
    KEYS.iter().map(|(s, _)| *s)
}

pub fn is_modifier_scan(scan: u16) -> bool {
    use scan::*;
    matches!(scan, CTRL | LSHIFT | RSHIFT | ALT | CAPS | LWIN | RWIN)
}

/// Встроенный каталог: раскладки `en`, `ru`, `uk`.
#[derive(Debug, Clone, Default)]
pub struct BuiltinLayouts;

impl BuiltinLayouts {
    pub fn en() -> LayoutId {
        LayoutId("en".into())
    }
    pub fn ru() -> LayoutId {
        LayoutId("ru".into())
    }
    pub fn uk() -> LayoutId {
        LayoutId("uk".into())
    }

    fn column(layout: &LayoutId) -> Option<usize> {
        match layout.0.as_str() {
            "en" => Some(0),
            "ru" => Some(2),
            "uk" => Some(4),
            _ => None,
        }
    }

    /// Обратный поиск: какой клавишей (и с каким Shift) в раскладке получается символ.
    pub fn reverse(layout: &LayoutId, ch: char) -> Option<(KeyPos, Modifiers)> {
        let col = Self::column(layout)?;
        for (scan, row) in KEYS {
            for (i, shift) in [(col, false), (col + 1, true)] {
                if row[i] == ch {
                    let mods = Modifiers {
                        shift,
                        ..Modifiers::default()
                    };
                    return Some((
                        KeyPos {
                            scan: *scan,
                            extended: false,
                        },
                        mods,
                    ));
                }
            }
        }
        None
    }
}

impl LayoutCatalog for BuiltinLayouts {
    fn installed(&self) -> Vec<LayoutId> {
        vec![Self::en(), Self::ru(), Self::uk()]
    }

    fn translate(&self, layout: &LayoutId, pos: KeyPos, mods: Modifiers) -> Option<String> {
        if pos.extended || mods.altgr || mods.ctrl || mods.alt || mods.win {
            return None;
        }
        let col = Self::column(layout)?;
        let (_, row) = KEYS.iter().find(|(s, _)| *s == pos.scan)?;
        let base = row[col];
        // Caps Lock действует только на буквы и меняет регистр относительно Shift.
        let shifted = if base.is_alphabetic() {
            mods.shift != mods.caps
        } else {
            mods.shift
        };
        Some(row[col + usize::from(shifted)].to_string())
    }

    fn language(&self, layout: &LayoutId) -> Option<String> {
        Self::column(layout).map(|_| layout.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(scan: u16) -> KeyPos {
        KeyPos {
            scan,
            extended: false,
        }
    }

    #[test]
    fn letters_and_signs() {
        let c = BuiltinLayouts;
        let m = Modifiers::default();
        assert_eq!(
            c.translate(&BuiltinLayouts::ru(), key(0x33), m).unwrap(),
            "б"
        );
        assert_eq!(
            c.translate(&BuiltinLayouts::uk(), key(0x1B), m).unwrap(),
            "ї"
        );
        assert_eq!(
            c.translate(&BuiltinLayouts::en(), key(0x35), m).unwrap(),
            "/"
        );
    }

    #[test]
    fn caps_inverts_shift_for_letters_only() {
        let c = BuiltinLayouts;
        let caps = Modifiers {
            caps: true,
            ..Modifiers::default()
        };
        let both = Modifiers {
            caps: true,
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(
            c.translate(&BuiltinLayouts::ru(), key(0x14), caps).unwrap(),
            "Е"
        );
        assert_eq!(
            c.translate(&BuiltinLayouts::ru(), key(0x14), both).unwrap(),
            "е"
        );
        assert_eq!(
            c.translate(&BuiltinLayouts::en(), key(0x02), caps).unwrap(),
            "1"
        );
    }

    #[test]
    fn reverse_roundtrip() {
        let c = BuiltinLayouts;
        for l in c.installed() {
            for (scan, _) in KEYS {
                for shift in [false, true] {
                    let m = Modifiers {
                        shift,
                        ..Modifiers::default()
                    };
                    let ch = c.translate(&l, key(*scan), m).unwrap();
                    let (p, m2) = BuiltinLayouts::reverse(&l, ch.chars().next().unwrap()).unwrap();
                    assert_eq!(c.translate(&l, p, m2).unwrap(), ch);
                }
            }
        }
    }
}
