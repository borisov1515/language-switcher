//! Платформенный слой Windows: перехват клавиатуры, контроллер и исполнитель ввода (веха M3),
//! плашка раскладки, каталог клавиатур, автозапуск и глобальные горячие клавиши.
//!
//! Модули без вызовов ОС (`gate`, `engine`, `diaglog`, `crash` без перехвата исключений, `klid`, `raster`, `nearby`) собираются и
//! проверяются на любой системе; остальное — только в Windows.
#![cfg_attr(not(windows), allow(unused))]
pub use ls_core;
pub use ls_settings;

pub mod crash;
pub mod diaglog;
pub mod engine;
pub mod gate;
pub mod klid;
pub mod nearby;
pub mod raster;

#[cfg(windows)]
pub mod apps;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod badge;
#[cfg(windows)]
pub mod context;
#[cfg(windows)]
pub mod dpi;
#[cfg(windows)]
pub mod hook;
#[cfg(windows)]
pub mod hotkeys;
#[cfg(windows)]
pub mod inspect;
#[cfg(windows)]
pub mod keyboards;
#[cfg(windows)]
pub mod ocr;
#[cfg(windows)]
pub mod os;
#[cfg(windows)]
pub mod reg;
#[cfg(windows)]
pub mod service;
#[cfg(windows)]
pub mod tables;
#[cfg(windows)]
pub mod watch;
#[cfg(windows)]
pub mod wide;
