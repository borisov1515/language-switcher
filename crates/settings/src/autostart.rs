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

/// Команда для записи автозапуска. Свои имена (папка, файл, запись реестра) программа держит
/// латиницей (ADR-019), но путь к профилю человека бывает любым: учётная запись с кириллицей в
/// имени даёт `C:\Users\Андрей\AppData\Local\Typoglot`. Реестр хранит строку в UTF-16, поэтому
/// такой путь записывается как есть (ADR-042, проверено установкой в папку с кириллицей).
pub fn run_command(exe: &Path) -> Result<String, String> {
    let text = exe
        .to_str()
        .ok_or_else(|| "путь к программе не читается как текст".to_string())?;
    if text.contains('"') {
        return Err("в пути к программе есть кавычка".into());
    }
    Ok(format!("\"{text}\" {BACKGROUND_ARG}"))
}

/// Параметр, которым установщик спрашивает и задаёт автозапуск: `--autostart on|off|query`
/// (ADR-042). Программа выполняет команду и сразу выходит, окна и трей не создаются.
pub const SETUP_ARG: &str = "--autostart";

/// Команда установщика.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupCommand {
    /// Узнать, что человек выбрал раньше.
    Query,
    /// Включить или выключить и запомнить выбор.
    Set(bool),
}

/// Коды выхода для установщика. Ответы на `query` начинаются с 10, чтобы их нельзя было спутать
/// с аварийным завершением или с успехом другой команды.
pub mod exit_code {
    pub const OK: i32 = 0;
    pub const FAILED: i32 = 1;
    pub const BAD_ARGUMENT: i32 = 2;
    /// Автозапуск включён.
    pub const WANTED: i32 = 10;
    /// Автозапуск выключен человеком (в программе, при прошлой установке или в диспетчере задач).
    pub const NOT_WANTED: i32 = 11;
    /// Выбора ещё не было: первая установка.
    pub const NEVER_SET: i32 = 12;
}

/// Найти команду установщика среди параметров запуска. `None` — обычный запуск программы.
pub fn setup_command<I>(args: I) -> Option<Result<SetupCommand, String>>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter().skip_while(|a| a != SETUP_ARG);
    args.next()?;
    Some(match args.next().as_deref() {
        Some("on") => Ok(SetupCommand::Set(true)),
        Some("off") => Ok(SetupCommand::Set(false)),
        Some("query") => Ok(SetupCommand::Query),
        other => Err(format!(
            "после {SETUP_ARG} нужно on, off или query, получено: {}",
            other.unwrap_or("ничего")
        )),
    })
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
            r"C:\Users\Test User\AppData\Local\Typoglot\typoglot.exe",
        ))
        .unwrap();
        assert_eq!(
            cmd,
            r#""C:\Users\Test User\AppData\Local\Typoglot\typoglot.exe" --background"#
        );
    }

    #[test]
    fn profile_path_with_cyrillic_is_written_as_is() {
        let cmd = run_command(&PathBuf::from(
            r"C:\Users\Андрей\AppData\Local\Typoglot\typoglot.exe",
        ))
        .unwrap();
        assert_eq!(
            cmd,
            r#""C:\Users\Андрей\AppData\Local\Typoglot\typoglot.exe" --background"#
        );
    }

    #[test]
    fn quote_in_path_is_refused() {
        let err = run_command(&PathBuf::from("C:\\a\"b\\typoglot.exe")).unwrap_err();
        assert!(err.contains("кавычка"), "{err}");
    }

    #[test]
    fn setup_command_is_found_among_arguments() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(setup_command(args(&[])), None);
        assert_eq!(setup_command(args(&["--background"])), None);
        assert_eq!(
            setup_command(args(&["--autostart", "on"])),
            Some(Ok(SetupCommand::Set(true)))
        );
        assert_eq!(
            setup_command(args(&["--autostart", "off"])),
            Some(Ok(SetupCommand::Set(false)))
        );
        assert_eq!(
            setup_command(args(&["--diag-log", "x", "--autostart", "query"])),
            Some(Ok(SetupCommand::Query))
        );
        assert!(setup_command(args(&["--autostart"])).unwrap().is_err());
        assert!(setup_command(args(&["--autostart", "maybe"]))
            .unwrap()
            .is_err());
    }

    #[test]
    fn startup_approved_flags() {
        assert!(startup_approved_blocks(&[3, 0, 0, 0]));
        assert!(!startup_approved_blocks(&[2, 0, 0, 0]));
        assert!(!startup_approved_blocks(&[6, 0]));
        assert!(!startup_approved_blocks(&[]));
    }
}
