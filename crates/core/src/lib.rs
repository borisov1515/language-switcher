//! Общее ядро Language Switcher.
//!
//! Правило: здесь нет вызовов ОС. Всё платформенное приходит через порты (`ports`).
//! См. portal/architecture.html и ADR-021.

pub mod ports;
pub mod types;

pub use types::*;
