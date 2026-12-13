//! Обновления программы (ADR-045): что видит человек и когда программа проверяет новую версию.
//!
//! Сети и вызовов ОС здесь нет: это только правила. В сеть ходит модуль `update` программы
//! (`app/src/update.rs`), он же проверяет подпись скачанного установщика. Главное правило
//! (выбор владельца, 13 декабря): программа сама ничего не скачивает и не ставит, она сообщает
//! о новой версии и ждёт, пока человек нажмёт «Установить».

use serde::Serialize;
use std::time::Duration;

/// Первая проверка после запуска: не сразу, чтобы запуск вместе с Windows не шёл в сеть,
/// пока сеть ещё поднимается.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(60);
/// Обычный промежуток между проверками.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Промежуток после неудачной проверки (нет сети, сервер не ответил).
pub const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);
/// Описание версии приходит из сети: длиннее этого в окне не показывается.
pub const NOTES_LIMIT: usize = 1500;

/// Что именно не получилось: от этого зависит, какую кнопку показать.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Check,
    Install,
}

/// Состояние обновления, как его показывает окно настроек.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Phase {
    /// Проверки в этом запуске ещё не было.
    #[default]
    Idle,
    Checking,
    /// Проверка прошла, новее версии нет.
    UpToDate,
    /// Есть новая версия; ничего не скачано, программа ждёт человека.
    Available {
        version: String,
        notes: Option<String>,
    },
    /// Человек нажал «Установить»: идёт загрузка. `percent` нет, если сервер не назвал размер.
    Downloading {
        version: String,
        percent: Option<u8>,
    },
    /// Загрузка проверена по подписи, запускается установщик; программа сейчас закроется.
    Installing {
        version: String,
    },
    Failed {
        step: Step,
        /// Версия, которую не удалось поставить (для кнопки «Повторить»).
        version: Option<String>,
        why: String,
    },
}

/// То, что уходит в окно настроек вместе с остальным состоянием.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateView {
    /// В этой сборке задан адрес обновлений и ключ подписи. Если нет (сборка разработчика),
    /// окно раздел обновлений не показывает.
    pub configured: bool,
    /// Версия работающей программы.
    pub current: String,
    #[serde(flatten)]
    pub phase: Phase,
    /// Время последней удачной проверки, секунды Unix.
    pub checked_at: Option<u64>,
}

/// Состояние обновления этого запуска. Все переходы здесь, чтобы их можно было проверить без сети.
#[derive(Debug, Default)]
pub struct Updates {
    phase: Phase,
    checked_at: Option<u64>,
    /// Версия, о которой человеку уже показано уведомление: второй раз не показываем.
    notified: Option<String>,
}

impl Updates {
    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn view(&self, configured: bool, current: &str) -> UpdateView {
        UpdateView {
            configured,
            current: current.to_string(),
            phase: self.phase.clone(),
            checked_at: self.checked_at,
        }
    }

    fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking | Phase::Downloading { .. } | Phase::Installing { .. }
        )
    }

    /// Начать проверку. `false` — сейчас идёт проверка или установка, вторую не начинаем.
    /// Найденная раньше версия на время проверки остаётся на экране: кнопка «Установить»
    /// не должна пропадать из-под руки.
    pub fn begin_check(&mut self) -> bool {
        if self.busy() {
            return false;
        }
        if !matches!(self.phase, Phase::Available { .. }) {
            self.phase = Phase::Checking;
        }
        true
    }

    /// Проверка нашла новую версию. Возвращает `true`, если о ней надо показать уведомление
    /// (о каждой версии один раз за запуск).
    pub fn found(&mut self, version: &str, notes: Option<&str>, now: u64) -> bool {
        self.checked_at = Some(now);
        self.phase = Phase::Available {
            version: version.to_string(),
            notes: notes.and_then(clean_notes),
        };
        if self.notified.as_deref() == Some(version) {
            return false;
        }
        self.notified = Some(version.to_string());
        true
    }

    pub fn up_to_date(&mut self, now: u64) {
        self.checked_at = Some(now);
        self.phase = Phase::UpToDate;
    }

    /// Проверка не удалась. Если новая версия уже была найдена, она остаётся на экране:
    /// пропавшая сеть не отменяет то, что человек уже видел.
    pub fn check_failed(&mut self, why: &str) {
        if matches!(self.phase, Phase::Available { .. }) {
            return;
        }
        self.phase = Phase::Failed {
            step: Step::Check,
            version: None,
            why: clean_line(why),
        };
    }

    /// Человек нажал «Установить». Возвращает версию, если ставить есть что и установка не идёт.
    pub fn begin_install(&mut self) -> Option<String> {
        let version = match &self.phase {
            Phase::Available { version, .. } => version.clone(),
            Phase::Failed {
                step: Step::Install,
                version: Some(version),
                ..
            } => version.clone(),
            _ => return None,
        };
        self.phase = Phase::Downloading {
            version: version.clone(),
            percent: None,
        };
        Some(version)
    }

    /// Загружено `done` байт из `total`. Возвращает `true`, если число на экране изменилось
    /// (окно незачем перерисовывать на каждый кусок).
    pub fn progress(&mut self, done: u64, total: Option<u64>) -> bool {
        let Phase::Downloading { percent, .. } = &mut self.phase else {
            return false;
        };
        let now = percent_of(done, total);
        if *percent == now {
            return false;
        }
        *percent = now;
        true
    }

    /// Загрузка закончена и подпись сошлась: дальше работает установщик.
    pub fn installing(&mut self) {
        if let Phase::Downloading { version, .. } = &self.phase {
            self.phase = Phase::Installing {
                version: version.clone(),
            };
        }
    }

    pub fn install_failed(&mut self, why: &str) {
        let version = match &self.phase {
            Phase::Downloading { version, .. } | Phase::Installing { version } => {
                Some(version.clone())
            }
            _ => None,
        };
        self.phase = Phase::Failed {
            step: Step::Install,
            version,
            why: clean_line(why),
        };
    }

    /// Через сколько проверять снова после только что законченной проверки.
    pub fn next_check_in(&self) -> Duration {
        match self.phase {
            Phase::Failed {
                step: Step::Check, ..
            } => RETRY_AFTER_FAILURE,
            _ => CHECK_EVERY,
        }
    }
}

/// Доля загрузки в процентах; `None`, если размер неизвестен. 100 показывается только когда
/// загружено всё.
pub fn percent_of(done: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|t| *t > 0)?;
    let done = done.min(total);
    Some(((done as u128 * 100) / total as u128) as u8)
}

