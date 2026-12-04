//! Печатает метрики ядра в Markdown.
//!
//! Запуск: cargo run --release -p ls-sim --bin metrics [-- <папка с текстами>]
//! В папке с текстами — `ru.txt`, `uk.txt`, `en.txt` (обычный текст, по предложению в строке).
//! Тексты в репозиторий не входят; как их получить — portal/testing.html.
//! Для опытов с порогами: LS_AMB, LS_GAP_CROSS, LS_GAP_SAME, LS_RATIO, LS_SHORT (значения по
//! умолчанию меняются только в `Thresholds` вместе с публикацией метрик). LS_STEP=N — брать
//! каждое N-е слово словаря.

use ls_core::classifier::Thresholds;
use ls_sim::eval::*;
use std::sync::Arc;

fn thresholds() -> Thresholds {
    let mut th = Thresholds::default();
    let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok());
    if let Some(v) = env("LS_AMB") {
        th.ambiguity_ratio = v;
    }
    if let Some(v) = env("LS_GAP_CROSS") {
        th.dict_gap_cross_script = v;
    }
    if let Some(v) = env("LS_GAP_SAME") {
        th.dict_gap_same_script = v;
    }
    if let Some(v) = env("LS_RATIO") {
        th.ratio_cur_is_word = v;
    }
    if let Some(v) = env("LS_CAND_MIN") {
        th.cand_min_freq = v;
    }
    if let Some(v) = env("LS_GAP_FREE") {
        th.gap_free_freq = v;
    }
    if let Some(v) = env("LS_NG_LEN") {
        th.ngram_min_len = v as usize;
    }
    if let Some(v) = env("LS_NG_CAND") {
        th.ngram_cand_min = v;
    }
    if let Some(v) = env("LS_NG_CUR") {
        th.ngram_cur_max = v;
    }
    if let Some(v) = env("LS_NG_GAP") {
        th.ngram_gap = v;
    }
    if let Some(v) = env("LS_RATIO_SHORT") {
        th.ratio_short = v;
    }
    if let Some(v) = env("LS_SHORT") {
        th.short_min_freq = v;
    }
    th
}

fn main() {
    let step: usize = std::env::var("LS_STEP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let dir = std::env::args().nth(1);
    if std::env::var("LS_TEXT_ONLY").is_err() {
        dictionary_part(step);
    }
    if let Some(dir) = dir {
        text_part(&dir);
    }
}

fn dictionary_part(step: usize) {
    let held = Arc::new(ls_langdata::classifier_with(
        |i| !is_unseen(i),
        thresholds(),
    ));

    println!("### Слова словаря: слово языка A набрано при раскладке B\n");
    println!("| A → B | слов | текст верный, % | текст и раскладка, % | не тронуто, % | испорчено, % | слова вне словаря: текст верный, % |");
    println!("|---|---|---|---|---|---|---|");
    let mut reasons = Vec::new();
    for (a, b) in PAIRS {
        let t = layout_errors(&held, a, b, false, false, step);
        let fav = layout_errors(&held, a, b, false, true, step);
        let un = layout_errors(&held, a, b, true, false, step);
        println!(
            "| {a}→{b} | {} | {:.1} | {:.1} | {:.1} | {:.2} | {:.1} (из {}) |",
            t.total,
            100.0 * t.text_ok(),
            100.0 * fav.exact_rate(),
            t.pct(t.untouched),
            t.pct(t.wrong),
            100.0 * un.text_ok(),
            un.total
        );
        reasons.push(format!("- {a}→{b}: {:?}", t.reasons));
    }
    println!("\nПричины «не тронуто»:\n\n{}", reasons.join("\n"));

    println!("\n### Контроль: правильные слова в своей раскладке\n");
    println!("| язык | слова словаря | изменено | слова вне словаря | изменено |");
    println!("|---|---|---|---|---|");
    for l in ls_langdata::LANGS {
        let a = control(&held, l, false, step);
        let b = control(&held, l, true, step);
        println!("| {l} | {} | {} | {} | {} |", a.0, a.1, b.0, b.1);
    }
    let ex = exception_tokens();
    let (t, b) = untouched_in_en(&held, ex.iter().map(String::as_str));
    println!("\nИсключения (ссылки, почта, идентификаторы…): {t} токенов, изменено {b}.");
    let (t, b) = untouched_in_en(&held, TECH_WORDS.iter().copied());
    println!("Технические слова: {t} слов, изменено {b}.");
    let [same, diff] = ambiguous_ru_uk(&held, step);
    println!(
        "RU/UA при текущей EN. Одинаковые буквы: {} слов, текст исправлен у {}. Разные слова: {} слов, тронуто {}, из них верно {}.",
        same.0, same.1, diff.0, diff.2, diff.1
    );
}

fn text_part(dir: &str) {
    let mut full = ls_langdata::classifier_with(|_| true, thresholds());
    // LS_PREFER=0 — строгий FR-07: слова, подходящие и RU, и UA, не трогать (см. ADR-024).
    full.prefer_recent = std::env::var("LS_PREFER").map_or(true, |v| v != "0");
    let full = Arc::new(full);
    let read = |l: &str| std::fs::read_to_string(format!("{dir}/{l}.txt")).unwrap_or_default();
    println!("\n### Реальные тексты (полный словарь)\n");
    println!("| язык | токенов в своей раскладке | изменено | доля, % |");
    println!("|---|---|---|---|");
    for l in ls_langdata::LANGS {
        let (t, b) = text_control(&full, &read(l), l);
        println!(
            "| {l} | {t} | {b} | {:.3} |",
            100.0 * b as f64 / t.max(1) as f64
        );
    }
    if std::env::var("LS_DUMP").is_ok() {
        println!();
    }
    println!("\n| A → B | токенов | текст верный, % | текст и раскладка, % | не тронуто, % | испорчено, % |");
    println!("|---|---|---|---|---|---|");
    let mut reasons = Vec::new();
    for (a, b) in PAIRS {
        let text = read(a);
        let t = text_errors(&full, &text, a, b, false);
        let fav = text_errors(&full, &text, a, b, true);
        println!(
            "| {a}→{b} | {} | {:.1} | {:.1} | {:.1} | {:.2} |",
            t.total,
            100.0 * t.text_ok(),
            100.0 * fav.exact_rate(),
            t.pct(t.untouched),
            t.pct(t.wrong)
        );
        reasons.push(format!("- {a}→{b}: {:?}", t.reasons));
    }
    println!("\nПричины «не тронуто»:\n\n{}", reasons.join("\n"));
    // LS_DUMP=ru:en — самые частые пропуски для пары (разбор, не для портала).
    if let Ok(pair) = std::env::var("LS_DUMP") {
        if let Some((a, b)) = pair.split_once(':') {
            for (tok, why, n) in top_misses(&full, &read(a), a, b, 80) {
                println!("{n}\t{why}\t{tok}");
            }
        }
    }
}
