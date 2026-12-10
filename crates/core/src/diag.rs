//! Диагностика: кольцевой буфер причин решений в памяти. Текст слов не хранится (NFR-06).

use crate::types::Millis;
use std::collections::VecDeque;

/// Почему слово исправлено или пропущено.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    // Исправлено
    CorrectedByDictionary,
    /// Слово одинаково в двух языках; раскладка выбрана по порядку предпочтения.
    CorrectedSharedWord,
    /// Слово подходит двум языкам одной письменности; выбран последний использованный.
    CorrectedByPreference,
    CorrectedByNgram,
    /// Короткое слово исправлено вместе со следующим за ним (ADR-034).
    CorrectedWithNext,
    /// Начало слова исправлено, не дожидаясь разделителя (ADR-038).
    CorrectedEarly,
    /// Слово есть и в русском, и в украинском; язык выбран по соседним словам (ADR-040).
    CorrectedByContext,
    /// Римское число, набранное кириллицей: «ЧШЧ» → `XIX` (ADR-040).
    CorrectedNumeral,
    // Пропущено: поле и состояние
    Disabled,
    Paused,
    PasswordField,
    ReadOnlyField,
    ImeComposing,
    ElevatedWindow,
    UnknownField,
    ExcludedApp,
    DeadKey,
    NoLayoutInfo,
    /// Человек сам выбрал раскладку в этом поле (ADR-009).
    ManualLayout,
    // Пропущено: слово
    TooShort,
    HasDigits,
    UrlOrEmail,
    Path,
    Identifier,
    /// Короткое слово заглавными буквами (API, СССР).
    Abbreviation,
    MentionOrHashtag,
    CurrentIsWord,
    NoCandidate,
    Ambiguous,
    NotConfident,
    /// Строки нет в словаре, но она в одной опечатке от слова языка раскладки (ADR-044).
    LooksLikeTypo,
    RememberedByUser,
    /// Перед словом человек стёр знак, которого в слове не было (пробел после прежнего слова,
    /// его буквы): набранное — продолжение прежнего текста, а не слово.
    ContinuedWord,
    /// Предыдущий перенабор ещё не завершён: второе действие не выдаётся.
    RetypePending,
    // Отмена
    Undone,
}

impl Reason {
    pub fn is_correction(self) -> bool {
        matches!(
            self,
            Reason::CorrectedByDictionary
                | Reason::CorrectedSharedWord
                | Reason::CorrectedByPreference
                | Reason::CorrectedByNgram
                | Reason::CorrectedWithNext
                | Reason::CorrectedEarly
                | Reason::CorrectedByContext
                | Reason::CorrectedNumeral
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub at: Millis,
    pub reason: Reason,
    /// Длина слова в клавишах — без самих символов.
    pub keys: usize,
}

#[derive(Debug, Clone)]
pub struct DiagLog {
    cap: usize,
    items: VecDeque<Record>,
    /// Сколько записей сделано за всё время (в буфере остаются последние `cap`).
    total: u64,
}

impl DiagLog {
    pub fn new(cap: usize) -> Self {
        DiagLog {
            cap,
            items: VecDeque::with_capacity(cap),
            total: 0,
        }
    }
    pub fn push(&mut self, r: Record) {
        if self.items.len() == self.cap {
            self.items.pop_front();
        }
        self.items.push_back(r);
        self.total += 1;
    }
    /// Сколько записей сделано за всё время.
    pub fn total(&self) -> u64 {
        self.total
    }
    /// Записи, сделанные после того, как `total()` вернул `seen` (если они ещё в буфере).
    pub fn since(&self, seen: u64) -> impl Iterator<Item = &Record> {
        let fresh = self.total.saturating_sub(seen).min(self.items.len() as u64) as usize;
        self.items.iter().skip(self.items.len() - fresh)
    }
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.items.iter()
    }
    pub fn last(&self) -> Option<&Record> {
        self.items.back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn since_returns_only_fresh_records() {
        let mut log = DiagLog::new(2);
        let rec = |at| Record {
            at,
            reason: Reason::TooShort,
            keys: 1,
        };
        log.push(rec(1));
        let seen = log.total();
        assert_eq!(log.since(seen).count(), 0);
        log.push(rec(2));
        log.push(rec(3));
        log.push(rec(4));
        // Сделано три записи, в буфере помещаются две последние.
        let fresh: Vec<_> = log.since(seen).map(|r| r.at).collect();
        assert_eq!(fresh, [3, 4]);
        assert_eq!(
            log.since(log.total() - 1).map(|r| r.at).collect::<Vec<_>>(),
            [4]
        );
    }
}
