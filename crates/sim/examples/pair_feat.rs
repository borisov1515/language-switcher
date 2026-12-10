//! Черновой замер пары RU/UK: признаки слова в своей и в соседней раскладке.
//! Запуск: cargo run --release -p ls-sim --example pair_feat -- <ru.txt> <uk.txt> > out.tsv
//! Строка: язык текста, слово, то же в соседней раскладке, частота своя, частота соседняя,
//! средняя оценка своя, соседняя, сумма логарифмов своя, соседняя.
use ls_sim::stream::{normalize, plain};
use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ru = ls_langdata::model("ru").unwrap();
    let uk = ls_langdata::model("uk").unwrap();
    for (lang, other, path) in [("ru", "uk", &args[0]), ("uk", "ru", &args[1])] {
        let (own, sib) = if lang == "ru" { (&ru, &uk) } else { (&uk, &ru) };
        let text = std::fs::read_to_string(path).unwrap();
        let mut counts: HashMap<String, u32> = HashMap::new();
        for line in text.lines() {
            for tok in normalize(line).split_whitespace() {
                let w = tok
                    .trim_matches(|c: char| !c.is_alphabetic())
                    .to_lowercase();
                if w.chars().count() < 2
                    || !w
                        .chars()
                        .all(|c| c.is_alphabetic() || c == '\'' || c == '-')
                    || w.chars().any(|c| c.is_ascii_alphabetic())
                {
                    continue;
                }
                *counts.entry(w).or_insert(0) += 1;
            }
        }
        for (w, n) in counts {
            let Some(o) = plain(&w, lang, other) else {
                continue;
            };
            let f = |m: &ls_core::classifier::LangModel, s: &str| m.lookup(s).unwrap_or(0.0);
            let lp = |m: &ls_core::classifier::LangModel, s: &str| {
                m.score(s) * (s.chars().count() as f64 + 1.0)
            };
            println!(
                "{lang}\t{w}\t{o}\t{n}\t{:e}\t{:e}\t{:.3}\t{:.3}\t{:.3}\t{:.3}",
                f(own, &w),
                f(sib, &o),
                own.score(&w),
                sib.score(&o),
                lp(own, &w),
                lp(sib, &o),
            );
        }
    }
}
