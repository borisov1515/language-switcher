//! Сленг и опечатки в наборе «как в жизни» (см. `ls_sim::stream`, `ls_sim::typos`,
//! portal/testing.html#slang). Сообщения со сленгом — `tests/corpora/slang`, опечатки ставятся
//! в сообщения `tests/corpora/chat`. Пороги стоят чуть ниже замера от 10 декабря 2026; опускать
//! их можно только вместе с публикацией новых метрик.

use ls_sim::stream::*;
use ls_sim::typos::with_typos;
use std::sync::Arc;

fn messages(dir: &str, lang: &str) -> Vec<String> {
    let path = format!(
        "{}/../../tests/corpora/{dir}/{lang}.txt",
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
    /// Раскладка, которая включается перед каждым сообщением; `None` — сообщения идут подряд.
    start: Option<&'static str>,
    /// Сленг: слов в чужой раскладке исправлено не меньше, %.
    slang_fixed: f64,
    /// Сленг: слов, вместо которых в поле не то, что набрано, и не то, что задумано, не больше.
    slang_spoiled: u32,
    /// Опечатки, слова от 4 букв в чужой раскладке: исправлено не меньше, %.
    typo_fixed: f64,
    /// Опечатки, слова от 4 букв: испорчено не больше.
    typo_spoiled: u32,
}

const fn case(
    lang: &'static str,
    set: &'static [&'static str],
    start: Option<&'static str>,
    slang: (f64, u32),
    typo: (f64, u32),
) -> Case {
    Case {
        lang,
        set,
        start,
        slang_fixed: slang.0,
        slang_spoiled: slang.1,
        typo_fixed: typo.0,
        typo_spoiled: typo.1,
    }
}

/// Замер от 10 декабря 2026, со списками слов переписки (`ls_core::slang`). Где слов в чужой
/// раскладке мало (сообщения подряд: 25–27 слов, у английского одно), порог стоит ниже замера
/// на два слова. Известные испорченные слова: `wfh` → «цар», `vs` → «мы» (сленг); «офсе» →
/// `jact`, «офсі» → `jacs`, «бууд» → `,eel`, «дуеж» → `let;` (опечатки).
const CASES: &[Case] = &[
    case("en", &["en", "ru"], Some("ru"), (78.0, 0), (37.0, 0)),
    case("en", &["en", "ru"], None, (0.0, 1), (0.0, 0)),
    case("en", &["en", "ru", "uk"], Some("ru"), (78.0, 0), (35.0, 0)),
    case("en", &["en", "ru", "uk"], Some("uk"), (78.0, 1), (35.0, 0)),
    case("en", &["en", "ru", "uk"], None, (0.0, 1), (0.0, 0)),
    case("ru", &["en", "ru"], Some("en"), (88.0, 0), (42.0, 1)),
    case("ru", &["en", "ru"], None, (88.0, 0), (45.0, 1)),
    case("ru", &["en", "ru", "uk"], Some("en"), (88.0, 0), (42.0, 0)),
    case("ru", &["en", "ru", "uk"], Some("uk"), (85.0, 0), (27.0, 0)),
    case("ru", &["en", "ru", "uk"], None, (84.0, 0), (44.0, 0)),
    case("uk", &["en", "uk"], Some("en"), (91.0, 0), (33.0, 1)),
    case("uk", &["en", "uk"], None, (81.0, 0), (22.0, 3)),
    case("uk", &["en", "ru", "uk"], Some("en"), (91.0, 0), (35.0, 1)),
    case("uk", &["en", "ru", "uk"], Some("ru"), (83.0, 0), (13.0, 3)),
    case("uk", &["en", "ru", "uk"], None, (72.0, 0), (22.0, 3)),
];

fn run_case(
    c: &Arc<ls_sim::ls_core::classifier::Classifier>,
    case: &Case,
    msgs: &[String],
) -> Report {
    match case.start {
        Some(l) => run(c, msgs, case.lang, case.set, l, Start::Force(l)),
        None => run(c, msgs, case.lang, case.set, case.lang, Start::Carry),
    }
}

#[test]
fn slang_messages_are_fixed_and_not_spoiled() {
    let c = classifier();
    for case in CASES {
        let r = run_case(&c, case, &messages("slang", case.lang));
        let wrong = r.sum(|k, _, _| k == Kind::Wrong);
        let spoiled: u32 = r.spoiled.values().sum();
        let name = format!("{} {:?} {:?}", case.lang, case.set, case.start);
        assert!(
            wrong.pct(wrong.ok) >= case.slang_fixed,
            "{name}: исправлено {:.1} % из {}",
            wrong.pct(wrong.ok),
            wrong.total
        );
        assert!(
            spoiled <= case.slang_spoiled,
            "{name}: испорчено {:?}",
            r.spoiled
        );
    }
}

#[test]
fn words_with_typos_are_fixed_and_not_spoiled() {
    let c = classifier();
    for case in CASES {
        let mut seed = 1;
        let msgs: Vec<String> = messages("chat", case.lang)
            .iter()
            .map(|m| with_typos(m, case.lang, &mut seed))
            .collect();
        let r = run_case(&c, case, &msgs);
        let wrong = r.sum(|k, l, _| k == Kind::Wrong && l >= 4);
        let long = r.sum(|_, l, _| l >= 4);
        let name = format!("{} {:?} {:?}", case.lang, case.set, case.start);
        assert!(
            wrong.pct(wrong.ok) >= case.typo_fixed,
            "{name}: исправлено {:.1} % из {}",
            wrong.pct(wrong.ok),
            wrong.total
        );
        assert!(
            long.spoiled <= case.typo_spoiled,
            "{name}: испорчено {:?}",
            r.spoiled
        );
    }
}

#[test]
fn report_lists_every_spoiled_word() {
    // Список испорченного сходится со счётчиками: на нём стоят проверки выше.
    let c = classifier();
    let mut seed = 1;
    let msgs: Vec<String> = messages("chat", "uk")
        .iter()
        .map(|m| with_typos(m, "uk", &mut seed))
        .collect();
    let r = run(&c, &msgs, "uk", &["en", "uk"], "uk", Start::Carry);
    let all = r.sum(|_, _, _| true);
    assert!(all.spoiled > 0, "в этом наборе известны испорченные слова");
    assert_eq!(r.spoiled.values().sum::<u32>(), all.spoiled);
    assert!(r.spoiled.keys().all(|k| r.misses.contains_key(k)));
}
