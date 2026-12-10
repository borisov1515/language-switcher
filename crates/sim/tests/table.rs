//! Сценарии L1 в виде таблицы: исходная раскладка, действия человека, что должно оказаться в поле
//! и какая раскладка должна быть включена. Каждая строка — отдельный тест.

use ls_sim::ls_core::types::{KeyPos, Modifiers};
use ls_sim::Sim;
use std::sync::{Arc, OnceLock};

enum Step {
    /// Напечатать текст клавишами раскладки (что человек «имел в виду»).
    T(&'static str, &'static str),
    /// То же при включённом Caps Lock.
    Caps(&'static str, &'static str),
    Bs,
    Click,
    Focus(&'static str),
    /// Человек сам переключил раскладку.
    Sw(&'static str),
    /// Раскладка сменилась без участия человека.
    Force(&'static str),
    Wait(u64),
    /// Стрелка влево.
    Left,
    /// Ctrl+клавиша «c».
    CtrlC,
    Setup(fn(&mut Sim)),
    /// Перенабор «длится»: клавиши человека задерживаются до `Release`.
    Hold,
    /// Перенабор закончился.
    Release,
}
use Step::*;

fn classifier() -> Arc<ls_sim::ls_core::classifier::Classifier> {
    static C: OnceLock<Arc<ls_sim::ls_core::classifier::Classifier>> = OnceLock::new();
    C.get_or_init(|| Arc::new(ls_langdata::builtin_classifier()))
        .clone()
}

fn run(start: &str, steps: &[Step]) -> Sim {
    let mut s = Sim::new(classifier(), start);
    // Таблица описывает и отмену по Backspace (ADR-010), поэтому она здесь включена. По
    // умолчанию она выключена: строки с `default_undo`.
    s.ctl.config.undo_with_backspace = true;
    for st in steps {
        match st {
            T(text, meant) => s.type_as(text, meant),
            Caps(text, meant) => s.type_caps(text, meant),
            Bs => s.backspace(),
            Click => s.click(),
            Focus(app) => s.change_field(app),
            Sw(l) => s.user_switches_layout(l),
            Force(l) => s.force_layout(l),
            Wait(ms) => s.wait(*ms),
            Hold => s.hold_retype = true,
            Release => s.release_retype(),
            Left => s.press(
                KeyPos {
                    scan: 0x4B,
                    extended: true,
                },
                Modifiers::default(),
            ),
            CtrlC => s.press(
                KeyPos {
                    scan: 0x2E,
                    extended: false,
                },
                Modifiers {
                    ctrl: true,
                    ..Modifiers::default()
                },
            ),
            Setup(f) => f(&mut s),
        }
    }
    s
}

macro_rules! scenarios {
    ($($name:ident: $start:literal, [$($step:expr),* $(,)?] => $doc:literal, $layout:literal;)*) => {
        $(
            #[test]
            fn $name() {
                let s = run($start, &[$($step),*]);
                assert_eq!(s.doc, $doc, "поле");
                assert_eq!(s.layout.0, $layout, "раскладка");
            }
        )*
    };
}

fn priority_uk(s: &mut Sim) {
    use ls_sim::ls_core::types::LayoutId;
    s.ctl.config.layouts = ["uk", "ru", "en"]
        .iter()
        .map(|l| LayoutId(l.to_string()))
        .collect();
}
fn only_en_ru(s: &mut Sim) {
    s.ctl.config.layouts.retain(|l| l.0 != "uk");
}
fn password(s: &mut Sim) {
    s.field.as_mut().unwrap().is_password = true;
}
fn read_only(s: &mut Sim) {
    s.field.as_mut().unwrap().is_read_only = true;
}
fn elevated(s: &mut Sim) {
    s.field.as_mut().unwrap().elevated = true;
}
fn unknown_field(s: &mut Sim) {
    s.field = None;
}
/// Без исправления по началу слова (ADR-038): сценарий проверяет исправление на разделителе.
fn no_early(s: &mut Sim) {
    s.ctl.config.fix_early = false;
}
/// Отмена по Backspace как по умолчанию: выключена.
fn default_undo(s: &mut Sim) {
    s.ctl.config.undo_with_backspace = false;
}
fn strict_cursor(s: &mut Sim) {
    s.ctl.config.strict_apps = vec!["cursor".into()];
}

fn allow_unknown(s: &mut Sim) {
    s.field = None;
    s.ctl.config.allow_unknown_field = true;
}
fn disabled(s: &mut Sim) {
    s.ctl.config.enabled = false;
}
fn fix_when_locked(s: &mut Sim) {
    s.ctl.config.fix_obvious_when_locked = true;
}

scenarios! {
    // --- русское слово при включённой EN ---
    ru_privet: "en", [T("привет ", "ru")] => "привет ", "ru";
    ru_spasibo: "en", [T("спасибо ", "ru")] => "спасибо ", "ru";
    ru_pozhaluysta: "en", [T("пожалуйста ", "ru")] => "пожалуйста ", "ru";
    ru_segodnya: "en", [T("сегодня ", "ru")] => "сегодня ", "ru";
    ru_net: "en", [T("нет ", "ru")] => "нет ", "ru";
    ru_two_letters_ne: "en", [T("не ", "ru")] => "не ", "ru";
    ru_two_letters_po_alone_is_also_gj: "en", [T("по ", "ru")] => "gj ", "en";
    ru_two_letters_po_capital: "en", [T("По ", "ru")] => "По ", "ru";
    ru_two_letters_po_with_next_word: "en", [T("по идее ", "ru")] => "по идее ", "ru";
    ru_two_letters_zhe: "en", [T("же ", "ru")] => "же ", "ru";
    ru_hard_sign: "en", [T("объявление ", "ru")] => "объявление ", "ru";
    ru_zh_and_soft_sign: "en", [T("жизнь ", "ru")] => "жизнь ", "ru";
    ru_kh: "en", [T("хлеб ", "ru")] => "хлеб ", "ru";
    ru_e_oborotnoe: "en", [T("этот ", "ru")] => "этот ", "ru";
    ru_yo: "en", [T("ёлка ", "ru")] => "ёлка ", "ru";
    ru_yu_inside: "en", [T("любовь ", "ru")] => "любовь ", "ru";
    ru_capital: "en", [T("Москва ", "ru")] => "Москва ", "ru";
    ru_all_caps_long: "en", [T("ПРИВЕТ ", "ru")] => "ПРИВЕТ ", "ru";
    ru_caps_lock: "en", [Caps("привет", "ru"), T(" ", "ru")] => "ПРИВЕТ ", "ru";
    ru_hyphenated: "en", [T("что-то ", "ru")] => "что-то ", "ru";
    ru_in_parentheses: "en", [T("(привет) ", "ru")] => "(привет) ", "ru";
    ru_in_quotes: "en", [T("\"привет\" ", "ru")] => "\"привет\" ", "ru";
    ru_two_words: "en", [T("привет мир ", "ru")] => "привет мир ", "ru";
    ru_sentence: "en", [T("Привет, как дела? ", "ru")] => "Привет, как дела? ", "ru";
    ru_exclamation_triggers: "en", [T("привет!", "ru")] => "привет!", "ru";
    ru_comma_triggers: "en", [T("привет,", "ru")] => "привет,", "ru";
    ru_dot_triggers: "en", [T("привет.", "ru")] => "привет.", "ru";
    ru_question_triggers: "en", [T("привет?", "ru")] => "привет?", "ru";
    ru_sign_key_mid_word_waits: "en", [Setup(no_early), T("спасиб", "ru")] => "cgfcb,", "en";
    // С исправлением по началу слова (ADR-038) клавиша знака приходит уже в русской раскладке.
    ru_sign_key_after_early_fix_is_a_letter: "en", [T("спасиб", "ru")] => "спасиб", "ru";
    ru_tab_separator: "en", [T("привет\t", "ru")] => "привет\t", "ru";
    ru_enter_separator: "en", [T("привет\n", "ru")] => "привет\n", "ru";

    // --- украинское слово при включённой EN ---
    uk_pryvit: "en", [T("привіт ", "uk")] => "привіт ", "uk";
    uk_dyakuyu: "en", [T("дякую ", "uk")] => "дякую ", "uk";
    uk_sohodni: "en", [T("сьогодні ", "uk")] => "сьогодні ", "uk";
    uk_yizha: "en", [T("їжа ", "uk")] => "їжа ", "uk";
    uk_kyiv: "en", [T("Київ ", "uk")] => "Київ ", "uk";
    uk_ukrainska: "en", [T("українська ", "uk")] => "українська ", "uk";
    uk_shcho: "en", [T("що ", "uk")] => "що ", "uk";
    uk_apostrophe: "en", [T("м'ясо ", "uk")] => "м'ясо ", "uk";
    uk_g_with_upturn: "en", [T("ґрунт ", "uk")] => "ґрунт ", "uk";
    uk_only_bracket_keys: "en", [T("її ", "uk")] => "її ", "uk";

    // --- английское слово при включённой RU или UA ---
    en_hello_in_ru: "ru", [T("hello ", "en")] => "hello ", "en";
    en_thanks_in_ru: "ru", [T("thanks ", "en")] => "thanks ", "en";
    en_the_in_ru: "ru", [T("the ", "en")] => "the ", "en";
    en_contraction_in_ru: "ru", [T("don't ", "en")] => "don't ", "en";
    en_capital_in_ru: "ru", [T("Hello ", "en")] => "Hello ", "en";
    en_question_in_ru: "ru", [T("what?", "en")] => "what?", "en";
    en_comma_in_ru: "ru", [T("hello, ", "en")] => "hello, ", "en";
    en_sentence_in_ru: "ru", [T("How are you today? ", "en")] => "How are you today? ", "en";
    en_hello_in_uk: "uk", [T("hello ", "en")] => "hello ", "en";
    en_please_in_uk: "uk", [T("please ", "en")] => "please ", "en";

    // --- русское при включённой UA и наоборот ---
    ru_in_uk_ekran: "uk", [T("экран ", "ru")] => "экран ", "ru";
    ru_in_uk_obyekt: "uk", [T("объект ", "ru")] => "объект ", "ru";
    uk_in_ru_pryvit: "ru", [T("привіт ", "uk")] => "привіт ", "uk";
    uk_in_ru_sohodni: "ru", [T("сьогодні ", "uk")] => "сьогодні ", "uk";
    // «была» при включённой UA выглядит как «біла» — оба слова существуют: не трогаем (FR-07).
    ru_in_uk_homograph_kept: "uk", [T("была ", "ru")] => "біла ", "uk";
    same_letters_ru_typed_in_uk_kept: "uk", [T("привет ", "ru")] => "привет ", "uk";

    // --- слово подходит и RU, и UA при включённой EN (ADR-024) ---
    // Окно пустое: решает приоритет из настроек.
    shared_word_priority_ru: "en", [T("так ", "ru")] => "так ", "ru";
    shared_word_priority_uk: "en", [Setup(priority_uk), T("так ", "uk")] => "так ", "uk";
    different_words_priority_ru: "en", [T("команды ", "ru")] => "команды ", "ru";
    different_words_priority_uk: "en", [Setup(priority_uk), T("команді ", "uk")] => "команді ", "uk";
    // В окне уже писали: язык текста сильнее приоритета.
    shared_word_after_uk_text: "en", [Force("uk"), T("привіт ", "uk"), Force("en"), T("так ", "uk")] => "привіт так ", "uk";
    shared_word_after_ru_text_despite_uk_priority: "en", [Setup(priority_uk), Force("ru"), T("привет как дела ", "ru"), Force("en"), T("так ", "ru")] => "привет как дела так ", "ru";
    different_words_after_uk_text: "en", [Force("uk"), T("привіт ", "uk"), Force("en"), T("команді ", "uk")] => "привіт команді ", "uk";
    // Исправленное слово тоже считается текстом окна.
    context_from_corrected_word: "en", [T("привіт ", "uk"), Force("en"), T("так ", "uk")] => "привіт так ", "uk";
    // Большинство последних слов важнее одного последнего.
    context_majority: "en", [Force("ru"), T("привет как дела ", "ru"), Force("uk"), T("дякую ", "uk"), Force("en"), T("так ", "ru")] => "привет как дела дякую так ", "ru";
    // Память своя у каждого окна: в другом приложении снова решает приоритет.
    context_is_per_window: "en", [Force("uk"), T("привіт ", "uk"), Focus("chrome"), Force("en"), T("так ", "ru")] => "так ", "ru";
    // Отменённое исправление не считается текстом окна.
    undone_correction_is_not_context: "en", [T("привіт ", "uk"), Bs, T("так ", "ru")] => "ghbdsn так ", "ru";
    // --- печать во время перенабора (опыты M2: вторая смена раскладки подряд ломает слово) ---
    // Следующее слово набрано, пока исполнитель ещё перенабирает первое.
    retype_next_word_typed_during_retype: "en", [Hold, T("привет мир ", "ru"), Release] => "привет мир ", "ru";
    // Следующее слово тоже требует исправления: оно решается только после конца первого.
    retype_next_correction_waits: "en", [Hold, T("привет ", "ru"), T("hello ", "en"), Release] => "привет hello ", "en";
    // Backspace во время перенабора: отмена выполняется после него.
    retype_undo_waits: "en", [Hold, T("привет ", "ru"), Bs, Release] => "ghbdtn ", "en";
    // Человек сам сменил раскладку во время перенабора: дальше ядро не вмешивается.
    retype_manual_switch_during_retype: "en", [Setup(no_early), Hold, T("привет ", "ru"), Sw("en"), T("мир ", "ru"), Release] => "привет vbh ", "en";
    // Знак препинания запускает исправление, а пробел за ним набран во время перенабора.
    retype_punctuation_then_space: "en", [Hold, T("привет, ", "ru"), Release] => "привет, ", "ru";
    shared_word_with_uk_disabled: "en", [Setup(only_en_ru), T("так ", "ru")] => "так ", "ru";

    // --- правильный текст не трогаем ---
    keep_en_sentence: "en", [T("I don't know what to do. ", "en")] => "I don't know what to do. ", "en";
    keep_en_abbreviation_caps: "en", [T("API ", "en")] => "API ", "en";
    keep_en_state_code: "en", [T("NJ ", "en")] => "NJ ", "en";
    keep_en_vs: "en", [T("React vs Vue ", "en")] => "React vs Vue ", "en";
    keep_en_db: "en", [T("db ", "en")] => "db ", "en";
    keep_en_command: "en", [T("kubectl get pods ", "en")] => "kubectl get pods ", "en";
    keep_en_git: "en", [T("git commit -m ", "en")] => "git commit -m ", "en";
    keep_en_ellipsis: "en", [T("well... ", "en")] => "well... ", "en";
    keep_en_lone_ellipsis: "en", [T("... ", "en")] => "... ", "en";
    keep_en_smile: "en", [T("ok :) ", "en")] => "ok :) ", "en";
    keep_en_initial: "en", [T("George W. Bush ", "en")] => "George W. Bush ", "en";
    keep_en_word_with_dot: "en", [T("let. ", "en")] => "let. ", "en";
    keep_en_email: "en", [T("user@example.com ", "en")] => "user@example.com ", "en";
    keep_en_windows_path: "en", [T("C:\\Users\\me ", "en")] => "C:\\Users\\me ", "en";
    keep_en_unix_path: "en", [T("/usr/bin ", "en")] => "/usr/bin ", "en";
    keep_en_version: "en", [T("v1.2.3 ", "en")] => "v1.2.3 ", "en";
    keep_en_hashtag: "en", [T("#release ", "en")] => "#release ", "en";
    keep_en_mention: "en", [T("@anna ", "en")] => "@anna ", "en";
    keep_en_snake: "en", [T("snake_case ", "en")] => "snake_case ", "en";
    keep_en_camel: "en", [T("camelCase ", "en")] => "camelCase ", "en";
    keep_en_file: "en", [T("notes.txt ", "en")] => "notes.txt ", "en";
    keep_en_site: "en", [T("www.example.com ", "en")] => "www.example.com ", "en";
    keep_en_number: "en", [T("100% ", "en")] => "100% ", "en";
    keep_ru_sentence: "ru", [T("Привет, как дела? ", "ru")] => "Привет, как дела? ", "ru";
    keep_ru_yo: "ru", [T("ещё ", "ru")] => "ещё ", "ru";
    keep_ru_word_that_looks_like_it: "ru", [T("шею ", "ru")] => "шею ", "ru";
    keep_ru_abbreviation: "ru", [T("СССР ", "ru")] => "СССР ", "ru";
    keep_ru_single_letter: "ru", [T("я и ты ", "ru")] => "я и ты ", "ru";
    keep_uk_sentence: "uk", [T("Привіт, як справи? ", "uk")] => "Привіт, як справи? ", "uk";
    keep_uk_word_close_to_ru: "uk", [T("характерні ", "uk")] => "характерні ", "uk";

    // --- отмена ---
    undo_after_space: "en", [T("привет ", "ru"), Bs] => "ghbdtn ", "en";
    default_backspace_after_space_is_ordinary: "en", [Setup(default_undo), T("привет ", "ru"), Bs] => "привет", "ru";
    default_backspace_after_punctuation_is_ordinary: "en", [Setup(default_undo), Setup(no_early), T("привет!", "ru"), Bs] => "привет", "ru";
    undo_after_punctuation: "en", [Setup(no_early), T("привет!", "ru"), Bs] => "ghbdtn!", "en";
    // Слово исправлено по началу (ADR-038): знак набран уже в верной раскладке, и Backspace
    // после него стирает знак, как обычно. Отмена — горячей клавишей или после пробела.
    backspace_after_sign_of_early_fixed_word: "en", [T("привет!", "ru"), Bs] => "привет", "ru";
    undo_of_early_fixed_word_after_sign_and_space: "en", [T("привет! ", "ru"), Bs] => "ghbdtn! ", "en";
    undo_then_same_word_is_left_alone: "en", [T("привет ", "ru"), Bs, T("ghbdtn ", "en")] => "ghbdtn ghbdtn ", "en";
    undo_is_remembered_per_app: "en", [T("привет ", "ru"), Bs, Focus("chrome"), T("привет ", "ru")] => "привет ", "ru";
    no_undo_after_click: "en", [T("привет ", "ru"), Click, Bs] => "привет", "ru";
    no_undo_after_arrow: "en", [T("привет ", "ru"), Left, Bs] => "привет", "ru";
    no_undo_after_timeout: "en", [T("привет ", "ru"), Wait(11_000), Bs] => "привет", "ru";
    no_undo_after_enter: "en", [T("привет\n", "ru"), Bs] => "привет", "ru";
    second_backspace_is_ordinary: "en", [T("привет ", "ru"), Bs, Bs] => "ghbdtn", "en";

    // --- поле, приложение, настройки ---
    password_field: "en", [Setup(password), T("привет ", "ru")] => "ghbdtn ", "en";
    read_only_field: "en", [Setup(read_only), T("привет ", "ru")] => "ghbdtn ", "en";
    elevated_window: "en", [Setup(elevated), T("привет ", "ru")] => "ghbdtn ", "en";
    unknown_field_is_skipped: "en", [Setup(unknown_field), T("привет ", "ru")] => "ghbdtn ", "en";
    unknown_field_allowed_by_setting: "en", [Setup(allow_unknown), T("привет ", "ru")] => "привет ", "ru";
    function_disabled: "en", [Setup(disabled), T("привет ", "ru")] => "ghbdtn ", "en";
    code_editor_fixes_long_word: "en", [Focus("cursor"), T("привет ", "ru")] => "привет ", "ru";
    code_editor_fixes_short_word: "en", [Focus("cursor"), T("нет ", "ru")] => "нет ", "ru";
    strict_app_fixes_long_word: "en", [Setup(strict_cursor), Focus("cursor"), T("привет ", "ru")] => "привет ", "ru";
    strict_app_keeps_short_word: "en", [Setup(strict_cursor), Focus("cursor"), T("нет ", "ru")] => "ytn ", "en";

    // --- ручной выбор раскладки и сброс слова ---
    manual_choice_wins: "ru", [Sw("en"), T("привет ", "ru")] => "ghbdtn ", "en";
    manual_choice_until_field_change: "ru", [Sw("en"), Focus("chrome"), T("привет ", "ru")] => "привет ", "ru";
    manual_choice_obvious_fix_setting: "ru", [Setup(fix_when_locked), Sw("en"), T("привет ", "ru")] => "привет ", "ru";
    manual_switch_mid_word: "en", [T("при", "ru"), Sw("ru"), T("вет ", "ru")] => "ghbвет ", "ru";
    click_mid_word: "en", [T("при", "ru"), Click, T("вет ", "ru")] => "ghbdtn ", "en";
    arrow_mid_word: "en", [T("при", "ru"), Left, T("вет ", "ru")] => "ghbdtn ", "en";
    ctrl_chord_mid_word: "en", [T("при", "ru"), CtrlC, T("вет ", "ru")] => "ghbdtn ", "en";
    backspace_fixes_typo_before_space: "en", [T("привеа", "ru"), Bs, T("т ", "ru")] => "привет ", "ru";
    erase_whole_word_and_retype: "en", [T("па", "ru"), Bs, Bs, T("привет ", "ru")] => "привет ", "ru";
    double_space: "en", [T("привет  ", "ru")] => "привет  ", "ru";
}

// Продолжение слова после Backspace, стёршего знак, которого ядро в слове не держит (пробел после
// слова, буквы прежнего слова): набранное дальше — хвост прежнего слова, а не слово. Его не
// исправляем до следующего разделителя.
scenarios! {
    tail_after_erased_space_ru: "ru", [T("чтоб ", "ru"), Bs, T("ы ", "ru")] => "чтобы ", "ru";
    tail_after_erased_space_en: "en", [T("wa ", "en"), Bs, T("nt ", "en")] => "want ", "en";
    tail_after_erased_space_two_layouts: "en", [Setup(only_en_ru), T("lit ", "en"), Bs, T("tle ", "en")] => "little ", "en";
    tail_after_erased_space_uk: "uk", [T("ли ", "uk"), Bs, T("ше ", "uk")] => "лише ", "uk";
    tail_retyped_after_erasing_the_ending: "ru", [T("лучше ", "ru"), Bs, Bs, Bs, T("ше ", "ru")] => "лучше ", "ru";
    tail_after_a_fixed_word: "en", [Setup(default_undo), T("привет ", "ru"), Bs, T("ы ", "ru")] => "приветы ", "ru";
    tail_erased_and_typed_again: "ru", [T("чтоб ", "ru"), Bs, T("ы", "ru"), Bs, T("ы ", "ru")] => "чтобы ", "ru";
    tail_with_a_sign: "en", [T("wa ", "en"), Bs, T("nt, ", "en")] => "want, ", "en";
    word_after_the_tail_is_fixed_as_usual: "en", [T("wa ", "en"), Bs, T("nt ", "en"), T("привет ", "ru")] => "want привет ", "ru";
    word_after_erased_and_typed_space_is_fixed_as_usual: "en", [T("ok ", "en"), Bs, T(" ", "en"), T("привет ", "ru")] => "ok привет ", "ru";
    click_ends_the_tail: "en", [T("ok ", "en"), Bs, Click, T("привет ", "ru")] => "okпривет ", "ru";
    // Хвостом считается только продолжение знаков, которые ядро само видело. Стёрто всё
    // набранное или больше — перед местом ввода неизвестно что, слово исправляется как обычно.
    word_after_erasing_everything_typed: "en", [T("ok ", "en"), Bs, Bs, Bs, T("привет ", "ru")] => "привет ", "ru";
    word_after_erasing_more_than_typed: "en", [T("ok ", "en"), Bs, Bs, Bs, Bs, Bs, T("привет ", "ru")] => "привет ", "ru";
    word_after_erasing_the_last_word: "en", [T("hello world ", "en"), Bs, Bs, Bs, Bs, Bs, Bs, T("привет ", "ru")] => "hello привет ", "ru";
    word_after_erasing_one_of_two_spaces: "en", [T("ok  ", "en"), Bs, T("привет ", "ru")] => "ok привет ", "ru";
    word_after_enter_and_backspace: "en", [T("ok\n", "en"), Bs, T("привет ", "ru")] => "okпривет ", "ru";
    tail_of_the_word_before_the_last: "en", [T("hello wa ", "en"), Bs, Bs, Bs, Bs, T("nt ", "en")] => "hellont ", "en";
}

// Кириллическое слово на «б» или «ж», которого нет в словаре (опечатка, имя), не читается как
// запятая или точка с запятой и английское слово за ней: с этих знаков слово не начинают
// (ADR-043). В обратную сторону и со знаком после слова всё по-прежнему.
scenarios! {
    typo_on_the_comma_key_is_not_a_comma_and_a_word_ru: "ru", [Setup(only_en_ru), T("бууд ", "ru")] => "бууд ", "ru";
    typo_on_the_comma_key_is_not_a_comma_and_a_word_uk: "uk", [T("бууд ", "uk")] => "бууд ", "uk";
    longer_typo_on_the_comma_key_is_left_alone: "ru", [T("буддут ", "ru")] => "буддут ", "ru";
    unknown_word_on_the_semicolon_key_is_left_alone: "ru", [T("жеру ", "ru")] => "жеру ", "ru";
    english_word_with_a_comma_after_it_is_still_fixed: "ru", [T("yes, ", "en")] => "yes, ", "en";
    english_word_after_an_opening_quote_is_still_fixed: "ru", [T("\"yes\" ", "en")] => "\"yes\" ", "en";
    russian_word_on_the_comma_key_is_still_fixed: "en", [T("буду ", "ru")] => "буду ", "ru";
    russian_word_on_the_semicolon_key_is_still_fixed: "en", [T("жена ", "ru")] => "жена ", "ru";
}

// Слово с одной опечаткой, набранное в своей раскладке (ADR-044). Строки нет в словаре, но она в
// одной опечатке от слова языка раскладки, а кандидат другой раскладки реже этого слова в сто раз
// и больше: «куср» — это «курс», а не `rech`. Слово в чужой раскладке, у которого рядом нет
// частого слова, и слово, которое не настолько реже соседа, исправляются как раньше.
scenarios! {
    typo_next_to_a_frequent_word_is_not_a_rare_foreign_word_ru: "ru", [Setup(only_en_ru), T("куср ", "ru")] => "куср ", "ru";
    typo_with_a_letter_on_a_sign_key_is_left_alone_ru: "ru", [Setup(only_en_ru), T("тоэе ", "ru")] => "тоэе ", "ru";
    typo_on_the_apostrophe_key_is_not_a_contraction_ru: "ru", [Setup(only_en_ru), T("даэе ", "ru")] => "даэе ", "ru";
    short_typo_on_the_apostrophe_key_is_not_a_contraction_ru: "ru", [Setup(only_en_ru), T("уэе ", "ru")] => "уэе ", "ru";
    typo_on_the_apostrophe_key_is_not_a_contraction_uk: "uk", [T("каєе ", "uk")] => "каєе ", "uk";
    typo_is_not_a_rare_word_of_the_sibling_layout: "ru", [T("быол ", "ru")] => "быол ", "ru";
    typo_next_to_a_frequent_word_is_left_alone_uk: "uk", [T("лтше ", "uk")] => "лтше ", "uk";
    typo_on_a_neighbour_key_is_left_alone_uk: "uk", [T("ьуде ", "uk")] => "ьуде ", "uk";
    typo_is_not_fixed_by_letter_combinations_uk: "uk", [T("пугкту ", "uk")] => "пугкту ", "uk";
    typo_in_an_english_word_is_left_alone: "en", [T("recnt ", "en")] => "recnt ", "en";
    swapped_letters_in_an_english_word_are_left_alone: "en", [T("usre ", "en")] => "usre ", "en";
    word_next_to_a_word_of_similar_frequency_is_still_fixed: "en", [T("идее ", "ru")] => "идее ", "ru";
    ukrainian_word_next_to_a_frequent_russian_one_is_still_fixed: "ru", [T("діло ", "uk")] => "діло ", "uk";
    word_in_a_foreign_layout_far_from_any_word_is_still_fixed: "en", [T("привет ", "ru")] => "привет ", "ru";
    frequent_word_next_to_a_rarer_one_is_still_fixed: "en", [T("игры ", "ru")] => "игры ", "ru";
    typo_in_a_foreign_layout_is_still_fixed: "en", [T("привте ", "ru")] => "привте ", "ru";
}
