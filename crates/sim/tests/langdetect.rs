//! Ворота определения языка видимого текста (функция 2, ADR-011; `ls_core::langdetect`) на
//! сообщениях из `tests/corpora/chat`. Пороги стоят чуть ниже замера от 9 декабря 2026
//! (`cargo run --release -p ls-sim --bin langdetect`); опускать их можно только вместе с
//! публикацией новых метрик. Неверных ответов на тексте одного языка быть не должно вовсе.
//!
//! Всё детерминировано: окна берутся подряд, порча текста — от генератора с заданным зерном.

use ls_sim::langeval::*;
use ls_sim::ls_core::classifier::Classifier;
use ls_sim::ls_core::langdetect::{detect, detect_screen, own_words, Options, Outcome};

const LANGS: [&str; 3] = ["en", "ru", "uk"];
const SEED: u64 = 20261209;
const ALL: usize = usize::MAX;

fn messages(lang: &str) -> Vec<String> {
    let dir = format!("{}/../../tests/corpora/chat", env!("CARGO_MANIFEST_DIR"));
    let all = load(&dir, lang);
    assert!(all.len() > 100, "{dir}/{lang}.txt: сообщений {}", all.len());
    all
}

fn classifier() -> Classifier {
    ls_langdata::builtin_classifier()
}

fn same(line: &str) -> String {
    line.to_string()
}

