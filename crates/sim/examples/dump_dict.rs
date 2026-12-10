//! Выгрузка встроенных словарей в TSV (для черновых замеров): cargo run --release -p ls-sim --example dump_dict -- <папка>
fn main() {
    let dir = std::env::args().nth(1).expect("папка");
    for l in ls_langdata::LANGS {
        let mut s = String::new();
        for (w, c) in ls_langdata::rows(l) {
            s.push_str(&format!("{w}\t{c}\n"));
        }
        std::fs::write(format!("{dir}/{l}.tsv"), s).unwrap();
    }
}
