//! Автозапуск через раздел Run реестра текущего пользователя (ADR-019): без прав администратора,
//! ничего не регистрируется глобально.

use crate::reg::{Hive, Key};
use ls_settings::autostart::{run_command, startup_approved_blocks};
use ls_settings::{Autostart, AutostartState};
use std::path::PathBuf;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub struct RegistryAutostart {
    value_name: String,
    exe: PathBuf,
}

impl RegistryAutostart {
    pub fn new(value_name: impl Into<String>, exe: impl Into<PathBuf>) -> Self {
        RegistryAutostart {
            value_name: value_name.into(),
            exe: exe.into(),
        }
    }

    /// Имя значения в разделе Run.
    pub const VALUE_NAME: &'static str = "Typoglot";
    /// Имя значения до переименования программы (ADR-029).
    pub const LEGACY_VALUE_NAME: &'static str = "LanguageSwitcher";

    /// Для запущенной программы: её собственный файл.
    pub fn for_current_exe() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(Self::new(Self::VALUE_NAME, exe))
    }

    /// Убрать запись автозапуска под старым именем, вместе с отметкой «выключено» из диспетчера
    /// задач. Ошибки не мешают запуску программы.
    pub fn remove_legacy(value_name: &str) {
        if let Some(run) = Key::open(Hive::CurrentUser, RUN) {
            if run.string(value_name).is_some() {
                if let Ok(run) = Key::create(Hive::CurrentUser, RUN) {
                    let _ = run.delete_value(value_name);
                }
                if let Ok(approved) = Key::create(Hive::CurrentUser, APPROVED) {
                    let _ = approved.delete_value(value_name);
                }
            }
        }
    }
}

impl Autostart for RegistryAutostart {
    fn state(&self) -> AutostartState {
        let want = match run_command(&self.exe) {
            Ok(c) => c,
            Err(why) => return AutostartState::Unavailable(why),
        };
        let current = Key::open(Hive::CurrentUser, RUN).and_then(|k| k.string(&self.value_name));
        // Запись с другим путём (программу перенесли) считаем выключенной: её надо переписать.
        if current.as_deref().map(str::to_lowercase) != Some(want.to_lowercase()) {
            return AutostartState::Disabled;
        }
        let blocked = Key::open(Hive::CurrentUser, APPROVED)
            .and_then(|k| k.raw(&self.value_name))
            .is_some_and(|(_, bytes)| startup_approved_blocks(&bytes));
        if blocked {
            AutostartState::BlockedBySystem(
                "Автозапуск выключен в диспетчере задач или параметрах Windows (Приложения → Автозагрузка)".into(),
            )
        } else {
            AutostartState::Enabled
        }
    }

    fn set(&self, enabled: bool) -> Result<(), String> {
        let run = Key::create(Hive::CurrentUser, RUN)?;
        if enabled {
            run_command(&self.exe).and_then(|cmd| run.set_string(&self.value_name, &cmd))?;
            // Если человек выключал запись в диспетчере задач, а теперь включил у нас, снимаем отметку.
            if let Ok(approved) = Key::create(Hive::CurrentUser, APPROVED) {
                approved.delete_value(&self.value_name)?;
            }
            Ok(())
        } else {
            run.delete_value(&self.value_name)
        }
    }
}
