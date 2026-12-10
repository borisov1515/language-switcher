//! Общее ядро Typoglot.
//!
//! Правило: здесь нет вызовов ОС. Всё платформенное приходит через порты (`ports`).
//! См. portal/architecture.html и ADR-021.

pub mod chat;
pub mod classifier;
pub mod controller;
pub mod diag;
pub mod exceptions;
pub mod langdetect;
pub mod layouts;
pub mod ngram;
pub mod ports;
pub mod shortwords;
pub mod slang;
pub mod spelling;
pub mod types;

pub use types::*;
