//! Сколько слов текста правила невозможных сочетаний (ADR-040) считают невозможными в своём
//! же языке: каждое такое слово — ошибка правил.
//! spell_own <язык> <файл>
use ls_sim::ls_core::spelling::impossible;
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[2]).expect("файл");
    let (mut all, mut bad) = (0usize, BTreeMap::<String, usize>::new());
    for tok in text.split_whitespace() {
        let w = tok
            .trim_matches(|c: char| !c.is_alphabetic())
            .to_lowercase();
        // Только слова своей письменности: латиница и цифры правилам не предъявляются.
        if w.is_empty()
            || !w
                .chars()
                .all(|c| matches!(c, 'а'..='я' | 'ё' | 'і' | 'ї' | 'є' | 'ґ' | '\'' | '-'))
        {
            continue;
        }
        all += 1;
        if impossible(&a[1], &w) {
            *bad.entry(w).or_default() += 1;
        }
    }
    let n: usize = bad.values().sum();
    println!(
        "{}: слов {all}, невозможных {n} ({} разных)",
        a[1],
        bad.len()
    );
    let mut top: Vec<_> = bad.into_iter().collect();
    top.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (w, c) in top.iter().take(40) {
        println!("  {c} {w}");
    }
}
