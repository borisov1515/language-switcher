//! Порты, которые реализует платформенный слой (ADR-021).
//! Windows: crates/platform-windows. macOS: crates/platform-macos (позже).

use crate::types::{KeyPos, LayoutId, Modifiers};

/// Таблица раскладки: какой символ даёт клавиша с модификаторами.
pub trait LayoutCatalog {
    /// Раскладки, установленные в системе.
    fn installed(&self) -> Vec<LayoutId>;
    /// Символ(ы) для позиции клавиши в раскладке; `None` — мёртвая клавиша или нет символа.
    fn translate(&self, layout: &LayoutId, pos: KeyPos, mods: Modifiers) -> Option<String>;
    /// Код языка раскладки («en», «ru», «uk»); `None` — язык неизвестен ядру, раскладка не участвует в автоматике.
    fn language(&self, layout: &LayoutId) -> Option<String> {
        let _ = layout;
        None
    }
}

/// Сведения о поле ввода в фокусе (ADR-013).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldInfo {
    pub app: String,
    /// Непрозрачный номер окна верхнего уровня (0 — неизвестно). По нему ядро помнит, на каком
    /// языке человек писал в этом окне (ADR-024).
    pub window: u64,
    pub is_password: bool,
    pub is_read_only: bool,
    pub ime_composing: bool,
    pub elevated: bool,
}

pub trait FieldInspector {
    fn focused(&self) -> Option<FieldInfo>;
}

/// Исполнитель ввода (ADR-005).
pub trait InputSink {
    /// Стереть `backspaces` символов и напечатать `text` одним пакетом.
    fn retype(&mut self, backspaces: usize, text: &str) -> Result<(), String>;
    /// Запросить смену раскладки для окна в фокусе.
    fn request_layout(&mut self, layout: &LayoutId) -> Result<(), String>;
    /// Текущая раскладка окна в фокусе.
    fn current_layout(&self) -> Option<LayoutId>;
}

/// Чтение видимого текста рядом с местом ввода (ADR-011).
pub trait ContextReader {
    fn read_near_input(&mut self, max_chars: usize) -> Option<String>;
}
