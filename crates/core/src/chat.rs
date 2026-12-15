//! Язык до первой буквы (функция 2; ADR-009, ADR-011, ADR-012, ADR-039): что делать с
//! раскладкой, когда человек вошёл в окно, поле или другой чат. Вызовов ОС нет: платформа
//! читает текст у места ввода и приносит сюда только итог чтения.
//!
//! Правила.
//! 1. Автоматика действует один раз на вход: в окно, в поле или в другой чат того же окна.
//!    Повторное чтение того же чата (щелчок, переход клавишами) раскладку не трогает.
//! 2. Раскладка, которую человек сам выбрал в этом чате, сильнее языка переписки и
//!    возвращается при возврате в этот чат. Она забывается, когда чат сменился.
//! 3. Источники языка по порядку: текст в самом поле ввода (черновик, документ), видимый
//!    текст над полем, распознанный с экрана текст; если текста нет — язык последних слов,
//!    набранных в этом окне.
//! 4. Язык последних слов окна применяется только при входе в окно из другого окна. Когда
//!    человек перешёл на другой элемент того же окна и текста там нет, раскладка остаётся
//!    как есть: её уже выбрали он сам или автоматика по тексту этого окна, и отсутствие
//!    текста этот выбор не отменяет (журнал владельца 12 декабря: в браузере раскладка
//!    прыгала между языком страницы и языком последних набранных слов).
//! 5. Память чата главнее чтения (решение владельца 13 декабря): если последние слова,
//!    набранные человеком в этом чате, на одном языке, включается он, что бы ни говорил
//!    текст переписки. Чат узнаётся по отпечатку, поэтому в одном окне русский чат не
//!    навязывает язык английскому. Текст решает там, где человек ещё не печатал.
//!
//! Конфиденциальность: текста здесь нет. «Отпечаток» чата — числа, посчитанные по словам; он
//! живёт только в памяти и нужен, чтобы отличить один чат от другого (NFR-06).

use crate::langdetect::{Outcome, Shape};
use crate::types::LayoutId;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Откуда взят язык.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Текст в самом поле ввода: черновик сообщения или документ у каретки.
    Field,
    /// Видимый текст рядом с полем, отданный программой (UI Automation).
    Near,
    /// Текст, распознанный с экрана.
    Screen,
    /// Язык последних слов, набранных в этом окне.
    Memory,
    /// Язык последних слов, набранных в этом чате (правило 5).
    ChatMemory,
}

impl Source {
    /// Код для журнала диагностики.
    pub fn code(self) -> &'static str {
        match self {
            Source::Field => "field",
            Source::Near => "near",
            Source::Screen => "screen",
            Source::Memory => "memory",
            Source::ChatMemory => "chat_memory",
        }
    }
}

/// Слова короче в отпечаток не идут: короткие слова одинаковы в любой переписке.
const PRINT_WORD: usize = 5;
/// Сколько слов в отпечатке.
const PRINT_WORDS: usize = 96;

/// Отпечаток видимого текста: по нему один чат отличается от другого. Сам текст по нему не
/// восстановить.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Print {
    words: Vec<u64>,
}

impl Print {
    /// Отпечаток строк; первыми идут ближайшие к месту ввода.
    pub fn of<'a>(lines: impl IntoIterator<Item = &'a str>) -> Print {
        let mut words: Vec<u64> = Vec::new();
        'all: for line in lines {
            for word in line.split(|c: char| !c.is_alphanumeric()) {
                if word.chars().count() < PRINT_WORD {
                    continue;
                }
                let mut h = DefaultHasher::new();
                word.to_lowercase().hash(&mut h);
                let h = h.finish();
                if !words.contains(&h) {
                    words.push(h);
                    if words.len() >= PRINT_WORDS {
                        break 'all;
                    }
                }
            }
        }
        words.sort_unstable();
        Print { words }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// Тот же чат: общих слов не меньше половины меньшего отпечатка. Два пустых отпечатка
    /// считаются одним чатом (в окне нет текста, различать нечем), пустой и непустой — разными.
    pub fn same_chat(&self, other: &Print) -> bool {
        if self.is_empty() || other.is_empty() {
            return self.is_empty() && other.is_empty();
        }
        let common = self
            .words
            .iter()
            .filter(|w| other.words.binary_search(w).is_ok())
            .count();
        common * 2 >= self.len().min(other.len())
    }
}

