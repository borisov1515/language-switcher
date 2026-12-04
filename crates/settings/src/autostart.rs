//! Автозапуск (FR-21, ADR-019): чистая часть. Запись в реестр делает платформенный слой.

use std::path::Path;

/// Состояние автозапуска в системе.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", content = "reason", rename_all = "snake_case")]
pub enum AutostartState {
    Enabled,
    Disabled,
    /// Запись есть, но пользователь выключил её в диспетчере задач или параметрах Windows.
    BlockedBySystem(String),
    /// Включить нельзя (например, путь с нелатинскими буквами).
    Unavailable(String),
}

/// Управление автозапуском; в Windows — раздел Run реестра текущего пользователя.
pub trait Autostart: Send + Sync {
    fn state(&self) -> AutostartState;
    fn set(&self, enabled: bool) -> Result<(), String>;
}

/// Параметр, с которым программа стартует при входе: без окна, только фон.
pub const BACKGROUND_ARG: &str = "--background";

/// Команда для записи автозапуска. Путь к программе только латиницей: кириллица в пути ломала
/// ярлыки и записи в прошлой версии (ADR-019).
pub fn run_command(exe: &Path) -> Result<String, String> {
    let text = exe
        .to_str()
        .ok_or_else(|| "путь к программе не читается как текст".to_string())?;
    if !text.is_ascii() {
        return Err(format!(
            "путь к программе содержит не латинские символы: {text}. Установите её в папку с латинским путём"
        ));
    }
    if text.contains('"') {
        return Err("в пути к программе есть кавычка".into());
    }
    Ok(format!("\"{text}\" {BACKGROUND_ARG}"))
}

/// Разобрать значение StartupApproved\Run: первый байт нечётный (например, 3) — выключено
/// пользователем, чётный (2, 6) — разрешено.
pub fn startup_approved_blocks(value: &[u8]) -> bool {
    value.first().is_some_and(|b| b & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn command_is_quoted_and_marked_background() {
        let cmd = run_command(&PathBuf::from(
            r"C:\Users\Test User\AppData\Local\LanguageSwitcher\ls.exe",
        ))
        .unwrap();
        assert_eq!(
            cmd,
            r#""C:\Users\Test User\AppData\Local\LanguageSwitcher\ls.exe" --background"#
        );
    }

    #[test]
    fn non_latin_path_is_refused() {
        let err = run_command(&PathBuf::from(r"C:\Users\Андрей\ls.exe")).unwrap_err();
        assert!(err.contains("латинск"), "{err}");
    }

    #[test]
    fn startup_approved_flags() {
        assert!(startup_approved_blocks(&[3, 0, 0, 0]));
        assert!(!startup_approved_blocks(&[2, 0, 0, 0]));
        assert!(!startup_approved_blocks(&[6, 0]));
        assert!(!startup_approved_blocks(&[]));
    }
}
