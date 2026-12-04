//! Символьная триграммная модель правдоподобия слова (ADR-007, пункт «б»).

use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct NgramModel {
    tri: HashMap<[char; 3], f64>,
    ctx: HashMap<[char; 2], f64>,
    vocab: f64,
}

const PAD: char = '^';
const END: char = '$';
const K: f64 = 0.05;

fn padded(word: &str) -> Vec<char> {
    let mut v = vec![PAD, PAD];
    v.extend(word.chars());
    v.push(END);
    v
}

impl NgramModel {
    /// Обучение по словам с весами.
    pub fn train<'a>(words: impl IntoIterator<Item = (&'a str, f64)>) -> Self {
        let mut m = NgramModel::default();
        let mut alphabet = std::collections::HashSet::new();
        for (w, weight) in words {
            let p = padded(w);
            for c in &p {
                alphabet.insert(*c);
            }
            for t in p.windows(3) {
                *m.tri.entry([t[0], t[1], t[2]]).or_insert(0.0) += weight;
                *m.ctx.entry([t[0], t[1]]).or_insert(0.0) += weight;
            }
        }
        m.vocab = alphabet.len().max(1) as f64;
        m
    }

    /// Средний натуральный логарифм вероятности символа в слове (больше — правдоподобнее).
    pub fn score(&self, word: &str) -> f64 {
        let p = padded(word);
        let mut sum = 0.0;
        let mut n = 0.0;
        for t in p.windows(3) {
            let c3 = self.tri.get(&[t[0], t[1], t[2]]).copied().unwrap_or(0.0);
            let c2 = self.ctx.get(&[t[0], t[1]]).copied().unwrap_or(0.0);
            sum += ((c3 + K) / (c2 + K * self.vocab)).ln();
            n += 1.0;
        }
        sum / n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plausible_beats_implausible() {
        let words = ["привет", "приветствие", "первый", "пример", "правда"];
        let m = NgramModel::train(words.iter().map(|w| (*w, 1.0)));
        assert!(m.score("превет") > m.score("ъыьпр"));
    }
}
