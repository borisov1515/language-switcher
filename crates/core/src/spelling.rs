//! Особенности письма языков (ADR-040): сочетания букв, которых в языке не бывает, и римские
//! числа. В отличие от триграммной модели (ADR-007) это не статистика, а правила правописания:
//! они не зависят от мусора в частотных словарях и объяснимы человеку.
//!
//! Русская и украинская раскладки отличаются четырьмя клавишами: «ы/і», «э/є», «ъ/ї», «ё/'».
//! Слово без этих клавиш выглядит в обеих раскладках одинаково, поэтому различить языки внутри
//! слова можно только по тому, что стоит вокруг этих четырёх букв.

/// Гласные русского письма.
const RU_VOWELS: &str = "аеёиоуыэюя";
/// После шипящих «ы» не пишется («жи», «ши»), после «г», «к», «х» встречается только
/// в заимствованных именах («Кызыл», «акын») — их защищает словарь, а не это правило.
const RU_NO_Y_AFTER: &str = "жшчщгкх";
/// Согласные украинского письма, после которых «ї» не пишется без апострофа. «й» и «ь» сюда
/// не входят: после них «ї» бывает в заимствованиях («Мелільї», «папайї»).
const UK_CONSONANTS: &str = "бвгґджзклмнпрстфхцчшщ";
const UK_VOWELS: &str = "аеєиіїоуюя";

/// Номер буквы (с единицы), на которой в строке впервые появляется сочетание, невозможное
/// в языке `lang`. Строка — строчными буквами, как она стоит в поле; дефис начинает слово заново.
/// Для языка без правил — `None`.
///
/// Правило о конце слова («ъ» в конце русского слова) сюда не входит: пока слово не закончено,
/// его нельзя проверить. См. `impossible`.
pub fn impossible_at(lang: &str, word: &str) -> Option<usize> {
    let rule: fn(char, char, char) -> bool = match lang {
        "ru" => ru_pair,
        "uk" => uk_pair,
        _ => return None,
    };
    // `before` — буква перед `prev`, `prev` — предыдущая буква; `^` — начало слова.
    let (mut before, mut prev) = ('^', '^');
    for (i, c) in word.chars().enumerate() {
        if c == '-' {
            (before, prev) = ('^', '^');
            continue;
        }
        if rule(before, prev, c) {
            return Some(i + 1);
        }
        (before, prev) = (prev, c);
    }
    None
}

/// Есть ли в законченном слове сочетание, невозможное в языке `lang`.
pub fn impossible(lang: &str, word: &str) -> bool {
    impossible_at(lang, word).is_some()
        || (lang == "ru" && word.split('-').any(|part| part.ends_with('ъ')))
}

fn ru_pair(_before: char, prev: char, c: char) -> bool {
    let after_vowel_or_sign = || prev == '^' || RU_VOWELS.contains(prev) || "йъь".contains(prev);
    match c {
        // «ы» не начинает слово и не стоит после гласной, «й», «ъ», «ь», шипящей, «г», «к», «х».
        'ы' if after_vowel_or_sign() || RU_NO_Y_AFTER.contains(prev) => return true,
        // «ъ» стоит только после согласной.
        'ъ' if after_vowel_or_sign() => return true,
        // «э» после «ы» и «ё» не пишется.
        'э' if prev == 'ы' || prev == 'ё' => return true,
        _ => {}
    }
    match prev {
        // После «ъ» идёт только йотированная гласная: «подъезд», «объём», «адъютант», «объявить».
        'ъ' => !"еёюя".contains(c),
        // На клавише «ё» в украинской раскладке апостроф, после него — «я», «ю», «є», «ї»
        // (в русской раскладке это «я», «ю», «э», «ъ»): «пёять» — это «п'ять».
        'ё' => "яюэъ".contains(c),
        // «ыа», «ыо», «ыю»: в украинском это «іа», «іо», «ію» («соціальний», «радіо»).
        'ы' => "аоюъ".contains(c),
        _ => false,
    }
}

fn uk_pair(before: char, prev: char, c: char) -> bool {
    match c {
        // «ї» пишется в начале слова, после гласной и после апострофа.
        'ї' if UK_CONSONANTS.contains(prev) => return true,
        // Апостроф стоит только после согласной. В начале слова это кавычка, её не судим.
        '\'' if UK_VOWELS.contains(prev) || prev == 'ь' || prev == 'й' => return true,
        _ => {}
    }
    // После апострофа идёт только «я», «ю», «є», «ї». Апостроф в начале слова — кавычка.
    prev == '\'' && before != '^' && c.is_alphabetic() && !"яюєї".contains(c)
}

