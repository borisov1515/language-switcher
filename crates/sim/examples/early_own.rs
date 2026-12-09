//! Исправление по началу слова (ADR-038) на большом тексте.
//! early_own <язык текста> <раскладки через запятую> <своя раскладка> <чужая раскладка или -> <файл> [сколько сообщений]
//! «Своя раскладка»: каждое сообщение начинается в ней, и слова, которые в ней выходят как
//! задумано, трогать нельзя: каждое тронутое по началу — ложное срабатывание (печатаются).
//! Обычно это язык текста; для русского текста при украинской раскладке — `uk`.
//! «Чужая раскладка»: тот же текст, каждое сообщение начинается в ней; печатается, сколько слов
//! от 4 букв исправлено до разделителя.
//! `LS_WORDS=1`: каждое слово — отдельное сообщение, то есть каждое слово набирается в
//! заданной раскладке (иначе после первого исправленного слова сообщение идёт в верной).
use ls_sim::stream::*;
use std::sync::Arc;
fn main() {
    // Сверка списка `armed` на каждой клавише нужна тестам, а не замеру (LS_CHECK=1 включает).
    ls_sim::check_armed(std::env::var("LS_CHECK").is_ok());
    let a: Vec<String> = std::env::args().collect();
    let max: usize = a.get(6).and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let text = std::fs::read_to_string(&a[5]).expect("файл");
    let all: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(normalize)
        .filter(|l| typeable_message(l, &a[1]))
        .collect();
    let step = (all.len() / max.max(1)).max(1);
    let mut msgs: Vec<String> = all.into_iter().step_by(step).take(max).collect();
    if std::env::var("LS_WORDS").is_ok() {
        msgs = msgs
            .iter()
            .flat_map(|m| m.split_whitespace())
            .map(str::to_string)
            .collect();
    }
    let set: Vec<&str> = a[2].split(',').collect();
    let c = Arc::new(ls_langdata::builtin_classifier());
    let start = if a[3] == a[1] {
        Start::Carry
    } else {
        Start::Force(&a[3])
    };
    let own = run(&c, &msgs, &a[1], &set, &a[3], start);
    let right = own.sum(|k, _, _| k == Kind::Right);
    println!(
        "{} в раскладке {} ({}): слов, которые выходят как задумано, {}; тронуто по началу {}; испорчено {}",
        a[1], a[3], a[2], right.total, right.early, right.spoiled
    );
    for ((want, got), n) in &own.touched {
        println!("  {want} -> {got} ({n})");
    }
    let wrong = own.sum(|k, _, _| k == Kind::Wrong);
    if wrong.early > 0 {
        println!(
            "  слов, которые в этой раскладке выходят не так: {}, исправлено по началу {}, из них в поле не то {}, перенабрано ещё раз на разделителе {}",
            wrong.total,
            wrong.early,
            wrong.early - wrong.early_ok,
            wrong.early_twice
        );
        for ((want, got), n) in &own.early_bad {
            println!("  {want} -> {got} ({n})");
        }
    }
    if a[4] != "-" {
        let other = run(&c, &msgs, &a[1], &set, &a[4], Start::Force(&a[4]));
        let long = other.sum(|k, l, _| k == Kind::Wrong && l >= 4);
        let wrong = other.sum(|k, _, _| k == Kind::Wrong);
        println!(
            "{} в раскладке {} ({}): слов от 4 букв {}, до разделителя {:.1} %, исправлено {:.1} %; всех слов {}, исправлено {:.1} %, испорчено {:.2} %, исправлено по началу и в поле не то {}; исправлено по началу {}, из них перенабрано ещё раз на разделителе {}",
            a[1], a[4], a[2], long.total, long.pct(long.early), long.pct(long.ok), wrong.total, wrong.pct(wrong.ok), wrong.pct(wrong.spoiled), wrong.early - wrong.early_ok, wrong.early, wrong.early_twice
        );
        for ((want, got), n) in &other.early_bad {
            println!("  {want} -> {got} ({n})");
        }
    }
}
