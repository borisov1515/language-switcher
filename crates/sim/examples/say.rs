//! Набрать сообщение «как в жизни» и показать, что получилось:
//! say <язык текста> <раскладка в начале> <раскладки через запятую> сообщение…
//! LS_ONE=1 — сообщения подряд в одно поле, перед каждым включается начальная раскладка.
use ls_sim::stream::{normalize, word_lang};
use ls_sim::Sim;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = Arc::new(ls_langdata::builtin_classifier());
    let one = std::env::var("LS_ONE").is_ok();
    let new = || {
        let mut s = Sim::new(c.clone(), &a[2]);
        s.ctl.config.layouts = a[3]
            .split(',')
            .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
            .collect();
        s
    };
    let mut s = new();
    for msg in &a[4..] {
        if one {
            if s.layout.0 != a[2] {
                s.force_layout(&a[2]);
            }
            s.doc.clear();
        } else {
            s = new();
        }
        let msg = normalize(msg);
        let toks: Vec<&str> = msg.split_whitespace().collect();
        let mut why = Vec::new();
        for (i, t) in toks.iter().enumerate() {
            let meant = word_lang(t, &a[1]);
            s.type_as(t, meant);
            s.type_as(if i + 1 == toks.len() { "\n" } else { " " }, meant);
            why.push(format!("{:?}", s.ctl.diag().last().map(|r| r.reason)));
        }
        println!("{msg:?} -> {:?} [{}] {}", s.doc, s.layout.0, why.join(", "));
    }
}
