//! Слова словаря в одной опечатке от строки (ADR-044): near <язык> строка…
//! Печатает частоту самого частого соседа (`LangModel::nearest`) и до пяти соседей по убыванию
//! частоты, найденных полным перебором словаря (для проверки и разбора случаев).

/// Одна опечатка: пропуск, лишняя буква, замена или перестановка двух соседних букв.
fn one_typo(a: &[char], b: &[char]) -> bool {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > 1 || a == b {
        return false;
    }
    let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let s = a[p..]
        .iter()
        .rev()
        .zip(b[p..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (ra, rb) = (&a[p..n - s], &b[p..m - s]);
    match (ra.len(), rb.len()) {
        (1, 0) | (0, 1) | (1, 1) => true,
        (2, 2) => ra[0] == rb[1] && ra[1] == rb[0],
        _ => false,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = ls_langdata::model(&a[1]).expect("язык");
    let entries = m.entries();
    let total = m.total() as f64;
    for w in &a[2..] {
        let low: Vec<char> = w.to_lowercase().chars().collect();
        let mut near: Vec<(&str, u64)> = entries
            .iter()
            .filter(|(e, _)| one_typo(&low, &e.chars().collect::<Vec<_>>()))
            .map(|(e, c)| (e.as_str(), *c))
            .collect();
        near.sort_by_key(|x| std::cmp::Reverse(x.1));
        let list: Vec<String> = near
            .iter()
            .take(5)
            .map(|(e, c)| format!("{e} {:.1e}", *c as f64 / total))
            .collect();
        println!(
            "{w}: слово {:?}, сосед {:?}, всего соседей {}: {}",
            m.lookup(&w.to_lowercase()),
            m.nearest(&w.to_lowercase()),
            near.len(),
            list.join(", ")
        );
    }
}
