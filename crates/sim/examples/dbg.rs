//! Разбор одного слова: dbg <задуманная раскладка> <включённая раскладка> слово…
use ls_sim::Sim;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (meant, cur) = (&a[1], &a[2]);
    let c = Arc::new(ls_langdata::builtin_classifier());
    for w in &a[3..] {
        let mut s = Sim::new(c.clone(), cur);
        s.type_as(w, meant);
        s.type_as(" ", meant);
        println!(
            "{w} -> {:?} раскладка={} причина={:?}",
            s.doc,
            s.layout.0,
            s.ctl.diag().last().map(|r| r.reason)
        );
        for l in ls_langdata::LANGS {
            let m = ls_langdata::model(l).unwrap();
            let mut p = Sim::new(Arc::new(Default::default()), l);
            p.type_as(w, meant);
            let t = p.doc.to_lowercase();
            println!(
                "   {l}: {t:?} частота={:?} n-граммы={:.2}",
                m.lookup(&t),
                m.score(&t)
            );
        }
    }
}
