//! Разбор идентификатора раскладки Windows (HKL) без обращений к системе.
//!
//! HKL — 32 бита: младшие 16 — язык (LANGID), старшие 16 — либо копия языка (раскладка по
//! умолчанию для языка), либо номер варианта `0xFnnn`, либо дескриптор устройства (например,
//! 0x0001 у Дворака), либо `0xE0nn` у IME. По HKL можно восстановить KLID — 8-значное имя
//! раскладки в реестре, устойчивое между запусками, в отличие от дескриптора.

/// Язык раскладки (LANGID).
pub fn lang_id(hkl: u32) -> u16 {
    (hkl & 0xFFFF) as u16
}

/// Как выглядит HKL: по какому правилу искать KLID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KlidSource {
    /// KLID известен сразу.
    Direct(u32),
    /// Вариант `0xFnnn`: KLID ищется в реестре по значению «Layout Id» = `id` и языку `lang`.
    ByLayoutId { id: u16, lang: u16 },
    /// IME: раскладка не из списка клавиатур.
    Ime,
}

pub fn klid_source(hkl: u32) -> KlidSource {
    let low = (hkl & 0xFFFF) as u16;
    let high = (hkl >> 16) as u16;
    if high & 0xF000 == 0xE000 {
        KlidSource::Ime
    } else if high & 0xF000 == 0xF000 {
        KlidSource::ByLayoutId {
            id: high & 0x0FFF,
            lang: low,
        }
    } else if high == low {
        KlidSource::Direct(low as u32)
    } else {
        KlidSource::Direct(((high as u32) << 16) | low as u32)
    }
}

/// Запись KLID в виде строки реестра: 8 шестнадцатеричных цифр.
pub fn klid_text(klid: u32) -> String {
    format!("{klid:08x}")
}

/// Идентификатор для ядра и исполнителя ввода: HKL как 8 шестнадцатеричных цифр.
pub fn layout_id_text(hkl: u32) -> String {
    format!("{hkl:08x}")
}

/// Значение «Layout Id» из реестра («00a2») в число.
pub fn parse_layout_id(text: &str) -> Option<u16> {
    u16::from_str_radix(text.trim(), 16).ok()
}

/// Имя раздела реестра — это KLID с нужным языком в младших 16 битах?
pub fn klid_has_lang(klid_text: &str, lang: u16) -> bool {
    u32::from_str_radix(klid_text, 16).is_ok_and(|k| (k & 0xFFFF) as u16 == lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_of_a_language() {
        assert_eq!(klid_source(0x0419_0419), KlidSource::Direct(0x419));
        assert_eq!(klid_text(0x419), "00000419");
        assert_eq!(lang_id(0x0419_0419), 0x0419);
    }

    #[test]
    fn variant_layout_is_found_by_layout_id() {
        assert_eq!(
            klid_source(0xF0A2_0422),
            KlidSource::ByLayoutId {
                id: 0x0A2,
                lang: 0x0422
            }
        );
    }

    #[test]
    fn device_handle_and_ime() {
        assert_eq!(klid_source(0x0001_0409), KlidSource::Direct(0x0001_0409));
        assert_eq!(klid_source(0xE001_0804), KlidSource::Ime);
    }

    #[test]
    fn registry_value_parsing() {
        assert_eq!(parse_layout_id("00a2"), Some(0xA2));
        assert_eq!(parse_layout_id(" 00A2 "), Some(0xA2));
        assert_eq!(parse_layout_id("zz"), None);
        assert!(klid_has_lang("00020422", 0x0422));
        assert!(!klid_has_lang("00020419", 0x0422));
        assert!(!klid_has_lang("garbage", 0x0422));
    }

    #[test]
    fn layout_id_text_is_eight_hex_digits() {
        assert_eq!(layout_id_text(0x0419_0419), "04190419");
        assert_eq!(layout_id_text(0x0001_0409), "00010409");
    }
}
