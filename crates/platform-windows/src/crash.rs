//! Запись о сбое программы (ADR-016).
//!
//! Когда программа падает, рядом с журналом остаётся короткая запись: где в коде программы это
//! случилось и когда. При следующем запуске запись переносится в журнал (`diaglog`), и окно
//! настроек говорит о сбое. Сообщение об ошибке в запись не попадает никогда: в нём может
//! оказаться кусок набранного текста (например, при ошибке разбора строки). Только имя файла
//! исходного кода, номер строки, имя потока программы и код ошибки Windows.

use crate::diaglog::{safe, unix_now};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once, OnceLock};

/// Куда писать записи; `None` — не писать (журнал выключен в настройках).
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);
static VERSION: OnceLock<&'static str> = OnceLock::new();
static HOOKS: Once = Once::new();

/// Файл записей на этот момент. Сбой мог случиться в потоке, который как раз менял путь:
/// тогда записи не будет, зато обработчик сбоя не зависнет.
fn file() -> Option<PathBuf> {
    FILE.try_lock().ok().and_then(|f| f.clone())
}

/// Путь к файлу исходного кода для записи: только латиница, цифры и `._-/`, не длиннее 96
/// знаков с конца (начало пути — папка сборочной машины, оно не нужно).
fn source_path(file: &str) -> String {
    let clean: Vec<char> = file
        .chars()
        .map(|c| match c {
            '\\' => '/',
            c if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/') => c,
            _ => '_',
        })
        .collect();
    clean[clean.len().saturating_sub(96)..].iter().collect()
}

/// Запись о панике: место в коде и поток.
pub fn panic_line(at: u64, version: &str, thread: &str, file: &str, line: u32) -> String {
    format!(
        "{{\"ev\":\"crash\",\"kind\":\"panic\",\"at\":{at},\"version\":\"{}\",\"thread\":\"{}\",\"file\":\"{}\",\"line\":{line}}}",
        safe(version),
        safe(thread),
        source_path(file)
    )
}

/// Запись о сбое, который остановила Windows: код исключения и смещение адреса от начала
/// программы (`in_exe` — адрес внутри самой программы, а не системной библиотеки).
pub fn exception_line(at: u64, version: &str, code: u32, offset: u64, in_exe: bool) -> String {
    format!(
        "{{\"ev\":\"crash\",\"kind\":\"exception\",\"at\":{at},\"version\":\"{}\",\"code\":\"0x{code:08X}\",\"offset\":{offset},\"in_exe\":{in_exe}}}",
        safe(version)
    )
}

fn append(path: &Path, line: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

/// Записывать сбои в `to` (см. `diaglog::crash_path`); `None` — перестать (журнал выключен).
/// Первый вызов ставит обработчики сбоев, следующие только меняют файл.
pub fn record(to: Option<PathBuf>, version: &'static str) {
    *FILE.lock().unwrap_or_else(|e| e.into_inner()) = to;
    HOOKS.call_once(|| {
        let _ = VERSION.set(version);
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(path) = file() {
                let thread = std::thread::current();
                let (source, line) = info.location().map_or(("", 0), |l| (l.file(), l.line()));
                let name = thread.name().unwrap_or("");
                append(&path, &panic_line(unix_now(), version, name, source, line));
            }
            previous(info);
        }));
        #[cfg(windows)]
        native::install();
    });
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows::core::PCWSTR;
    use windows::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    /// Windows зовёт это, когда исключение никто не обработал (обращение по неверному адресу в
    /// системном вызове и подобное). После записи решение остаётся за системой.
    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
        let record = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref());
        if let (Some(record), Some(path)) = (record, file()) {
            let base = GetModuleHandleW(PCWSTR::null()).map_or(0, |m| m.0 as usize);
            let address = record.ExceptionAddress as usize;
            // Размер программы заведомо меньше 256 МБ: дальше — уже другие библиотеки.
            let in_exe = base != 0 && address >= base && address - base < (256 << 20);
            let offset = if in_exe { (address - base) as u64 } else { 0 };
            append(
                &path,
                &exception_line(
                    unix_now(),
                    VERSION.get().copied().unwrap_or(""),
                    record.ExceptionCode.0 as u32,
                    offset,
                    in_exe,
                ),
            );
        }
        EXCEPTION_CONTINUE_SEARCH
    }

    pub fn install() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_record_has_place_in_code_and_nothing_else() {
        let l = panic_line(
            1_797_000_000,
            "0.0.1",
            "ls-engine",
            "C:\\Users\\Имя Пользователя\\src\\crates\\platform-windows\\src\\engine.rs",
            412,
        );
        assert_eq!(
            l,
            "{\"ev\":\"crash\",\"kind\":\"panic\",\"at\":1797000000,\"version\":\"0.0.1\",\"thread\":\"ls-engine\",\"file\":\"C_/Users/________________/src/crates/platform-windows/src/engine.rs\",\"line\":412}"
        );
        assert!(l.is_ascii(), "в записи только латиница");
    }

    #[test]
    fn long_source_path_keeps_its_end() {
        let long = format!("{}/crates/core/src/chat.rs", "x".repeat(300));
        let l = panic_line(0, "1", "t", &long, 1);
        assert!(l.contains("/crates/core/src/chat.rs\""));
        assert!(l.len() < 220);
    }

    #[test]
    fn panic_is_recorded_only_while_a_file_is_set() {
        let dir = std::env::temp_dir().join(format!("ls-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("crash.jsonl");
        record(Some(path.clone()), "9.9.9");
        let caught = std::thread::Builder::new()
            .name("ls-test-thread".into())
            .spawn(|| panic!("секретный набранный текст"))
            .unwrap()
            .join();
        assert!(caught.is_err());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"kind\":\"panic\""), "{text}");
        assert!(text.contains("\"thread\":\"ls-test-thread\""), "{text}");
        assert!(text.contains("crash.rs\""), "{text}");
        assert!(
            !text.contains("секрет"),
            "сообщение паники в запись не попадает"
        );
        // Журнал выключили: новых записей нет.
        record(None, "9.9.9");
        let _ = std::thread::Builder::new()
            .name("ls-test-off".into())
            .spawn(|| panic!("ещё раз"))
            .unwrap()
            .join();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(!after.contains("ls-test-off"), "{after}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exception_record_is_codes_only() {
        assert_eq!(
            exception_line(5, "0.0.1", 0xC000_0005, 74_565, true),
            "{\"ev\":\"crash\",\"kind\":\"exception\",\"at\":5,\"version\":\"0.0.1\",\"code\":\"0xC0000005\",\"offset\":74565,\"in_exe\":true}"
        );
    }
}