/// Итог чтения текста у места ввода. Текста в нём нет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// Код языка; `None` — не определён.
    pub lang: Option<String>,
    /// Откуда текст, по которому принято решение (или последний испробованный источник).
    pub source: Option<Source>,
    /// Сколько букв было в этом тексте.
    pub letters: u32,
    pub outcome: Outcome,
    pub print: Print,
    /// Состав текста в числах, для журнала причин.
    pub shape: Shape,
}

impl Reading {
    /// Текста нет вовсе.
    pub fn empty() -> Reading {
        Reading {
            lang: None,
            source: None,
            letters: 0,
            outcome: Outcome::FewLetters,
            print: Print::default(),
            shape: Shape::default(),
        }
    }
}

/// Почему текст читали.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Человек вошёл в окно из другого окна.
    Entered,
    /// Окно то же, фокус перешёл на другой его элемент (другое поле страницы, другая вкладка
    /// браузера). Это тоже вход, но язык последних набранных слов окна здесь не применяется
    /// (правило 4).
    Moved,
    /// Окно и поле те же: человек щёлкнул мышью или нажал клавишу перехода — возможно, открыл
    /// другой чат.
    Recheck,
}

impl Cause {
    pub fn code(self) -> &'static str {
        match self {
            Cause::Entered => "entered",
            Cause::Moved => "moved",
            Cause::Recheck => "recheck",
        }
    }
}

/// Почему раскладка остаётся как есть.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Тот же чат, что и при прошлом чтении: автоматика в нём уже отработала.
    SameChat,
    /// Язык определить не удалось, и в памяти окна его нет.
    Unknown,
}

/// Что делать с раскладкой.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Advice {
    /// Включить раскладку этого языка.
    Language {
        lang: String,
        source: Source,
    },
    /// Вернуть раскладку, которую человек сам выбрал в этом чате (ADR-009).
    Manual(LayoutId),
    Keep(Keep),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub advice: Advice,
    /// В том же окне открыт другой чат: ручной выбор раскладки, сделанный в прежнем, больше
    /// не действует (FR-17).
    pub new_chat: bool,
}

struct Seen {
    print: Print,
    /// Раскладка, выбранная человеком в этом чате.
    manual: Option<LayoutId>,
    /// Чаты этого окна, в которых человек печатал, по давности (последний — в конце).
    chats: Vec<Typed>,
}

/// Чат, в котором человек печатал: отпечаток и языки его последних слов (новые в конце, не
/// больше `STEADY_WORDS`).
struct Typed {
    print: Print,
    words: Vec<String>,
}

/// Сколько окон помним.
const WINDOWS_MAX: usize = 64;
/// Сколько чатов одного окна помним.
const CHATS_MAX: usize = 32;
/// Отпечаток короче стольких слов чат не задаёт: одно-два слова есть в любой переписке, и по
/// ним язык, набранный в одном чате, достался бы другому.
const CHAT_PRINT_MIN: usize = 4;
/// Столько последних слов окна на одном языке делают его языком окна (как ADR-034).
const STEADY_WORDS: usize = 3;

impl Seen {
    fn new() -> Seen {
        Seen {
            print: Print::default(),
            manual: None,
            chats: Vec::new(),
        }
    }

    /// Чат с таким отпечатком среди запомненных. Пустой или слишком короткий отпечаток чатом
    /// не считается: отличить по нему один чат от другого нечем.
    fn chat(&self, print: &Print) -> Option<usize> {
        if print.len() < CHAT_PRINT_MIN {
            return None;
        }
        self.chats.iter().rposition(|c| c.print.same_chat(print))
    }

