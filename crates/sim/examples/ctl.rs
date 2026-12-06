//! Слова словаря, которые меняются в своей раскладке: ctl <язык> [шаг]
use ls_sim::eval::*;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let step: usize = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(8);
    let c = Arc::new(ls_langdata::classifier_with(
        |i| !is_unseen(i),
        Default::default(),
    ));
    let l = a[1].as_str();
    for (i, (w, n)) in ls_langdata::rows(l).iter().enumerate() {
        if is_unseen(i) || (i / 5) % step != 0 || !typeable(w, l) {
            continue;
        }
        let mut s = ls_sim::Sim::new(c.clone(), l);
        s.type_as(w, l);
        s.type_as(" ", l);
        if s.doc.trim_end() != w {
            print!("{w}({n})→{}; ", s.doc.trim_end());
        }
    }
    println!();
}
