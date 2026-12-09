//! Признаки начала слова для правила «ясно по началу» (ADR-038):
//! feat <язык текущей раскладки> <текст в ней> <язык другой> <текст в ней>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (cur, cand) = (
        ls_langdata::model(&a[1]).unwrap(),
        ls_langdata::model(&a[3]).unwrap(),
    );
    let runs: Vec<&str> = a[2]
        .split(|c: char| !c.is_alphabetic())
        .filter(|r| !r.is_empty())
        .collect();
    let cur_logp: f64 = runs.iter().map(|r| cur.ngram().prefix_logp(r)).sum();
    let cand_logp = cand.ngram().prefix_logp(&a[4]);
    println!(
        "куски {:?}: известны {:?}, logp {:.2}, мин. вес {:?}; другая: logp {:.2}, мин. вес {:.0}, доля {:.2e}; перевес {:.2}",
        runs,
        runs.iter().map(|r| cur.has_prefix(r)).collect::<Vec<_>>(),
        cur_logp,
        runs.iter().map(|r| cur.ngram().prefix_min_weight(r)).collect::<Vec<_>>(),
        cand_logp,
        cand.ngram().prefix_min_weight(&a[4]),
        cand.prefix_mass(&a[4], 1.0),
        cand_logp - cur_logp
    );
}
