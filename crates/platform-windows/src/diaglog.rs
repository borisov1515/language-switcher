//! Журнал работы на диске (ADR-016): коды причин, длина слова в клавишах, имя программы,
//! время. Текста, клавиш и заголовков окон здесь нет и быть не может: в запись попадают только
//! поля `DiagEvent` и служебные строки из чисел и кодов.
//!
//! Программа ведёт журнал всегда (его можно выключить в настройках): без него нельзя понять,
//! работала ли она и почему остановилась. Файл не растёт без конца: дойдя до предела, он
//! становится «прошлым» (`.1`), а запись продолжается с пустого файла; хранится один прошлый.

use crate::engine::DiagEvent;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Предел размера файла журнала, который программа ведёт сама: около двух недель работы.
pub const JOURNAL_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Время по календарю, секунды с 1970 года (UTC). По нему строки журнала привязываются ко дню
/// и часу: счётчик `t` идёт от включения компьютера и сам по себе дату не даёт.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Чем закончился прошлый запуск программы, судя по журналу.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrevEnd {
    /// Журнала ещё не было.
    First,
    /// Человек выбрал «Выход».
    Quit,
    /// Windows завершала сеанс: выключение, перезагрузка, выход из системы.
    SessionEnd,
    /// Программа закрылась штатно по другой причине.
    Stopped,
    /// Программа упала: рядом с журналом осталась запись о сбое.
    Crash,
    /// Записи о завершении нет: процесс сняли, пропало питание или сбой не оставил записи.
    Lost,
}

impl PrevEnd {
    pub fn code(self) -> &'static str {
        match self {
            PrevEnd::First => "first",
            PrevEnd::Quit => "quit",
            PrevEnd::SessionEnd => "session_end",
            PrevEnd::Stopped => "stopped",
            PrevEnd::Crash => "crash",
            PrevEnd::Lost => "lost",
        }
    }
}

/// Файл записей о сбоях рядом с журналом (`crash.jsonl`).
pub fn crash_path(journal: &Path) -> PathBuf {
    journal.with_file_name("crash.jsonl")
}

/// Прошлый файл журнала (`<имя>.1`).
pub fn rotated_path(journal: &Path) -> PathBuf {
    let mut name = journal.file_name().unwrap_or_default().to_os_string();
    name.push(".1");
    journal.with_file_name(name)
}

/// Последняя непустая строка файла (читается только его хвост).
fn last_line(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(4096))).ok()?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).ok()?;
    String::from_utf8_lossy(&tail)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(str::to_string)
}

/// Чем закончился прошлый запуск. Вызывается до открытия журнала новым запуском.
pub fn previous_end(journal: &Path) -> PrevEnd {
    if std::fs::metadata(crash_path(journal)).is_ok_and(|m| m.len() > 0) {
        return PrevEnd::Crash;
    }
    let last = last_line(journal).or_else(|| last_line(&rotated_path(journal)));
    match last {
        None => PrevEnd::First,
        Some(l) if !l.contains("\"ev\":\"stop\"") => PrevEnd::Lost,
        Some(l) if l.contains("\"why\":\"quit\"") => PrevEnd::Quit,
        Some(l) if l.contains("\"why\":\"session_end\"") => PrevEnd::SessionEnd,
        Some(_) => PrevEnd::Stopped,
    }
}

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

pub struct DiagFile {
    file: File,
    path: PathBuf,
    /// Сколько байт уже в файле.
    size: u64,
    /// Предел размера; `None` — файл не делится (журнал, заданный ключом запуска для опытов).
    max: Option<u64>,
}

impl DiagFile {
    /// Журнал без предела размера: файл задан ключом запуска, его читают стенды целиком.
    pub fn open(path: &Path) -> Result<DiagFile, String> {
        Self::open_with(path, None)
    }

    /// Журнал, который программа ведёт сама: не больше `max` байт и один прошлый файл.
    pub fn open_rotating(path: &Path, max: u64) -> Result<DiagFile, String> {
        Self::open_with(path, Some(max))
    }

