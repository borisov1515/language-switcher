//! Выгрузка сообщений для прогона «как в жизни» на настоящей Windows (тестовая ВМ, уровень L2).
//! Для каждого сообщения печатает строку JSON: задуманный текст, клавиши (скан-код набора 1 и
//! Shift) и то, что получилось в симуляторе. Скрипт в ВМ нажимает эти клавиши настоящей
//! клавиатурой и сравнивает поле с задуманным текстом и с симулятором.
//!
//! export_stream <файл> <язык текста> <раскладка в начале> <раскладки через запятую> [сколько] [шаг] [программа] [strict]
//!
//! «Программа» — имя файла без «.exe» (по умолчанию notepad). Слово `strict` после неё:
//! считать программу внесённой в список со строгим порогом (`Config::strict_apps`).
//!
//! Каждое сообщение начинается с раскладки «в начале» и заканчивается пробелом. Сообщения идут
//! подряд в одном окне, как в `ls_sim::stream::run` с `Start::Force`.

use ls_sim::ls_core::layouts::{scan, BuiltinLayouts};
use ls_sim::ls_core::types::LayoutId;
use ls_sim::stream::{normalize, typeable_message, word_lang};
use ls_sim::Sim;
use std::sync::Arc;

fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 5 {
        eprintln!(
            "export_stream <файл> <язык текста> <раскладка в начале> <раскладки> [сколько] [шаг] [программа]"
        );
        std::process::exit(2);
    }
    let (lang, start) = (a[2].as_str(), a[3].as_str());
    let max: usize = a.get(5).and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let step: usize = a.get(6).and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
    let text = std::fs::read_to_string(&a[1]).expect("файл с текстом");
    let c = Arc::new(ls_langdata::builtin_classifier());
    let mut s = Sim::new(c, start);
    s.ctl.config.layouts = a[4].split(',').map(|l| LayoutId(l.to_string())).collect();
    if let Some(app) = a.get(7) {
        s.change_field(app);
        if a.get(8).is_some_and(|x| x == "strict") {
            s.ctl.config.strict_apps = vec![app.clone()];
        }
    }
    let messages = text
        .lines()
        .map(normalize)
        // Строки с «#» в файлах корпусов — комментарии, а не сообщения.
        .filter(|m| {
            let t = m.trim();
            !t.is_empty() && !t.starts_with('#') && typeable_message(m, lang)
        })
        .step_by(step)
        .take(max);
    for (n, msg) in messages.enumerate() {
        if s.layout.0 != start {
            s.force_layout(start);
        }
        s.doc.clear();
        let mut keys = Vec::new();
        let mut meant_text = String::new();
        for tok in msg.split_whitespace() {
            let meant = word_lang(tok, lang);
            for ch in tok.chars() {
                let (pos, mods) = BuiltinLayouts::reverse(&LayoutId(meant.to_string()), ch)
                    .expect("сообщение проверено typeable_message");
                keys.push(format!("[{},{}]", pos.scan, u8::from(mods.shift)));
            }
            keys.push(format!("[{},0]", scan::SPACE));
            s.type_as(tok, meant);
            s.type_as(" ", meant);
            meant_text.push_str(tok);
            meant_text.push(' ');
        }
        println!(
            "{{\"n\":{n},\"lang\":{},\"start\":{},\"text\":{},\"sim\":{},\"keys\":[{}]}}",
            json(lang),
            json(start),
            json(&meant_text),
            json(&s.doc),
            keys.join(",")
        );
    }
}
