//! Опечатки для замеров: как ведёт себя программа, когда слово набрано с ошибкой. Опечатка
//! одна на слово и одного из четырёх видов: буква пропущена, буква нажата дважды, две соседние
//! буквы переставлены, вместо буквы нажата соседняя клавиша того же ряда. Выбор задаёт зерно,
//! так что один и тот же текст с тем же зерном всегда получает одни и те же опечатки.

use crate::stream::word_lang;
use ls_core::layouts::BuiltinLayouts;
use ls_core::ports::LayoutCatalog;
use ls_core::types::LayoutId;

/// Слова короче опечаток не получают: в них опечатка чаще даёт другое слово, чем ошибку.
pub const MIN_LETTERS: usize = 4;

fn next(seed: &mut u64) -> usize {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 33) as usize
}

/// Буква на соседней клавише того же ряда (в ту же сторону регистра).
fn neighbour(c: char, meant: &str, step: i32) -> Option<char> {
    let m = LayoutId(meant.into());
    let (mut pos, mods) = BuiltinLayouts::reverse(&m, c)?;
    pos.scan = u16::try_from(i32::from(pos.scan) + step).ok()?;
    let s = BuiltinLayouts.translate(&m, pos, mods)?;
    let mut it = s.chars();
    let ch = it.next()?;
    (it.next().is_none() && ch.is_alphabetic() && ch != c).then_some(ch)
}

/// Одна опечатка в слове из букв (`word` — только буквы, набираются клавишами `meant`).
/// Результат всегда отличается от слова ровно одной правкой.
pub fn typo(word: &[char], meant: &str, seed: &mut u64) -> Vec<char> {
    let n = word.len();
    if n < 2 {
        return word.to_vec();
    }
    loop {
        let i = next(seed) % n;
        let mut v = word.to_vec();
        match next(seed) % 4 {
            0 => {
                v.remove(i);
            }
            1 => v.insert(i, word[i]),
            2 => {
                let j = i.min(n - 2);
                v.swap(j, j + 1);
            }
            _ => {
                let step = if next(seed).is_multiple_of(2) { 1 } else { -1 };
                if let Some(c) =
                    neighbour(word[i], meant, step).or_else(|| neighbour(word[i], meant, -step))
                {
                    v[i] = c;
                }
            }
        }
        if v != word {
            return v;
        }
    }
}

/// Сообщение, в котором каждое слово от `MIN_LETTERS` букв набрано с одной опечаткой. Знаки,
/// пробелы и короткие слова остаются как есть. Латинское слово внутри русского или
/// украинского текста получает опечатку на латинских клавишах.
pub fn with_typos(msg: &str, text_lang: &str, seed: &mut u64) -> String {
    msg.split_whitespace()
        .map(|tok| {
            let chars: Vec<char> = tok.chars().collect();
            let Some(from) = chars.iter().position(|c| c.is_alphabetic()) else {
                return tok.to_string();
            };
            let len = chars[from..]
                .iter()
                .take_while(|c| c.is_alphabetic())
                .count();
            if len < MIN_LETTERS {
                return tok.to_string();
            }
            let meant = word_lang(tok, text_lang);
            let mut out: Vec<char> = chars[..from].to_vec();
            out.extend(typo(&chars[from..from + len], meant, seed));
            out.extend(&chars[from + len..]);
            out.into_iter().collect()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
