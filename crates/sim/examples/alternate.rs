//! Двуязычная переписка в одном окне (ADR-040): сообщения на двух языках чередуются блоками,
//! раскладку человек не переключает — каждое слово набирается клавишами своего языка, а включена
//! та раскладка, которую оставило предыдущее слово.
//!
//! alternate <язык A> <файл A> <язык B> <файл B> <раскладки через запятую> <блок> [сколько сообщений]
//! «Блок» — сколько сообщений подряд идёт на одном языке. Печатает строку Markdown на каждый
//! язык: сколько слов вышло бы не так без программы, сколько из них исправлено, сколько осталось,
//! сколько слов испорчено; отдельно — первое сообщение после смены языка.
//! LS_MISSES=N — показать N частых промахов.
use ls_sim::stream::*;
use ls_sim::Sim;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Default, Clone)]
struct Row {
    words: u32,
    wrong: u32,
    wrong_ok: u32,
    right_spoiled: u32,
    wrong_spoiled: u32,
    msgs: u32,
    msgs_ok: u32,
}

fn load(path: &str, lang: &str, max: usize) -> Vec<String> {
    let text = std::fs::read_to_string(path).expect("файл");
    let all: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(normalize)
        .filter(|l| {
            let n = l.split_whitespace().count();
            (1..=30).contains(&n) && typeable_message(l, lang)
        })
        .collect();
    let step = (all.len() / max.max(1)).max(1);
    all.into_iter().step_by(step).take(max).collect()
}

fn main() {
    ls_sim::check_armed(std::env::var("LS_CHECK").is_ok());
    let a: Vec<String> = std::env::args().collect();
    let block: usize = a[6].parse().expect("блок");
    let max: usize = a.get(7).and_then(|v| v.parse().ok()).unwrap_or(3000);
    let nmiss: usize = std::env::var("LS_MISSES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let langs = [a[1].as_str(), a[3].as_str()];
    let texts = [load(&a[2], langs[0], max), load(&a[4], langs[1], max)];
    let n = texts[0].len().min(texts[1].len()) / block * block;
    let c = Arc::new(ls_sim::measured_classifier());
    let mut s = Sim::new(c, langs[0]);
    s.ctl.config.layouts = a[5]
        .split(',')
        .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
        .collect();
    // (язык, первое ли сообщение блока) → счёт
    let mut rows: BTreeMap<(usize, bool), Row> = BTreeMap::new();
    let mut misses: BTreeMap<(String, String, String), u32> = BTreeMap::new();
    let mut order: Vec<(usize, usize, bool)> = Vec::new();
    for b in 0..n / block {
        for li in 0..2 {
            for k in 0..block {
                order.push((li, b * block + k, k == 0));
            }
        }
    }
    for (li, idx, first) in order {
        let lang = langs[li];
        let msg = &texts[li][idx];
        s.doc.clear();
        let toks: Vec<&str> = msg.split_whitespace().collect();
        let mut typed = Vec::new();
        let mut why = Vec::new();
        for (i, tok) in toks.iter().enumerate() {
            let meant = word_lang(tok, lang);
            typed.push(plain(tok, meant, &s.layout.0));
            s.type_as(tok, meant);
            s.type_as(if i + 1 == toks.len() { "\n" } else { " " }, meant);
            why.push(
                s.ctl
                    .diag()
                    .last()
                    .map(|r| format!("{:?}", r.reason))
                    .unwrap_or_default(),
            );
        }
        let got: Vec<&str> = s.doc.split_whitespace().collect();
        let aligned = got.len() == toks.len();
        let row = rows.entry((li, first)).or_default();
        let mut all_ok = aligned;
        for (i, tok) in toks.iter().enumerate() {
            let g = if aligned { got[i] } else { "" };
            let right = typed[i].as_deref() == Some(*tok);
            row.words += 1;
            if !right {
                row.wrong += 1;
            }
            if g == *tok {
                if !right {
                    row.wrong_ok += 1;
                }
            } else {
                all_ok = false;
                if right {
                    row.right_spoiled += 1;
                } else if typed[i].as_deref() != Some(g) {
                    row.wrong_spoiled += 1;
                }
                *misses
                    .entry((format!("{lang}: {tok}"), g.to_string(), why[i].clone()))
                    .or_insert(0) += 1;
            }
        }
        row.msgs += 1;
        row.msgs_ok += u32::from(all_ok);
    }
    println!("| язык | сообщение | сообщений | слов | вышло бы не так | исправлено, % | осталось, слов | испорчено верных, слов | сообщения без ошибок, % |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for ((li, first), r) in &rows {
        println!(
            "| {} | {} | {} | {} | {} | {:.1} | {} | {} | {:.1} |",
            langs[*li].to_uppercase(),
            if *first {
                "первое после смены языка"
            } else {
                "следующие"
            },
            r.msgs,
            r.words,
            r.wrong,
            100.0 * r.wrong_ok as f64 / r.wrong.max(1) as f64,
            r.wrong - r.wrong_ok,
            r.right_spoiled + r.wrong_spoiled,
            100.0 * r.msgs_ok as f64 / r.msgs.max(1) as f64,
        );
    }
    let mut v: Vec<_> = misses.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for ((want, got, why), n) in v.into_iter().take(nmiss) {
        println!("- `{want}` → `{got}` {why} ({n})");
    }
}
