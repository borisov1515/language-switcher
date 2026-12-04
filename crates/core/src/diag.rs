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
    RememberedByUser,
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
}

impl DiagLog {
    pub fn new(cap: usize) -> Self {
        DiagLog {
            cap,
            items: VecDeque::with_capacity(cap),
        }
    }
    pub fn push(&mut self, r: Record) {
        if self.items.len() == self.cap {
            self.items.pop_front();
        }
        self.items.push_back(r);
    }
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.items.iter()
    }
    pub fn last(&self) -> Option<&Record> {
        self.items.back()
    }
}
