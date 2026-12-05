//! Таблицы раскладок из системы (ADR-006): какой символ даёт клавиша в каждой установленной
//! раскладке. Таблица строится через `ToUnicodeEx` при первом обращении к раскладке и хранится
//! до конца работы; новая клавиатура в системе получает таблицу сама, без перезапуска.

use crate::keyboards;
use crate::klid::{self, KlidSource};
use ls_core::layouts::printable_scans;
use ls_core::ports::LayoutCatalog;
use ls_core::types::{KeyPos, LayoutId, Modifiers};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyExW, ToUnicodeEx, HKL, MAPVK_VSC_TO_VK_EX, VK_CAPITAL, VK_SHIFT,
};

/// `ToUnicodeEx`: не менять состояние клавиатуры (Windows 10 1607 и новее). Без этого флага
/// перевод мёртвой клавиши портил бы следующий символ, который печатает человек.
const NO_STATE_CHANGE: u32 = 4;

struct Table {
    lang: Option<String>,
    /// (скан-код, Shift, Caps Lock) → символы.
    keys: HashMap<(u16, bool, bool), String>,
}

/// HKL из идентификатора ядра (8 шестнадцатеричных цифр).
pub fn parse_layout(id: &LayoutId) -> Option<u32> {
    (id.0.len() == 8)
        .then(|| u32::from_str_radix(&id.0, 16).ok())
        .flatten()
}

/// Дескриптор раскладки для вызовов Windows: в 64-битном процессе старший бит распространяется.
pub fn hkl_of(value: u32) -> HKL {
    HKL(value as i32 as isize as *mut core::ffi::c_void)
}

fn build(hkl: u32) -> Option<Table> {
    // IME — не клавиатурная раскладка: позиции клавиш в нём не дают букв (FR-10).
    if klid::klid_source(hkl) == KlidSource::Ime {
        return None;
    }
    let handle = hkl_of(hkl);
    let mut keys = HashMap::new();
    for scan in printable_scans() {
        let vk = unsafe { MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, Some(handle)) };
        if vk == 0 {
            continue;
        }
        for (shift, caps) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut state = [0u8; 256];
            if shift {
                state[usize::from(VK_SHIFT.0)] = 0x80;
            }
            if caps {
                state[usize::from(VK_CAPITAL.0)] = 0x01;
            }
            let mut out = [0u16; 8];
            let n = unsafe {
                ToUnicodeEx(
                    vk,
                    u32::from(scan),
                    &state,
                    &mut out,
                    NO_STATE_CHANGE,
                    Some(handle),
                )
            };
            // Отрицательное значение — мёртвая клавиша, ноль — символа нет: слово с такой
            // клавишей ядро не трогает.
            if n >= 1 {
                let text = String::from_utf16_lossy(&out[..n as usize]);
                if !text.chars().any(char::is_control) {
                    keys.insert((scan, shift, caps), text);
                }
            }
        }
    }
    let lang = keyboards::lang_of(hkl);
    Some(Table {
        lang: (!lang.is_empty()).then_some(lang),
        keys,
    })
}

#[derive(Default)]
pub struct WinCatalog {
    tables: RefCell<HashMap<String, Option<Table>>>,
}

impl WinCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn with<T>(&self, layout: &LayoutId, f: impl FnOnce(&Table) -> Option<T>) -> Option<T> {
        let mut tables = self.tables.borrow_mut();
        let table = tables
            .entry(layout.0.clone())
            .or_insert_with(|| parse_layout(layout).and_then(build));
        table.as_ref().and_then(f)
    }
}

impl LayoutCatalog for WinCatalog {
    fn installed(&self) -> Vec<LayoutId> {
        keyboards::installed().into_iter().map(|l| l.id).collect()
    }

    fn translate(&self, layout: &LayoutId, pos: KeyPos, mods: Modifiers) -> Option<String> {
        if pos.extended || mods.altgr || mods.ctrl || mods.alt || mods.win {
            return None;
        }
        self.with(layout, |t| {
            t.keys.get(&(pos.scan, mods.shift, mods.caps)).cloned()
        })
    }

    fn language(&self, layout: &LayoutId) -> Option<String> {
        self.with(layout, |t| t.lang.clone())
    }
}
