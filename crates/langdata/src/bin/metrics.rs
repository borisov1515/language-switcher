//! Печатает метрики классификатора. Невиданные слова — каждое пятое по частоте.
//! Запуск: cargo run --release -p ls-langdata --bin metrics
//! Для опытов с порогами: LS_AMB, LS_GAP_CROSS, LS_GAP_SAME, LS_RATIO (только для исследования; значения по
//! умолчанию меняются в `Thresholds` вместе с публикацией метрик).
fn main() {
    let mut th = ls_core::classifier::Thresholds::default();
    let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok());
    if let Some(v) = env("LS_AMB") {
        th.ambiguity_ratio = v;
    }

    if let Some(v) = env("LS_RATIO") {
        th.ratio_cur_is_word = v;
    }
    if let Some(v) = env("LS_GAP_CROSS") {
        th.dict_gap_cross_script = v;
    }
    if let Some(v) = env("LS_GAP_SAME") {
        th.dict_gap_same_script = v;
    }
    let c = ls_langdata::classifier_with(|i| !ls_langdata::eval::is_unseen(i), th);
    print!("{}", ls_langdata::eval::report(&c));
}
