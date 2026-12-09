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

    /// Двоичный вид: «LSNG1», число триграмм (u32 LE), затем по записи: три символа (u32 LE) и вес (f32 LE).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut items: Vec<(&[char; 3], &f64)> = self.tri.iter().collect();
        items.sort_by_key(|(k, _)| **k);
        let mut out = Vec::with_capacity(9 + items.len() * 16);
        out.extend_from_slice(b"LSNG1");
        out.extend_from_slice(&(items.len() as u32).to_le_bytes());
        for (k, w) in items {
            for c in k {
                out.extend_from_slice(&(*c as u32).to_le_bytes());
            }
            out.extend_from_slice(&(*w as f32).to_le_bytes());
        }
        out
    }

    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let body = data.strip_prefix(b"LSNG1")?;
        let n = u32::from_le_bytes(body.get(..4)?.try_into().ok()?) as usize;
        let body = &body[4..];
        let (records, rest) = body.as_chunks::<16>();
        if records.len() != n || !rest.is_empty() {
            return None;
        }
        let mut m = NgramModel::default();
        let mut alphabet = std::collections::HashSet::new();
        for rec in records {
            let word = |i: usize| [rec[i], rec[i + 1], rec[i + 2], rec[i + 3]];
            let mut k = [PAD; 3];
            for (i, c) in k.iter_mut().enumerate() {
                *c = char::from_u32(u32::from_le_bytes(word(i * 4)))?;
                alphabet.insert(*c);
            }
            let w = f32::from_le_bytes(word(12)) as f64;
            m.tri.insert(k, w);
            *m.ctx.entry([k[0], k[1]]).or_insert(0.0) += w;
        }
        m.vocab = alphabet.len().max(1) as f64;
        Some(m)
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

    /// Сумма логарифмов вероятностей символов начала слова: как `score`, но без признака конца
    /// слова и без деления на длину (ADR-038). Нужна разность таких сумм для двух раскладок.
    pub fn prefix_logp(&self, prefix: &str) -> f64 {
        let mut ctx = [PAD, PAD];
        let mut sum = 0.0;
        for c in prefix.chars() {
            let c3 = self.tri.get(&[ctx[0], ctx[1], c]).copied().unwrap_or(0.0);
            let c2 = self.ctx.get(&ctx).copied().unwrap_or(0.0);
            sum += ((c3 + K) / (c2 + K * self.vocab)).ln();
            ctx = [ctx[1], c];
        }
        sum
    }

    /// Вес самого редкого сочетания трёх символов в начале слова (с учётом начала слова).
    /// Ноль — такого сочетания нет ни в одном слове, на котором обучена модель.
    pub fn prefix_min_weight(&self, prefix: &str) -> f64 {
        let mut ctx = [PAD, PAD];
        let mut min = f64::INFINITY;
        for c in prefix.chars() {
            min = min.min(self.tri.get(&[ctx[0], ctx[1], c]).copied().unwrap_or(0.0));
            ctx = [ctx[1], c];
        }
        min
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_logp_prefers_a_start_seen_in_words() {
        let words = ["привет", "приветствие", "первый", "пример", "правда"];
        let m = NgramModel::train(words.iter().map(|w| (*w, 1.0)));
        assert!(m.prefix_logp("прив") > m.prefix_logp("пвир"));
        // Конец слова не учитывается: начало настоящего слова не хуже целого слова.
        assert!(m.prefix_logp("прив") > m.prefix_logp("привет"));
    }

    #[test]
    fn prefix_min_weight_is_zero_for_an_unseen_combination() {
        let words = ["привет", "пример"];
        let m = NgramModel::train(words.iter().map(|w| (*w, 2.0)));
        assert_eq!(m.prefix_min_weight("приг"), 0.0);
        // «^^п», «^пр», «при» встречаются в обоих словах (вес 4), «рив» — в одном (вес 2).
        assert!((m.prefix_min_weight("при") - 4.0).abs() < 1e-9);
        assert!((m.prefix_min_weight("прив") - 2.0).abs() < 1e-9);
    }

    #[test]
    fn plausible_beats_implausible() {
        let words = ["привет", "приветствие", "первый", "пример", "правда"];
        let m = NgramModel::train(words.iter().map(|w| (*w, 1.0)));
        assert!(m.score("превет") > m.score("ъыьпр"));
    }

    #[test]
    fn bytes_roundtrip() {
        let m = NgramModel::train([("привет", 2.0), ("hello", 1.0)]);
        let r = NgramModel::from_bytes(&m.to_bytes()).unwrap();
        assert!((m.score("привет") - r.score("привет")).abs() < 1e-4);
        assert!((m.score("зззз") - r.score("зззз")).abs() < 1e-4);
        assert!(NgramModel::from_bytes(b"junk").is_none());
    }
}