/// Римское число из знаков I, V, X (до 39), заглавными буквами: `XIX`, `XVIII`, `IV`.
/// Числа с L, C, D, M сюда не входят намеренно: на их клавишах в кириллице стоят «Д», «С»,
/// «В», «Ь», из которых складываются настоящие сокращения («СШ», «ВС»).
pub fn is_roman(word: &str) -> bool {
    let tens = word.trim_start_matches('X');
    if word.is_empty() || word.len() - tens.len() > 3 {
        return false;
    }
    matches!(
        tens,
        "" | "I" | "II" | "III" | "IV" | "V" | "VI" | "VII" | "VIII" | "IX"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_words_have_no_impossible_combinations() {
        for w in [
            "был",
            "мы",
            "вы",
            "ты",
            "рыба",
            "новый",
            "новые",
            "выявить",
            "выиграть",
            "выучить",
            "объект",
            "подъезд",
            "объём",
            "адъютант",
            "объявление",
            "это",
            "поэт",
            "дуэль",
            "ещё",
            "моё",
            "ёж",
            "приём",
            "цыган",
            "огурцы",
            "сэр",
            "мэр",
            "что-нибудь",
            "какой-то",
            "из-за",
            "сверхъестественный",
        ] {
            assert_eq!(impossible_at("ru", w), None, "{w}");
            assert!(!impossible("ru", w), "{w}");
        }
    }

    #[test]
    fn ukrainian_words_in_russian_layout_are_caught() {
        // «інший», «жінка», «її», «моїх», «п'ять», «соціальний», «кінь», «хіба», «радіо», «мої».
        for (w, at) in [
            ("ынший", 1),
            ("жынка", 2),
            ("ъъ", 1),
            ("моъх", 3),
            ("пёять", 3),
            ("соцыальний", 5),
            ("кынь", 2),
            ("хыба", 2),
            ("радыо", 5),
            ("моъ", 3),
            ("обёэкт", 4),
        ] {
            assert_eq!(impossible_at("ru", w), Some(at), "{w}");
        }
        // «ъ» в конце слова видно только у законченного слова: «своъ» ловится раньше, на «оъ».
        assert_eq!(impossible_at("ru", "плодъ"), None);
        assert!(impossible("ru", "плодъ"));
        assert!(impossible("ru", "что-то-ъ"));
    }

    #[test]
    fn ukrainian_words_have_no_impossible_combinations() {
        for w in [
            "їжа",
            "її",
            "мої",
            "країна",
            "з'їзд",
            "п'ять",
            "об'єм",
            "м'який",
            "сім'я",
            "бур'ян",
            "інший",
            "жінка",
            "хіба",
            "синє",
            "має",
            "є",
            "під'їзд",
            "пів'яблука",
            "кон'юнктура",
            "'слово",
            "по-українськи",
        ] {
            assert_eq!(impossible_at("uk", w), None, "{w}");
            assert!(!impossible("uk", w), "{w}");
        }
    }

    #[test]
    fn russian_words_in_ukrainian_layout_are_caught() {
        // «объект», «съел», «подъезд», «приём», «алёна».
        for (w, at) in [
            ("обїект", 3),
            ("сїел", 2),
            ("подїезд", 4),
            ("при'м", 4),
            ("ал'на", 4),
        ] {
            assert_eq!(impossible_at("uk", w), Some(at), "{w}");
        }
        // Апостроф в начале слова — кавычка, а в конце — тоже может быть ею.
        assert_eq!(impossible_at("uk", "'лка"), None);
        assert_eq!(impossible_at("uk", "ещ'"), None);
        // Перед дефисом апостроф тоже может закрывать кавычку: «вс'-таки» не ловим.
        assert_eq!(impossible_at("uk", "вс'-таки"), None);
    }

    #[test]
    fn other_languages_have_no_rules() {
        assert_eq!(impossible_at("en", "qqq"), None);
        assert!(!impossible("en", "xzq"));
    }

    #[test]
    fn roman_numbers() {
        for w in [
            "I", "II", "III", "IV", "V", "VI", "IX", "X", "XIV", "XIX", "XX", "XXXIX",
        ] {
            assert!(is_roman(w), "{w}");
        }
        for w in [
            "", "IIII", "VV", "IXI", "XXXX", "VX", "IC", "xix", "XL", "MM",
        ] {
            assert!(!is_roman(w), "{w}");
        }
    }
}
