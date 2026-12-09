//! Язык видимого текста (ADR-011, ADR-039): на каком из языков пользователя написана переписка
//! или документ рядом с местом ввода. Вызовов ОС нет.
//!
//! Конфиденциальность: текст приходит сюда только на время вызова и нигде не сохраняется;
//! наружу уходит код языка и число букв (NFR-06).

use crate::classifier::Classifier;

/// Почему язык определён или не определён.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Язык определён с явным перевесом.
    Clear,
    /// Букв меньше порога.
    FewLetters,
    /// Письменность или язык не перевешивает: текст смешанный.
    Mixed,
    /// Текст написан письменностью, которой нет среди языков пользователя.
    Foreign,
}

impl Outcome {
    /// Код для журнала диагностики.
    pub fn code(self) -> &'static str {
        match self {
            Outcome::Clear => "clear",
            Outcome::FewLetters => "few_letters",
            Outcome::Mixed => "mixed",
            Outcome::Foreign => "foreign",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// Код языка («en», «ru», «uk»); `None` — не определён.
    pub lang: Option<String>,
    /// Сколько букв учтено.
    pub letters: u32,
    pub outcome: Outcome,
}

/// Письменность языка: от неё зависит первый шаг (латиница или кириллица).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Cyrillic,
}

/// Письменность по коду языка; `None` — язык детектору неизвестен.
pub fn script_of(lang: &str) -> Option<Script> {
    match lang {
        "ru" | "uk" | "be" | "bg" | "sr" | "mk" | "kk" => Some(Script::Cyrillic),
        "en" | "de" | "fr" | "es" | "it" | "pt" | "pl" | "nl" | "cs" | "sv" | "tr" | "ro"
        | "hu" | "da" | "fi" | "nb" | "sk" | "lt" | "lv" | "et" | "hr" | "sl" => {
            Some(Script::Latin)
        }
        _ => None,
    }
}

fn script_of_char(c: char) -> Option<Script> {
    match c {
        'a'..='z' | 'A'..='Z' | '\u{00C0}'..='\u{024F}' => Some(Script::Latin),
        '\u{0400}'..='\u{04FF}' => Some(Script::Cyrillic),
        _ => None,
    }
}

/// Доля букв главной письменности, ниже которой текст считается смешанным.
const SCRIPT_SHARE: f64 = 0.65;

/// Определить язык текста. `lines` — строки от ближайшей к месту ввода к дальним; `langs` —
/// языки пользователя (включённые раскладки); `min_letters` — меньше стольких букв ответа нет.
pub fn detect<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    langs: &[String],
    classifier: &Classifier,
    min_letters: u32,
) -> Detection {
    let (mut latin, mut cyr) = (0u32, 0u32);
    let (mut ru_only, mut uk_only) = (0u32, 0u32);
    let mut words: Vec<String> = Vec::new();
    for line in lines {
        for raw in line.split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’')) {
            let word = raw.trim_matches(|c| c == '\'' || c == '’').to_lowercase();
            if word.is_empty() {
                continue;
            }
            for c in word.chars() {
                match script_of_char(c) {
                    Some(Script::Latin) => latin += 1,
                    Some(Script::Cyrillic) => cyr += 1,
                    None => {}
                }
                match c {
                    'ы' | 'э' | 'ъ' | 'ё' => ru_only += 1,
                    'і' | 'ї' | 'є' | 'ґ' => uk_only += 1,
                    _ => {}
                }
            }
            words.push(word);
        }
    }
    let letters = latin + cyr;
    let none = |outcome| Detection {
        lang: None,
        letters,
        outcome,
    };
    if letters < min_letters.max(1) {
        return none(Outcome::FewLetters);
    }
    let script = if f64::from(latin) >= f64::from(letters) * SCRIPT_SHARE {
        Script::Latin
    } else if f64::from(cyr) >= f64::from(letters) * SCRIPT_SHARE {
        Script::Cyrillic
    } else {
        return none(Outcome::Mixed);
    };
    let cands: Vec<&String> = langs
        .iter()
        .filter(|l| script_of(l) == Some(script))
        .collect();
    let clear = |lang: &String| Detection {
        lang: Some(lang.clone()),
        letters,
        outcome: Outcome::Clear,
    };
    match cands.as_slice() {
        [] => none(Outcome::Foreign),
        [only] => clear(only),
        _ => {
            // Несколько языков одной письменности: характерные буквы (для русского и
            // украинского) и слова, которые есть в словаре только одного языка.
            let mut scores: Vec<(f64, &String)> = cands
                .iter()
                .map(|lang| {
                    let own = words
                        .iter()
                        .filter(|w| {
                            classifier.is_word(lang, w)
                                && !cands
                                    .iter()
                                    .any(|other| other != lang && classifier.is_word(other, w))
                        })
                        .count() as f64;
                    let marks = match lang.as_str() {
                        "ru" => f64::from(ru_only),
                        "uk" => f64::from(uk_only),
                        _ => 0.0,
                    };
                    (own + 2.0 * marks, *lang)
                })
                .collect();
            scores.sort_by(|a, b| b.0.total_cmp(&a.0));
            let (best, second) = (scores[0], scores[1]);
            if best.0 >= 3.0 && best.0 >= second.0 * 2.0 {
                clear(best.1)
            } else {
                none(Outcome::Mixed)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs() -> Vec<String> {
        ["en", "ru", "uk"].iter().map(|s| s.to_string()).collect()
    }

    fn lang_of(text: &str) -> Option<String> {
        detect(
            text.lines(),
            &langs(),
            &crate::classifier::tests::tiny(),
            40,
        )
        .lang
    }

    #[test]
    fn latin_text_is_english() {
        assert_eq!(
            lang_of("Hello, are we still meeting tomorrow at ten? Yes, see you then."),
            Some("en".into())
        );
    }

    #[test]
    fn distinctive_letters_split_russian_and_ukrainian() {
        assert_eq!(
            lang_of("Привет, это ты вчера звонил? Мы были на объекте, всё в порядке."),
            Some("ru".into())
        );
        assert_eq!(
            lang_of("Привіт, це ти вчора дзвонив? Ми були на об'єкті, усе гаразд, дякую."),
            Some("uk".into())
        );
    }

    #[test]
    fn short_text_gives_no_answer() {
        let d = detect(["Привет"], &langs(), &crate::classifier::tests::tiny(), 40);
        assert_eq!((d.lang, d.outcome), (None, Outcome::FewLetters));
    }

    #[test]
    fn half_and_half_is_mixed() {
        let d = detect(
            [
                "hello world this is a test message",
                "привет мир это проверка сообщения",
            ],
            &langs(),
            &crate::classifier::tests::tiny(),
            40,
        );
        assert_eq!((d.lang, d.outcome), (None, Outcome::Mixed));
    }

    #[test]
    fn script_without_user_language_is_foreign() {
        let only_en = vec!["en".to_string()];
        let d = detect(
            ["Привет, это ты вчера звонил? Мы были на объекте, всё в порядке."],
            &only_en,
            &crate::classifier::tests::tiny(),
            40,
        );
        assert_eq!((d.lang, d.outcome), (None, Outcome::Foreign));
    }
}
