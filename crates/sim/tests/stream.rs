//! Набор «как в жизни» на сообщениях из `tests/corpora/chat` (см. `ls_sim::stream`): человек
//! пишет сообщения подряд в одно поле и раскладку сам не переключает. Пороги стоят чуть ниже
//! замера от 6 декабря 2026 (portal/testing.html); опускать их можно только вместе с
//! публикацией новых метрик.

use ls_sim::stream::*;
use std::sync::Arc;

fn messages(lang: &str) -> Vec<String> {
    let path = format!(
        "{}/../../tests/corpora/chat/{lang}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let all: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(normalize)
        .collect();
    for m in &all {
        assert!(typeable_message(m, lang), "не набирается с клавиатуры: {m}");
    }
    all
}

fn classifier() -> Arc<ls_sim::ls_core::classifier::Classifier> {
    Arc::new(ls_langdata::builtin_classifier())
}

struct Case {
    lang: &'static str,
    set: &'static [&'static str],
    start: &'static str,
    /// Слова в чужой раскладке: исправлено не меньше, %.
    fixed: f64,
    /// Из них слова в 1–3 буквы: исправлено не меньше, %.
    short: f64,
    /// Испорчено не больше, %.
    spoiled: f64,
}

const CASES: &[Case] = &[
    Case {
        lang: "ru",
        set: &["en", "ru"],
        start: "en",
        fixed: 96.5,
        short: 96.5,
        spoiled: 0.0,
    },
    Case {
        lang: "ru",
        set: &["en", "ru", "uk"],
        start: "en",
        fixed: 96.5,
        short: 96.5,
        spoiled: 0.0,
    },
    Case {
        lang: "ru",
        set: &["en", "uk", "ru"],
        start: "en",
        fixed: 95.5,
        short: 95.5,
        spoiled: 0.5,
    },
    Case {
        lang: "uk",
        set: &["en", "uk"],
        start: "en",
        fixed: 95.5,
        short: 97.5,
        spoiled: 0.0,
    },
    Case {
        lang: "uk",
        set: &["en", "uk", "ru"],
        start: "en",
        fixed: 97.0,
        short: 98.0,
        spoiled: 0.5,
    },
    Case {
        lang: "uk",
        set: &["en", "ru", "uk"],
        start: "en",
        fixed: 97.0,
        short: 98.0,
        spoiled: 0.5,
    },
    Case {
        lang: "en",
        set: &["en", "ru"],
        start: "ru",
        fixed: 98.5,
        // `of` и `us` в русской раскладке — это «ща» и «гы»: слова переписки остаются.
        short: 98.0,
        spoiled: 0.0,
    },
    Case {
        lang: "en",
        set: &["en", "uk"],
        start: "uk",
        fixed: 98.5,
        short: 98.5,
        spoiled: 0.0,
    },
    Case {
        lang: "en",
        set: &["en", "ru", "uk"],
        start: "ru",
        fixed: 98.5,
        short: 98.0,
        spoiled: 0.0,
    },
    Case {
        lang: "en",
        set: &["en", "ru", "uk"],
        start: "uk",
        fixed: 98.5,
        short: 98.5,
        spoiled: 0.0,
    },
    // RU и UA между собой: слова вроде «ты/ті» настоящие в обоих языках (FR-07).
    Case {
        lang: "ru",
        set: &["en", "ru", "uk"],
        start: "uk",
        fixed: 83.0,
        short: 80.0,
        spoiled: 0.0,
    },
    Case {
        lang: "uk",
        set: &["en", "uk", "ru"],
        start: "ru",
        fixed: 87.0,
        // «і» и «є» посреди фразы после слов, одинаковых в двух языках, остаются («ы», «э»).
        short: 85.5,
        spoiled: 1.0,
    },
];

#[test]
fn chat_messages_started_in_a_wrong_layout() {
    let c = classifier();
    let mut bad = Vec::new();
    for case in CASES {
        let msgs = messages(case.lang);
        let r = run(
            &c,
            &msgs,
            case.lang,
            case.set,
            case.start,
            Start::Force(case.start),
        );
        let wrong = r.sum(|k, _, _| k == Kind::Wrong);
        let short = r.sum(|k, l, _| k == Kind::Wrong && l <= 3);
        let right = r.sum(|k, _, _| k == Kind::Right);
        let name = format!("{} при {} ({})", case.lang, case.start, case.set.join("+"));
        if wrong.pct(wrong.ok) < case.fixed {
            bad.push(format!(
                "{name}: исправлено {:.1} % < {}",
                wrong.pct(wrong.ok),
                case.fixed
            ));
        }
        if short.pct(short.ok) < case.short {
            bad.push(format!(
                "{name}: короткие {:.1} % < {}",
                short.pct(short.ok),
                case.short
            ));
        }
        if wrong.pct(wrong.spoiled) > case.spoiled {
            bad.push(format!(
                "{name}: испорчено {:.2} %",
                wrong.pct(wrong.spoiled)
            ));
        }
        if right.spoiled > 0 {
            bad.push(format!(
                "{name}: испорчено слов в своей раскладке: {}",
                right.spoiled
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn chat_messages_in_a_row_with_latin_words_inside() {
    // Раскладка остаётся от прошлого сообщения: исправлять надо только латинские слова внутри
    // фразы и слова сразу после них.
    let c = classifier();
    for (lang, set) in [
        ("ru", &["en", "ru"][..]),
        ("ru", &["en", "ru", "uk"][..]),
        ("uk", &["en", "uk"][..]),
        ("uk", &["en", "uk", "ru"][..]),
        ("en", &["en", "ru", "uk"][..]),
    ] {
        let msgs = messages(lang);
        let r = run(&c, &msgs, lang, set, lang, Start::Carry);
        let right = r.sum(|k, _, _| k == Kind::Right);
        let wrong = r.sum(|k, _, _| k == Kind::Wrong);
        let ok = 100.0 * r.messages_ok as f64 / r.messages as f64;
        assert_eq!(right.spoiled, 0, "{lang} {set:?}: {:?}", r.bad);
        assert_eq!(wrong.spoiled, 0, "{lang} {set:?}: {:?}", r.bad);
        assert!(
            ok >= 97.0,
            "{lang} {set:?}: сообщений без ошибок {ok:.1} %: {:?}",
            r.bad
        );
        if lang != "en" {
            assert!(wrong.pct(wrong.ok) >= 91.0, "{lang} {set:?}: {:?}", r.bad);
        }
    }
}

#[test]
fn report_counts_words_retyped_again_after_an_early_fix() {
    // «привіт» латиницей при порядке en, ru, uk: по началу «прив» включается русская раскладка
    // (те же буквы, она первая по предпочтению), на разделителе слово перенабирается в
    // украинскую. «наверное» исправляется по началу один раз.
    let c = classifier();
    let set = &["en", "ru", "uk"][..];
    let twice = |lang: &str, word: &str| {
        let r = run(&c, &[word.to_string()], lang, set, "en", Start::Force("en"));
        let w = r.sum(|k, _, _| k == Kind::Wrong);
        (w.early, w.early_twice, w.ok)
    };
    assert_eq!(twice("uk", "привіт"), (1, 1, 1));
    assert_eq!(twice("ru", "наверное"), (1, 0, 1));
}