/// Описание версии для окна: текст приходит из сети, поэтому управляющие знаки убираются, а
/// длина ограничена. Окно показывает его как обычный текст, не как разметку.
pub fn clean_notes(raw: &str) -> Option<String> {
    let mut out = String::new();
    for c in raw.trim().chars() {
        if out.chars().count() >= NOTES_LIMIT {
            out.push('…');
            break;
        }
        match c {
            '\n' => out.push('\n'),
            '\r' => {}
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

/// Причина неудачи одной строкой: сообщения библиотек бывают многострочными и длинными.
fn clean_line(raw: &str) -> String {
    let line: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(300) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_installed_until_the_person_asks() {
        let mut u = Updates::default();
        assert!(u.begin_check());
        assert!(u.found("0.2.0", Some("Исправления"), 100));
        // Найдена версия: состояние ждёт человека, загрузки нет.
        assert_eq!(
            u.phase(),
            &Phase::Available {
                version: "0.2.0".into(),
                notes: Some("Исправления".into())
            }
        );
        assert_eq!(u.begin_install().as_deref(), Some("0.2.0"));
        assert!(matches!(
            u.phase(),
            Phase::Downloading { percent: None, .. }
        ));
    }

    #[test]
    fn install_cannot_start_without_a_found_version() {
        let mut u = Updates::default();
        assert_eq!(u.begin_install(), None);
        u.begin_check();
        assert_eq!(u.begin_install(), None, "идёт проверка");
        u.up_to_date(5);
        assert_eq!(u.begin_install(), None, "новой версии нет");
        u.begin_check();
        u.check_failed("нет сети");
        assert_eq!(u.begin_install(), None, "проверка не удалась");
    }

    #[test]
    fn a_version_is_announced_once_per_run() {
        let mut u = Updates::default();
        u.begin_check();
        assert!(u.found("0.2.0", None, 1));
        assert!(u.begin_check());
        assert!(!u.found("0.2.0", None, 2), "та же версия на другой день");
        assert!(u.begin_check());
        assert!(u.found("0.3.0", None, 3), "вышла ещё одна");
    }

    #[test]
    fn found_version_survives_a_later_failed_check() {
        let mut u = Updates::default();
        u.begin_check();
        u.found("0.2.0", None, 1);
        assert!(u.begin_check());
        assert!(
            matches!(u.phase(), Phase::Available { .. }),
            "на время проверки кнопка остаётся"
        );
        u.check_failed("нет сети");
        assert!(matches!(u.phase(), Phase::Available { .. }));
        assert_eq!(u.next_check_in(), CHECK_EVERY);
    }

    #[test]
    fn second_check_or_install_does_not_start_while_one_runs() {
        let mut u = Updates::default();
        assert!(u.begin_check());
        assert!(!u.begin_check());
        u.found("0.2.0", None, 1);
        u.begin_install();
        assert!(!u.begin_check(), "идёт загрузка");
        assert_eq!(u.begin_install(), None, "вторая загрузка не начинается");
        u.installing();
        assert!(!u.begin_check());
        assert_eq!(
            u.phase(),
            &Phase::Installing {
                version: "0.2.0".into()
            }
        );
    }

    #[test]
    fn failed_install_can_be_retried_and_failed_check_is_retried_sooner() {
        let mut u = Updates::default();
        u.begin_check();
        u.found("0.2.0", None, 1);
        u.begin_install();
        u.install_failed("подпись не сошлась");
        assert_eq!(
            u.phase(),
            &Phase::Failed {
                step: Step::Install,
                version: Some("0.2.0".into()),
                why: "подпись не сошлась".into()
            }
        );
        assert_eq!(u.begin_install().as_deref(), Some("0.2.0"));

        let mut u = Updates::default();
        u.begin_check();
        u.check_failed("error sending request\n  caused by: dns error");
        assert_eq!(u.next_check_in(), RETRY_AFTER_FAILURE);
        let Phase::Failed { why, .. } = u.phase() else {
            panic!()
        };
        assert_eq!(why, "error sending request caused by: dns error");
    }

    #[test]
    fn progress_reports_only_changes() {
        let mut u = Updates::default();
        u.begin_check();
        u.found("0.2.0", None, 1);
        assert!(!u.progress(1, Some(10)), "загрузка ещё не начата");
        u.begin_install();
        assert!(u.progress(0, Some(1000)));
        assert!(!u.progress(5, Some(1000)), "всё ещё 0 %");
        assert!(u.progress(500, Some(1000)));
        assert_eq!(
            u.phase(),
            &Phase::Downloading {
                version: "0.2.0".into(),
                percent: Some(50)
            }
        );
        assert!(u.progress(600, None), "размер пропал: число убирается");
        assert!(matches!(
            u.phase(),
            Phase::Downloading { percent: None, .. }
        ));
    }

    #[test]
    fn percent_is_bounded_and_needs_a_size() {
        assert_eq!(percent_of(0, None), None);
        assert_eq!(percent_of(5, Some(0)), None);
        assert_eq!(percent_of(999, Some(1000)), Some(99));
        assert_eq!(percent_of(1000, Some(1000)), Some(100));
        assert_eq!(percent_of(5000, Some(1000)), Some(100));
        assert_eq!(percent_of(u64::MAX, Some(u64::MAX)), Some(100));
    }

    #[test]
    fn notes_from_the_network_are_cleaned_and_cut() {
        assert_eq!(clean_notes("  \r\n "), None);
        assert_eq!(
            clean_notes("Строка\r\nвторая\u{7}\tконец").as_deref(),
            Some("Строка\nвторая конец")
        );
        let long = "я".repeat(NOTES_LIMIT + 50);
        let cut = clean_notes(&long).unwrap();
        assert_eq!(cut.chars().count(), NOTES_LIMIT + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn view_is_what_the_window_reads() {
        let mut u = Updates::default();
        u.begin_check();
        u.found("0.2.0", None, 77);
        let v = serde_json::to_value(u.view(true, "0.1.0")).unwrap();
        assert_eq!(v["configured"], true);
        assert_eq!(v["current"], "0.1.0");
        assert_eq!(v["phase"], "available");
        assert_eq!(v["version"], "0.2.0");
        assert_eq!(v["checked_at"], 77);
        let v = serde_json::to_value(Updates::default().view(false, "0.1.0")).unwrap();
        assert_eq!(v["phase"], "idle");
    }
}
