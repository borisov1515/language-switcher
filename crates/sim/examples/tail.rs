//! Продолжение слова после Backspace на большом тексте.
//! tail <язык текста> <раскладки через запятую> <файл> [сколько слов]
//! Слово набирается в своей раскладке двумя способами:
//! «дописал»: начало слова, пробел, Backspace, окончание (1–3 буквы), пробел;
//! «переписал»: слово, пробел, Backspace столько раз, чтобы стереть пробел и окончание,
//! окончание заново, пробел.
//! В поле должно остаться слово как задумано; всё остальное — испорчено (печатается).
//! `LS_FROM=<раскладка>`: набор начинается в этой (чужой) раскладке; печатается, сколько слов
//! в итоге вышло как задумано.
use ls_sim::stream::*;
use ls_sim::Sim;
use std::collections::BTreeMap;
use std::sync::Arc;
fn main() {
    ls_sim::check_armed(std::env::var("LS_CHECK").is_ok());
    let a: Vec<String> = std::env::args().collect();
    let max: usize = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let text = std::fs::read_to_string(&a[3]).expect("файл");
    let mut words: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(normalize)
        .filter(|l| typeable_message(l, &a[1]))
        .flat_map(|l| l.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|w| {
            w.chars().count() >= 4
                && w.chars().all(char::is_alphabetic)
                && word_lang(w, &a[1]) == a[1]
        })
        .collect();
    let step = (words.len() / max.max(1)).max(1);
    words = words.into_iter().step_by(step).take(max).collect();
    let c = Arc::new(ls_sim::measured_classifier());
    let new = || {
        let mut s = Sim::new(c.clone(), &a[1]);
        s.ctl.config.layouts = a[2]
            .split(',')
            .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
            .collect();
        s
    };
    if let Ok(from) = std::env::var("LS_FROM") {
        let (mut total, mut good) = (0u32, 0u32);
        for w in &words {
            let ch: Vec<char> = w.chars().collect();
            for k in 1..=3.min(ch.len() - 2) {
                let head: String = ch[..ch.len() - k].iter().collect();
                let tail: String = ch[ch.len() - k..].iter().collect();
                let mut s = new();
                s.force_layout(&from);
                s.type_as(&format!("{head} "), &a[1]);
                s.backspace();
                s.type_as(&format!("{tail} "), &a[1]);
                total += 1;
                good += u32::from(s.doc == format!("{w} "));
            }
        }
        println!(
            "{} в раскладке {from} ({}), дописал: случаев {total}, вышло как задумано {good} ({:.1} %)",
            a[1],
            a[2],
            100.0 * f64::from(good) / f64::from(total.max(1))
        );
        return;
    }
    for mode in ["дописал", "переписал"] {
        let (mut total, mut bad) = (0u32, 0u32);
        let mut seen: BTreeMap<(String, String), u32> = BTreeMap::new();
        for w in &words {
            let ch: Vec<char> = w.chars().collect();
            for k in 1..=3.min(ch.len() - 2) {
                let head: String = ch[..ch.len() - k].iter().collect();
                let tail: String = ch[ch.len() - k..].iter().collect();
                let mut s = new();
                if mode == "дописал" {
                    s.type_as(&format!("{head} "), &a[1]);
                    if s.doc != format!("{head} ") || s.layout.0 != a[1] {
                        continue; // начало само тронуто: другой случай
                    }
                    s.backspace();
                } else {
                    s.type_as(&format!("{w} "), &a[1]);
                    if s.doc != format!("{w} ") || s.layout.0 != a[1] {
                        continue;
                    }
                    for _ in 0..=k {
                        s.backspace();
                    }
                }
                s.type_as(&format!("{tail} "), &a[1]);
                total += 1;
                if s.doc != format!("{w} ") {
                    bad += 1;
                    *seen.entry((w.clone(), s.doc.clone())).or_default() += 1;
                }
            }
        }
        println!(
            "{} ({}), {mode}: случаев {total}, испорчено {bad} ({:.2} %)",
            a[1],
            a[2],
            100.0 * f64::from(bad) / f64::from(total.max(1))
        );
        let mut top: Vec<_> = seen.into_iter().collect();
        top.sort_by_key(|x| std::cmp::Reverse(x.1));
        for ((want, got), n) in top.iter().take(25) {
            println!("  {want} -> {got} ({n})");
        }
    }
}
