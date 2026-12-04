//! Платформенный слой Windows. Реализация — вехи M2–M3; здесь плашка раскладки, каталог
//! клавиатур, автозапуск и глобальные горячие клавиши для окна настроек.
#![cfg_attr(not(windows), allow(unused))]
pub use ls_core;
pub use ls_settings;

pub mod klid;
pub mod raster;

#[cfg(windows)]
pub mod apps;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod badge;
#[cfg(windows)]
pub mod dpi;
#[cfg(windows)]
pub mod hotkeys;
#[cfg(windows)]
pub mod keyboards;
#[cfg(windows)]
pub mod reg;
#[cfg(windows)]
pub mod wide;
