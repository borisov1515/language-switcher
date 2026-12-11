//! Опечатки для замеров (`ls_sim::typos`): одна опечатка в каждом слове от четырёх букв.

use ls_sim::stream::typeable_message;
use ls_sim::typos::with_typos;

/// Расстояние Левенштейна с перестановкой соседних букв (одна опечатка — расстояние 1).
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

#[test]
fn every_word_of_four_letters_gets_exactly_one_typo() {
    for (msg, lang) in [
        ("привет, как твои дела сегодня", "ru"),
        ("сьогодні дуже гарна погода, правда", "uk"),
        ("hello there, what are you doing tonight", "en"),
        (
            "длинное сообщение с разными словами и знаками: вот так!",
            "ru",
        ),
    ] {
        for seed in 1..50u64 {
            let mut s = seed;
            let out = with_typos(msg, lang, &mut s);
            let (a, b): (Vec<&str>, Vec<&str>) = (
                msg.split_whitespace().collect(),
                out.split_whitespace().collect(),
            );
            assert_eq!(a.len(), b.len(), "{msg} -> {out}");
            for (x, y) in a.iter().zip(&b) {
                let letters = x.chars().filter(|c| c.is_alphabetic()).count();
                let want = usize::from(letters >= 4);
                assert_eq!(distance(x, y), want, "{x} -> {y} (зерно {seed})");
            }
            assert!(typeable_message(&out, lang), "не набирается: {out}");
        }
    }
}

#[test]
fn signs_stay_in_place() {
    let mut s = 7;
    let out = with_typos("Привет, Андрей! (спасибо)", "ru", &mut s);
    let toks: Vec<&str> = out.split_whitespace().collect();
    assert!(toks[0].ends_with(','), "{out}");
    assert!(toks[1].ends_with('!'), "{out}");
    assert!(toks[2].starts_with('(') && toks[2].ends_with(')'), "{out}");
}

#[test]
fn the_same_seed_gives_the_same_typos() {
    let (mut a, mut b, mut c) = (11, 11, 12);
    let msg = "сегодня хорошая погода для прогулки";
    assert_eq!(with_typos(msg, "ru", &mut a), with_typos(msg, "ru", &mut b));
    assert_ne!(
        with_typos(msg, "ru", &mut c),
        with_typos(msg, "ru", &mut { 11 })
    );
}

#[test]
fn latin_word_inside_russian_text_gets_a_latin_typo() {
    for seed in 1..30u64 {
        let mut s = seed;
        let out = with_typos("проверь userId в React", "ru", &mut s);
        let toks: Vec<&str> = out.split_whitespace().collect();
        assert!(toks[1].chars().all(|c| c.is_ascii_alphabetic()), "{out}");
        assert!(toks[3].chars().all(|c| c.is_ascii_alphabetic()), "{out}");
    }
}