    /// В окне прочитан чат с таким отпечатком. Если человек в нём печатал, запомненный
    /// отпечаток заменяется свежим: переписка растёт, и сравнивать надо с последним её видом.
    /// Возвращает язык последних слов этого чата, если они на одном языке.
    fn open(&mut self, print: &Print) -> Option<String> {
        let i = self.chat(print)?;
        let mut chat = self.chats.remove(i);
        chat.print = print.clone();
        let lang = steady(&chat.words);
        self.chats.push(chat);
        lang
    }
}

/// Память чатов по окнам: отпечаток последнего прочитанного чата, ручной выбор раскладки в нём
/// и языки слов, набранных в чатах этого окна.
#[derive(Default)]
pub struct ChatMemory {
    /// Окна по давности, последнее — в конце.
    windows: Vec<(u64, Seen)>,
}

impl ChatMemory {
    pub fn new() -> ChatMemory {
        ChatMemory::default()
    }

    fn take(&mut self, window: u64) -> Option<Seen> {
        let i = self.windows.iter().position(|(w, _)| *w == window)?;
        Some(self.windows.remove(i).1)
    }

    fn put(&mut self, window: u64, seen: Seen) {
        self.windows.push((window, seen));
        if self.windows.len() > WINDOWS_MAX {
            self.windows.remove(0);
        }
    }

    /// Человек сам переключил раскладку в этом окне.
    pub fn note_manual(&mut self, window: u64, layout: LayoutId) {
        let mut seen = self.take(window).unwrap_or_else(Seen::new);
        seen.manual = Some(layout);
        self.put(window, seen);
    }

    /// Человек набрал в этом окне слово на языке `lang`: оно записывается чату, который в
    /// окне прочитан последним. Пока в окне ничего не прочитано или текста в нём почти нет
    /// (`CHAT_PRINT_MIN`), слово остаётся только в памяти окна у контроллера.
    pub fn note_word(&mut self, window: u64, lang: &str) {
        let Some((_, seen)) = self.windows.iter_mut().find(|(w, _)| *w == window) else {
            return;
        };
        if seen.print.len() < CHAT_PRINT_MIN {
            return;
        }
        let mut chat = match seen.chat(&seen.print) {
            Some(i) => seen.chats.remove(i),
            None => Typed {
                print: seen.print.clone(),
                words: Vec::new(),
            },
        };
        chat.words.push(lang.to_string());
        if chat.words.len() > STEADY_WORDS {
            chat.words.remove(0);
        }
        seen.chats.push(chat);
        if seen.chats.len() > CHATS_MAX {
            seen.chats.remove(0);
        }
    }

    /// Последнее слово окна отменено (человек вернул исправление): из памяти чата оно тоже
    /// уходит.
    pub fn forget_word(&mut self, window: u64) {
        let Some((_, seen)) = self.windows.iter_mut().find(|(w, _)| *w == window) else {
            return;
        };
        if let Some(i) = seen.chat(&seen.print) {
            seen.chats[i].words.pop();
        }
    }

    /// Ручной выбор в этом окне больше не действует: человек набрал слово на другом языке, и
    /// программа исправила его со сменой раскладки.
    pub fn forget_manual(&mut self, window: u64) {
        if let Some((_, seen)) = self.windows.iter_mut().find(|(w, _)| *w == window) {
            seen.manual = None;
        }
    }

    /// Раскладка, выбранная человеком в чате, который сейчас открыт в окне.
    pub fn manual(&self, window: u64) -> Option<&LayoutId> {
        self.windows
            .iter()
            .find(|(w, _)| *w == window)
            .and_then(|(_, s)| s.manual.as_ref())
    }

