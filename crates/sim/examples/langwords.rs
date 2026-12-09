//! Собирает списки `ls_core::langdetect::own_words` из встроенных словарей (см.
//! `ls_sim::langeval::own_word_list`) и печатает файл `crates/core/src/langdetect/words.rs`.
//!
//! Запуск: cargo run --release -p ls-sim --example langwords > crates/core/src/langdetect/words.rs
//! После пересборки словарей списки нужно собрать заново: тест
//! `crates/sim/tests/langdetect.rs` сравнивает их со словарями.

use ls_sim::langeval::{own_word_list, OWN_RATIO, OWN_TOP};

fn main() {
    println!("//! Списки `own_words`. Файл собран командой");
    println!("//! `cargo run --release -p ls-sim --example langwords`; руками не править.");
    for (lang, name) in [("ru", "RU_OWN"), ("uk", "UK_OWN")] {
        println!("\n#[rustfmt::skip]");
        println!("pub(super) const {name}: &[&str] = &[");
        let list = own_word_list(lang, OWN_TOP, OWN_RATIO);
        for chunk in list.chunks(8) {
            let row: Vec<String> = chunk.iter().map(|w| format!("\"{w}\"")).collect();
            println!("    {},", row.join(", "));
        }
        println!("];");
    }
}