    fn open_with(path: &Path, max: Option<u64>) -> Result<DiagFile, String> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = append(path)?;
        let size = file.metadata().map_or(0, |m| m.len());
        let mut d = DiagFile {
            file,
            path: path.to_path_buf(),
            size,
            max,
        };
        d.take_crash_records();
        Ok(d)
    }

    /// Записи о сбоях прошлого запуска переносятся в журнал, файл сбоев удаляется: о каждом
    /// сбое сообщается один раз. В записях только место в коде программы и время.
    fn take_crash_records(&mut self) {
        let crash = crash_path(&self.path);
        let Ok(text) = std::fs::read_to_string(&crash) else {
            return;
        };
        for l in text.lines().filter(|l| l.starts_with('{')).take(20) {
            self.put(l);
        }
        let _ = std::fs::remove_file(&crash);
    }

    fn put(&mut self, line: &str) {
        if self
            .max
            .is_some_and(|max| self.size + line.len() as u64 + 1 > max)
        {
            self.rotate();
        }
        if writeln!(self.file, "{line}").is_ok() {
            self.size += line.len() as u64 + 1;
        }
    }

    /// Текущий файл становится прошлым, запись продолжается с пустого. Если переименовать не
    /// вышло (файл держит другая программа), запись идёт в прежний файл: строки не теряются.
    fn rotate(&mut self) {
        let old = rotated_path(&self.path);
        let _ = std::fs::remove_file(&old);
        if std::fs::rename(&self.path, &old).is_err() {
            return;
        }
        if let Ok(file) = append(&self.path) {
            self.file = file;
            self.size = 0;
        }
    }

    pub fn write(&mut self, tick: u64, ev: &DiagEvent) {
        self.put(&line(tick, ev));
    }

    /// Служебная строка (запуск, счётчики). Только готовый JSON без пользовательских данных.
    pub fn raw(&mut self, json: &str) {
        self.put(json);
    }
}

fn append(path: &Path) -> Result<File, String> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("журнал {}: {e}", path.display()))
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

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ls-journal-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("journal").join("typoglot.jsonl")
    }

    fn lines(path: &Path) -> Vec<String> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn full_file_becomes_the_previous_one_and_no_line_is_lost() {
        let path = temp("rotate");
        let row = "{\"ev\":\"stats\",\"n\":0000}"; // 24 байта и перевод строки
        let mut d = DiagFile::open_rotating(&path, 100).unwrap();
        for _ in 0..4 {
            d.raw(row);
        }
        assert_eq!(
            lines(&path).len(),
            4,
            "четыре строки по 25 байт входят в предел 100"
        );
        assert!(!rotated_path(&path).exists());
        d.raw(row);
        assert_eq!(lines(&rotated_path(&path)).len(), 4);
        assert_eq!(lines(&path).len(), 1);
        // Второй раз: прошлый файл заменяется, в сумме на диске не больше двух пределов.
        for _ in 0..4 {
            d.raw(row);
        }
        assert_eq!(lines(&rotated_path(&path)).len(), 4);
        assert_eq!(lines(&path).len(), 1);
        drop(d);
        // Новый запуск продолжает тот же файл и помнит его размер.
        let mut d = DiagFile::open_rotating(&path, 100).unwrap();
        for _ in 0..3 {
            d.raw(row);
        }
        assert_eq!(lines(&path).len(), 4);
        d.raw(row);
        assert_eq!(lines(&path).len(), 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn journal_given_by_the_launch_key_is_never_split() {
        let path = temp("plain");
        let mut d = DiagFile::open(&path).unwrap();
        for _ in 0..1000 {
            d.raw("{\"ev\":\"stats\"}");
        }
        assert_eq!(lines(&path).len(), 1000);
        assert!(!rotated_path(&path).exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn previous_end_is_read_from_the_last_line() {
        let path = temp("prev");
        assert_eq!(previous_end(&path), PrevEnd::First);
        let mut d = DiagFile::open_rotating(&path, 1000).unwrap();
        d.raw("{\"ev\":\"start\"}");
        assert_eq!(
            previous_end(&path),
            PrevEnd::Lost,
            "есть запуск, нет завершения"
        );
        d.raw("{\"ev\":\"stop\",\"why\":\"quit\",\"at\":1}");
        assert_eq!(previous_end(&path), PrevEnd::Quit);
        d.raw("{\"ev\":\"start\"}");
        d.raw("{\"ev\":\"stop\",\"why\":\"session_end\",\"at\":2}");
        assert_eq!(previous_end(&path), PrevEnd::SessionEnd);
        d.raw("{\"ev\":\"stop\",\"why\":\"drop\",\"at\":3}");
        assert_eq!(previous_end(&path), PrevEnd::Stopped);
        drop(d);
        // Завершение осталось в прошлом файле, новый ещё пуст.
        std::fs::rename(&path, rotated_path(&path)).unwrap();
        assert_eq!(previous_end(&path), PrevEnd::Stopped);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn crash_record_is_reported_once_and_moved_into_the_journal() {
        let path = temp("crash");
        let mut d = DiagFile::open_rotating(&path, 10_000).unwrap();
        d.raw("{\"ev\":\"stop\",\"why\":\"quit\"}");
        drop(d);
        let record = "{\"ev\":\"crash\",\"kind\":\"panic\",\"file\":\"engine.rs\",\"line\":7}";
        std::fs::write(crash_path(&path), format!("{record}\nмусор не по форме\n")).unwrap();
        assert_eq!(
            previous_end(&path),
            PrevEnd::Crash,
            "сбой важнее записи о выходе"
        );
        let d = DiagFile::open_rotating(&path, 10_000).unwrap();
        drop(d);
        assert!(!crash_path(&path).exists());
        let all = lines(&path);
        assert_eq!(all.last().map(String::as_str), Some(record));
        assert_eq!(all.len(), 2, "строка не по форме в журнал не попадает");
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }
}