    /// Текст прочитан, но решение уже не нужно (человек начал печатать): запомнить, какой чат
    /// открыт, чтобы следующее чтение не приняло его за новый. Ручной выбор остаётся, если чат
    /// тот же или раньше текста не было.
    pub fn observe(&mut self, window: u64, reading: &Reading) {
        let prev = self.take(window);
        let keeps = prev
            .as_ref()
            .is_none_or(|p| p.print.is_empty() || p.print.same_chat(&reading.print));
        let mut seen = prev.unwrap_or_else(Seen::new);
        seen.manual = seen.manual.filter(|_| keeps);
        seen.print = reading.print.clone();
        seen.open(&reading.print);
        self.put(window, seen);
    }

    /// Решить, что делать с раскладкой. `typed` — языки последних слов, набранных в этом окне
    /// (новые в конце), из памяти контроллера.
    pub fn decide(
        &mut self,
        window: u64,
        cause: Cause,
        reading: &Reading,
        typed: &[String],
    ) -> Verdict {
        let prev = self.take(window);
        let known = prev.is_some();
        let same = prev
            .as_ref()
            .is_some_and(|p| p.print.same_chat(&reading.print));
        // Раньше текста в окне не было, теперь он прочитан (программа отдала его не с первого
        // раза или в пустом чате появились сообщения): ручной выбор остаётся в силе.
        let keeps = same || prev.as_ref().is_some_and(|p| p.print.is_empty());
        let mut seen = prev.unwrap_or_else(Seen::new);
        seen.manual = seen.manual.filter(|_| keeps);
        seen.print = reading.print.clone();
        let chat_lang = seen.open(&reading.print);
        let manual = seen.manual.clone();
        self.put(window, seen);
        let new_chat = known && !keeps;
        let advice = if cause == Cause::Recheck && same {
            Advice::Keep(Keep::SameChat)
        } else if let Some(layout) = manual {
            Advice::Manual(layout)
        } else if let Some(lang) = chat_lang {
            // Правило 5: в этом чате человек уже печатал, и его язык главнее текста.
            Advice::Language {
                lang,
                source: Source::ChatMemory,
            }
        } else if let (Some(lang), Some(source)) = (&reading.lang, reading.source) {
            Advice::Language {
                lang: lang.clone(),
                source,
            }
        } else {
            match steady(typed) {
                Some(lang) if cause == Cause::Entered => Advice::Language {
                    lang,
                    source: Source::Memory,
                },
                _ => Advice::Keep(Keep::Unknown),
            }
        };
        Verdict { advice, new_chat }
    }
}