#[test]
fn one_language_is_named_and_never_wrong() {
    // (язык, букв в окне, порог букв, язык назван не меньше, %)
    const CASES: &[(&str, u32, u32, f64)] = &[
        ("en", 20, 20, 99.0),
        ("en", 40, 40, 99.0),
        ("en", 80, 40, 99.5),
        ("en", 200, 40, 99.5),
        ("ru", 20, 20, 91.0),
        ("ru", 40, 40, 97.5),
        ("ru", 80, 40, 99.5),
        ("ru", 200, 40, 99.5),
        ("uk", 20, 20, 94.0),
        ("uk", 40, 40, 97.5),
        ("uk", 80, 40, 99.5),
        ("uk", 200, 40, 99.5),
    ];
    let c = classifier();
    let mut bad = Vec::new();
    for (lang, target, min, answered) in CASES {
        let msgs = messages(lang);
        for options in [Options::text(*min), Options::ocr(*min)] {
            let t = single(&c, &msgs, lang, &LANGS, *target, &options, ALL, same);
            let name = format!(
                "{lang}, окно {target}, порог {min}, известных не меньше {} %",
                options.min_known_pct
            );
            if t.wrong > 0 {
                bad.push(format!("{name}: неверно {} — {:?}", t.wrong, t.samples));
            }
            if t.answered() < *answered {
                bad.push(format!("{name}: назван {:.1} % < {answered}", t.answered()));
            }
        }
    }
    // Два языка пользователя: решает одна письменность.
    for (lang, set) in [
        ("en", ["en", "ru"]),
        ("ru", ["en", "ru"]),
        ("uk", ["en", "uk"]),
    ] {
        let t = single(
            &c,
            &messages(lang),
            lang,
            &set,
            40,
            &Options::text(40),
            ALL,
            same,
        );
        if t.wrong > 0 || t.answered() < 98.5 {
            bad.push(format!("{lang} при {set:?}: {t:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn far_language_is_never_named() {
    let c = classifier();
    let texts: Vec<(&str, Vec<String>)> = LANGS.iter().map(|l| (*l, messages(l))).collect();
    let o = Options::text(40);
    let mut bad = Vec::new();
    for near in &texts {
        for far in texts.iter().filter(|f| f.0 != near.0) {
            // (ближних букв, дальних букв, ближний язык назван не меньше, %)
            for (n, f, named) in [
                (60, 40, 0.0),
                (130, 70, 0.0),
                (130, 270, 0.0),
                (260, 140, 99.0),
                (260, 600, 99.0),
            ] {
                let t = mixed(
                    &c,
                    (near.0, &near.1),
                    (far.0, &far.1),
                    &LANGS,
                    n,
                    f,
                    &o,
                    ALL,
                );
                let name = format!("{} ← {}, {n} + {f}", near.0, far.0);
                if t.far + t.other > 0 {
                    bad.push(format!("{name}: назван не ближний язык — {:?}", t.samples));
                }
                if t.near_pct() < named {
                    bad.push(format!(
                        "{name}: ближний назван {:.1} % < {named}",
                        t.near_pct()
                    ));
                }
            }
        }
    }
    // Двое пишут по-русски и по-украински через сообщение: язык почти никогда не называется.
    for (a, b) in [(1, 2), (2, 1)] {
        for (target, most) in [(100, 4.0), (300, 0.5)] {
            let t = interleaved(
                &c,
                (texts[a].0, &texts[a].1),
                (texts[b].0, &texts[b].1),
                &LANGS,
                target,
                &o,
                ALL,
            );
            let named = 100.0 - t.none_pct();
            if named > most {
                bad.push(format!(
                    "{} и {} через одно, окно {target}: назван {named:.1} % > {most}",
                    texts[a].0, texts[b].0
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn screen_text_with_recognition_errors() {
    // Распознаватель с кириллицей, но без украинского: (доля испорченных слов, букв в окне,
    // язык назван не меньше, %). Неверных ответов нет.
    const CASES: &[(f64, u32, f64)] = &[
        (0.3, 80, 94.0),
        (0.3, 200, 99.0),
        (0.4, 80, 90.0),
        (0.4, 200, 97.0),
    ];
    let c = classifier();
    let mut bad = Vec::new();
    for lang in ["ru", "uk"] {
        let msgs = messages(lang);
        for (share, target, answered) in CASES {
            let mut rng = Rng(SEED);
            let t = single(
                &c,
                &msgs,
                lang,
                &LANGS,
                *target,
                &Options::ocr(40),
                ALL,
                |l| degrade(l, &mut rng, *share),
            );
            let name = format!("{lang}, испорчено {share}, окно {target}");
            if t.wrong > 0 {
                bad.push(format!("{name}: неверно {} — {:?}", t.wrong, t.samples));
            }
            if t.answered() < *answered {
                bad.push(format!("{name}: назван {:.1} % < {answered}", t.answered()));
            }
        }
        // Распознаватель без кириллицы: латинский мусор не должен стать английским.
        // (букв в окне, язык назван не больше, %)
        for (target, most) in [(40, 2.0), (80, 6.0), (200, 1.0)] {
            let mut rng = Rng(SEED);
            let strict = single(
                &c,
                &msgs,
                "-",
                &LANGS,
                target,
                &Options::ocr(40),
                ALL,
                |l| junk_latin(l, &mut rng),
            );
            if strict.answered() > most {
                bad.push(format!(
                    "мусор из {lang}, окно {target}: назван {:.1} % > {most}",
                    strict.answered()
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Тексты сквозного теста чтения окон (`crates/platform-windows/tests/windows_context.rs`):
/// ответы на них меняться не должны.
#[test]
fn texts_of_the_windows_test_keep_their_answers() {
    const RU: [&str; 4] = [
        "Привет, это ты вчера звонил?",
        "Мы были на объекте, всё в порядке.",
        "Сегодня было очень много работы, поэтому вернулись поздно.",
        "Объясни, пожалуйста, ещё раз, где мы встречаемся.",
    ];
    const EN: [&str; 3] = [
        "Hello, are we still meeting tomorrow at ten?",
        "Yes, see you then. Please bring the documents.",
        "Great, thanks for the quick answer.",
    ];
    const DRAFT: &str = "Could you please send me the report before our meeting tomorrow";
    let c = classifier();
    let langs: Vec<String> = LANGS.iter().map(|s| s.to_string()).collect();
    for (lines, lang) in [(&RU[..], "ru"), (&EN[..], "en")] {
        let back: Vec<&str> = lines.iter().rev().copied().collect();
        for order in [lines, &back[..]] {
            for d in [
                detect(order.iter().copied(), &langs, &c, 40),
                detect_screen(order.iter().copied(), &langs, &c, 40),
            ] {
                assert_eq!(d.lang.as_deref(), Some(lang), "{order:?}");
                assert_eq!(d.outcome, Outcome::Clear);
                assert!(d.letters >= 60 && d.known_pct >= 90, "{d:?}");
            }
        }
    }
    assert_eq!(detect([DRAFT], &langs, &c, 20).lang.as_deref(), Some("en"));
    let few = detect(["Ок."], &langs, &c, 40);
    assert_eq!((few.lang, few.outcome), (None, Outcome::FewLetters));
}

/// Страница стенда `chat.html?stand=1-sr` (часть hidden): у последнего сообщения невидимая
/// английская подпись, сообщения показаны дважды. По тексту программы ответа нет, но основная
/// часть указывает на язык чата; по экрану (те же сообщения без подписи) язык назван, и это
/// тот же язык. Порядок строк — от ближайшей к полю.
#[test]
fn hidden_label_page_of_the_stand_is_mixed_and_leans_to_the_chat() {
    const LABEL: &str = "Message actions: copy text, retry, edit, give feedback, open menu";
    const RU: [&str; 3] = [
        "Привет! Завтра встречаемся в офисе, как договаривались?",
        "Да, я принесу документы и ноутбук, обсудим всё подробно.",
        "Отлично, тогда увидимся около десяти.",
    ];
    const UK: [&str; 3] = [
        "Привіт! Завтра зустрічаємося в офісі, як домовлялися?",
        "Так, я принесу документи й ноутбук, обговоримо все докладніше.",
        "Чудово, тоді побачимося близько десятої.",
    ];
    let c = classifier();
    let langs: Vec<String> = LANGS.iter().map(|s| s.to_string()).collect();
    for (chat, lang) in [(&RU, "ru"), (&UK, "uk")] {
        let shown: Vec<&str> = chat.iter().chain(chat.iter()).rev().copied().collect();
        // Подпись может оказаться и перед текстом последнего сообщения, и после него.
        for at in [0, 1] {
            let mut given = shown.clone();
            given.insert(at, LABEL);
            let d = detect(given.iter().copied(), &langs, &c, 40);
            assert_eq!((d.lang.as_deref(), d.outcome), (None, Outcome::Mixed));
            assert_eq!(d.leaning.as_deref(), Some(lang), "{given:?}");
        }
        let screen = detect_screen(shown.iter().copied(), &langs, &c, 40);
        assert_eq!(screen.lang.as_deref(), Some(lang));
    }
}

/// Списки `own_words` собраны из словарей: после пересборки словарей их нужно собрать заново
/// (`cargo run --release -p ls-sim --example langwords`).
#[test]
fn own_word_lists_follow_the_dictionaries() {
    let c = classifier();
    for (lang, other) in [("ru", "uk"), ("uk", "ru")] {
        let list = own_words(lang);
        assert_eq!(
            list,
            own_word_list(lang, OWN_TOP, OWN_RATIO),
            "{lang}: список устарел"
        );
        for w in list.iter().filter(|w| w.chars().count() >= 2) {
            assert!(c.is_word(lang, w), "{lang}: «{w}» нет в словаре");
        }
        // В сообщениях другого языка слов списка нет.
        let hits: Vec<String> = messages(other)
            .iter()
            .flat_map(|m| {
                m.split(|ch: char| !ch.is_alphabetic())
                    .map(str::to_lowercase)
                    .collect::<Vec<_>>()
            })
            .filter(|w| list.binary_search(&w.as_str()).is_ok())
            .collect();
        assert!(
            hits.is_empty(),
            "слова списка {lang} в тексте {other}: {hits:?}"
        );
    }
}
