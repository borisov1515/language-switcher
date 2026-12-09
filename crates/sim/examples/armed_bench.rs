//! Сколько времени ядро тратит на список `armed` после каждой клавиши (он считается в потоке
//! контроллера между нажатиями): armed_bench <раскладка> <раскладки через запятую> слово…
use ls_sim::ls_core::types::LayoutId;
use ls_sim::Sim;
use std::sync::Arc;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = Arc::new(ls_langdata::builtin_classifier());
    let mut worst = (0u128, String::new());
    let (mut sum, mut n) = (0u128, 0u32);
    for word in &a[3..] {
        let mut s = Sim::new(c.clone(), &a[1]);
        s.ctl.config.layouts = a[2].split(',').map(|l| LayoutId(l.to_string())).collect();
        let mut typed = String::new();
        for ch in word.chars() {
            typed.push(ch);
            s.type_as(&ch.to_string(), &a[1]);
            let t = Instant::now();
            for _ in 0..100 {
                std::hint::black_box(s.ctl.armed(s.now, s.field.as_ref()));
            }
            let us = t.elapsed().as_micros() / 100;
            sum += us;
            n += 1;
            if us > worst.0 {
                worst = (us, typed.clone());
            }
        }
    }
    println!(
        "в среднем {} мкс, худшее {} мкс после «{}»",
        sum / u128::from(n.max(1)),
        worst.0,
        worst.1
    );
}
