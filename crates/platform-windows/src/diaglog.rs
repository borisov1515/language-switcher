//! Журнал диагностики на диске (ADR-016): коды причин, длина слова в клавишах, имя программы,
//! время. Текста, клавиш и заголовков окон здесь нет и быть не может: в запись попадают только
//! поля `DiagEvent`. По умолчанию журнал выключен; включается ключом запуска.

use crate::engine::DiagEvent;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Имя программы для журнала: только латиница, цифры и `._-`.
pub(crate) fn safe(name: &str) -> String {
    name.chars()
        .take(64)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Одна строка журнала (JSON).
pub fn line(tick: u64, ev: &DiagEvent) -> String {
    let reason = ev
        .reason
        .map(|r| format!("{r:?}"))
        .unwrap_or_else(|| ev.note.to_string());
    format!(
        "{{\"t\":{tick},\"ev\":\"{}\",\"reason\":\"{}\",\"note\":\"{}\",\"keys\":{},\"app\":\"{}\",\"ms\":{},\"ok\":{}}}",
        ev.what,
        reason,
        ev.note,
        ev.keys,
        safe(&ev.app),
        ev.ms,
        ev.ok
    )
}

pub struct DiagFile(File);

impl DiagFile {
    pub fn open(path: &Path) -> Result<DiagFile, String> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map(DiagFile)
            .map_err(|e| format!("журнал диагностики {}: {e}", path.display()))
    }

    pub fn write(&mut self, tick: u64, ev: &DiagEvent) {
        let _ = writeln!(self.0, "{}", line(tick, ev));
    }

    /// Служебная строка (запуск, счётчики). Только готовый JSON без пользовательских данных.
    pub fn raw(&mut self, json: &str) {
        let _ = writeln!(self.0, "{json}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ls_core::diag::Reason;

    #[test]
    fn line_has_codes_and_numbers_only() {
        let ev = DiagEvent {
            what: "decision",
            reason: Some(Reason::CorrectedByDictionary),
            keys: 6,
            app: "Мой \"редактор\"\n".into(),
            ms: 61,
            ok: true,
            note: "",
        };
        let l = line(123, &ev);
        assert_eq!(
            l,
            "{\"t\":123,\"ev\":\"decision\",\"reason\":\"CorrectedByDictionary\",\"note\":\"\",\"keys\":6,\"app\":\"_______________\",\"ms\":61,\"ok\":true}"
        );
        let ev = DiagEvent {
            what: "fix",
            reason: None,
            keys: 6,
            app: "notepad".into(),
            ms: 58,
            ok: true,
            note: "selection_deleted",
        };
        assert!(line(1, &ev).contains("\"reason\":\"selection_deleted\""));
        assert!(line(1, &ev).contains("\"app\":\"notepad\""));
    }
}