/// Язык последних слов окна, если последние `STEADY_WORDS` слов набраны на нём.
fn steady(typed: &[String]) -> Option<String> {
    let last = typed.last()?;
    (typed.len() >= STEADY_WORDS && typed.iter().rev().take(STEADY_WORDS).all(|l| l == last))
        .then(|| last.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RU: &str = "Привет, завтра встречаемся около десяти возле магазина, возьми документы";
    const RU2: &str = "Посылка пришла сегодня утром, спасибо большое, всё получилось отлично";
    const EN: &str = "Hello, please review the latest changes before tomorrow morning meeting";

    fn reading(text: &str, lang: Option<&str>) -> Reading {
        Reading {
            lang: lang.map(str::to_string),
            source: lang.map(|_| Source::Near),
            letters: text.chars().filter(|c| c.is_alphabetic()).count() as u32,
            outcome: if lang.is_some() {
                Outcome::Clear
            } else {
                Outcome::FewLetters
            },
            print: Print::of(text.lines()),
            shape: Shape::default(),
        }
    }

    fn lang(v: &Verdict) -> Option<(&str, Source)> {
        match &v.advice {
            Advice::Language { lang, source } => Some((lang.as_str(), *source)),
            _ => None,
        }
    }

    #[test]
    fn print_tells_chats_apart() {
        let (a, b) = (Print::of(RU.lines()), Print::of(RU2.lines()));
        assert!(a.same_chat(&a));
        assert!(!a.same_chat(&b));
        // Пришло новое сообщение: чат тот же.
        let grown = format!("{RU}\nХорошо, договорились");
        assert!(a.same_chat(&Print::of(grown.lines())));
        // Без текста различать нечем.
        assert!(Print::default().same_chat(&Print::default()));
        assert!(!a.same_chat(&Print::default()));
    }

    #[test]
    fn print_keeps_no_text() {
        let p = Print::of(["секретное слово пароль"]);
        assert_eq!(p.len(), 3);
        assert!(!format!("{p:?}").contains("секрет"));
    }

    #[test]
    fn entering_a_window_takes_the_language_of_its_text() {
        let mut m = ChatMemory::new();
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        assert!(!v.new_chat);
        // Возврат в то же окно с тем же чатом: язык включается снова (раскладка в Windows общая).
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
    }

    #[test]
    fn recheck_of_the_same_chat_changes_nothing() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        let v = m.decide(1, Cause::Recheck, &reading(RU, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Keep(Keep::SameChat));
        assert!(!v.new_chat);
    }

    #[test]
    fn another_chat_in_the_same_window_is_a_new_entry() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        let v = m.decide(1, Cause::Recheck, &reading(EN, Some("en")), &[]);
        assert_eq!(lang(&v), Some(("en", Source::Near)));
        assert!(v.new_chat);
    }

    #[test]
    fn manual_choice_survives_until_the_chat_changes() {
        let mut m = ChatMemory::new();
        let en = LayoutId("en".into());
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        m.note_manual(1, en.clone());
        // Щелчок в том же чате и возврат в окно: ручной выбор остаётся (FR-17).
        let v = m.decide(1, Cause::Recheck, &reading(RU, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Keep(Keep::SameChat));
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Manual(en));
        // Другой чат: ручной выбор забыт.
        let v = m.decide(1, Cause::Recheck, &reading(RU2, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        assert!(v.new_chat);
        assert_eq!(m.manual(1), None);
    }

    #[test]
    fn manual_choice_is_dropped_on_request() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        m.note_manual(1, LayoutId("en".into()));
        m.forget_manual(1);
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
    }

    #[test]
    fn window_without_text_falls_back_to_typed_words() {
        let mut m = ChatMemory::new();
        let typed: Vec<String> = ["en", "ru", "ru", "ru"].map(String::from).to_vec();
        let v = m.decide(1, Cause::Entered, &Reading::empty(), &typed);
        assert_eq!(lang(&v), Some(("ru", Source::Memory)));
        // Слова на разных языках: языка окна нет.
        let mixed: Vec<String> = ["ru", "en", "ru"].map(String::from).to_vec();
        let v = m.decide(2, Cause::Entered, &Reading::empty(), &mixed);
        assert_eq!(v.advice, Advice::Keep(Keep::Unknown));
        // Повторное чтение память окна не применяет.
        let v = m.decide(3, Cause::Entered, &reading(RU, Some("ru")), &typed);
        assert!(lang(&v).is_some());
        let v = m.decide(3, Cause::Recheck, &Reading::empty(), &typed);
        assert_eq!(v.advice, Advice::Keep(Keep::Unknown));
        assert!(v.new_chat);
    }

    #[test]
    fn another_element_of_the_same_window_does_not_take_typed_words() {
        let mut m = ChatMemory::new();
        let typed: Vec<String> = ["ru", "ru", "ru"].map(String::from).to_vec();
        // Страница на английском: раскладка выбрана по её тексту.
        let v = m.decide(1, Cause::Entered, &reading(EN, Some("en")), &typed);
        assert_eq!(lang(&v), Some(("en", Source::Near)));
        // Фокус перешёл на элемент той же страницы, где текста нет: память окна не применяется.
        let v = m.decide(1, Cause::Moved, &Reading::empty(), &typed);
        assert_eq!(v.advice, Advice::Keep(Keep::Unknown));
        // Рядом с другим полем той же страницы есть текст: по нему раскладка меняется.
        let v = m.decide(1, Cause::Moved, &reading(RU, Some("ru")), &typed);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        // При входе в окно из другого окна память окна действует, как и раньше.
        let v = m.decide(1, Cause::Entered, &Reading::empty(), &typed);
        assert_eq!(lang(&v), Some(("ru", Source::Memory)));
    }

    #[test]
    fn text_that_appears_later_keeps_the_manual_choice() {
        let mut m = ChatMemory::new();
        let en = LayoutId("en".into());
        // Программа отдала текст не с первого раза; человек за это время сам выбрал раскладку.
        m.decide(1, Cause::Entered, &Reading::empty(), &[]);
        m.note_manual(1, en.clone());
        let v = m.decide(1, Cause::Recheck, &reading(RU, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Manual(en.clone()));
        assert!(!v.new_chat);
        // Ответ опоздал: чат запомнен, ручной выбор цел, следующий щелчок ничего не меняет.
        let mut m = ChatMemory::new();
        m.note_manual(1, en.clone());
        m.observe(1, &reading(RU, Some("ru")));
        assert_eq!(m.manual(1), Some(&en));
        let v = m.decide(1, Cause::Recheck, &reading(RU, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Keep(Keep::SameChat));
        m.observe(1, &reading(RU2, Some("ru")));
        assert_eq!(m.manual(1), None);
    }

    fn typed(m: &mut ChatMemory, window: u64, langs: &[&str]) {
        for lang in langs {
            m.note_word(window, lang);
        }
    }

    #[test]
    fn language_typed_in_a_chat_outranks_its_text() {
        let mut m = ChatMemory::new();
        // Переписка русская, человек отвечает в ней по-английски.
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        typed(&mut m, 1, &["en", "en", "en"]);
        // Возврат в окно: текст по-прежнему русский, но в этом чате он печатал по-английски.
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("en", Source::ChatMemory)));
        assert!(!v.new_chat);
        // Собеседник ответил по-русски: переписка выросла, чат тот же, память главнее.
        let grown = format!("Хорошо, договорились, увидимся завтра\n{RU}");
        let v = m.decide(1, Cause::Entered, &reading(&grown, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("en", Source::ChatMemory)));
        // Щелчок в том же чате по-прежнему ничего не меняет.
        let v = m.decide(1, Cause::Recheck, &reading(&grown, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Keep(Keep::SameChat));
    }

    #[test]
    fn message_in_another_language_does_not_beat_what_was_typed_there() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        typed(&mut m, 1, &["ru", "ru", "ru"]);
        // В чат пришло сообщение на английском, и ближайший к полю текст теперь английский.
        let grown = format!("Please send the invoice\n{RU}");
        let v = m.decide(1, Cause::Entered, &reading(&grown, Some("en")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::ChatMemory)));
    }

    #[test]
    fn chats_of_one_window_keep_their_own_typed_language() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        typed(&mut m, 1, &["en", "en", "en"]);
        // Другой чат того же окна: в нём человек не печатал, решает текст.
        let v = m.decide(1, Cause::Recheck, &reading(RU2, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        assert!(v.new_chat);
        typed(&mut m, 1, &["ru", "ru", "ru"]);
        // Возврат в первый чат: его язык не затёрт словами второго.
        let v = m.decide(1, Cause::Recheck, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("en", Source::ChatMemory)));
        let v = m.decide(1, Cause::Recheck, &reading(RU2, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::ChatMemory)));
        // Другое окно с тем же текстом о словах первого окна не знает.
        let v = m.decide(2, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
    }

    #[test]
    fn few_or_mixed_typed_words_leave_the_choice_to_the_text() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        typed(&mut m, 1, &["en", "en"]);
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        // Последние три слова на разных языках.
        typed(&mut m, 1, &["ru", "en"]);
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        // Три подряд на одном: память чата действует; отменённое слово из неё уходит.
        typed(&mut m, 1, &["en", "en"]);
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("en", Source::ChatMemory)));
        m.forget_word(1);
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
    }

    #[test]
    fn chat_memory_needs_text_to_tell_the_chat() {
        let mut m = ChatMemory::new();
        // В окне нет текста: слова остаются только в памяти окна.
        m.decide(1, Cause::Entered, &Reading::empty(), &[]);
        typed(&mut m, 1, &["en", "en", "en"]);
        let v = m.decide(1, Cause::Moved, &Reading::empty(), &[]);
        assert_eq!(v.advice, Advice::Keep(Keep::Unknown));
        // Одно-два длинных слова чат не задают: такое слово есть и в другой переписке.
        let short = "Привет, спасибо";
        m.decide(2, Cause::Entered, &reading(short, None), &[]);
        typed(&mut m, 2, &["en", "en", "en"]);
        let v = m.decide(2, Cause::Entered, &reading(RU2, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        // Слово в окне, где ещё ничего не читали, не теряется с ошибкой.
        m.note_word(3, "en");
        m.forget_word(3);
    }

    #[test]
    fn manual_choice_outranks_chat_memory() {
        let mut m = ChatMemory::new();
        let en = LayoutId("en".into());
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        typed(&mut m, 1, &["ru", "ru", "ru"]);
        m.note_manual(1, en.clone());
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(v.advice, Advice::Manual(en));
        // Ответ, пришедший поздно, память чата не стирает.
        m.forget_manual(1);
        m.observe(1, &reading(RU, Some("ru")));
        let v = m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::ChatMemory)));
    }

    #[test]
    fn chat_is_followed_while_its_text_changes() {
        let words: Vec<String> = (0..40).map(|i| format!("слово{i:02}длинное")).collect();
        let view = |from: usize| words[from..from + 10].join(" ");
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(&view(0), Some("ru")), &[]);
        typed(&mut m, 1, &["en", "en", "en"]);
        // Каждый раз видна переписка, сдвинутая на три слова: с прошлым видом общих слов
        // больше половины, с первым уже почти нет.
        for from in [3, 6, 9, 12] {
            let v = m.decide(1, Cause::Entered, &reading(&view(from), Some("ru")), &[]);
            assert_eq!(lang(&v), Some(("en", Source::ChatMemory)), "сдвиг {from}");
        }
        assert!(!Print::of([view(0).as_str()]).same_chat(&Print::of([view(12).as_str()])));
        // Переписка сменилась целиком, пока человека не было: это уже другой чат.
        let v = m.decide(1, Cause::Entered, &reading(&view(30), Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
    }

    #[test]
    fn only_so_many_chats_of_a_window_are_remembered() {
        let mut m = ChatMemory::new();
        let chat = |i: usize| {
            (0..6)
                .map(|w| format!("чат{i:02}слово{w}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        for i in 0..=CHATS_MAX {
            m.decide(1, Cause::Recheck, &reading(&chat(i), Some("ru")), &[]);
            typed(&mut m, 1, &["en", "en", "en"]);
        }
        // Самый давний чат забыт, следующий за ним ещё помнится.
        let v = m.decide(1, Cause::Recheck, &reading(&chat(0), Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        let v = m.decide(1, Cause::Recheck, &reading(&chat(2), Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("en", Source::ChatMemory)));
    }

    #[test]
    fn windows_do_not_mix() {
        let mut m = ChatMemory::new();
        m.decide(1, Cause::Entered, &reading(RU, Some("ru")), &[]);
        m.note_manual(1, LayoutId("en".into()));
        let v = m.decide(2, Cause::Entered, &reading(RU, Some("ru")), &[]);
        assert_eq!(lang(&v), Some(("ru", Source::Near)));
        assert_eq!(m.manual(2), None);
    }
}
