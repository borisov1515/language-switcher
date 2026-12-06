//! Набрать сообщение «как в жизни» и показать, что получилось:
//! say <язык текста> <раскладка в начале> <раскладки через запятую> сообщение…
use ls_sim::stream::{word_lang, normalize};
use ls_sim::Sim;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = Arc::new(ls_langdata::builtin_classifier());
    for msg in &a[4..] {
        let mut s = Sim::new(c.clone(), &a[2]);
        s.ctl.config.layouts = a[3]
            .split(',')
            .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
            .collect();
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
