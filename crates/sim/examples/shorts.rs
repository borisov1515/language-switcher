//! Короткие слова словарей: shorts <язык> <длина> [сколько]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[2].parse().unwrap();
    let k: usize = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(400);
    let m = ls_langdata::model(&a[1]).unwrap();
    let total = m.total() as f64;
    let mut out = Vec::new();
    for (w, c) in ls_langdata::rows(&a[1]) {
        if w.chars().count() == n {
            out.push(format!("{w}:{:.0e}", *c as f64 / total));
        }
    }
    println!(
        "{} слов; {}",
        out.len(),
        out.iter().take(k).cloned().collect::<Vec<_>>().join(" ")
    );
}
