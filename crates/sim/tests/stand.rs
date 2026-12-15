//! Ворота для стенда функции 2 (`spikes/scripts/chat-vm.ps1`): слова, которые стенд набирает в
//! части `memory`, на настоящих словарях должны остаться как есть и засчитаться языку своей
//! раскладки. Иначе память чата (ADR-039, «Память чата главнее чтения») на стенде не наберёт
//! трёх слов, и часть будет проверять не то.

use ls_sim::Sim;
use std::sync::Arc;

/// Те же слова, что `$MemWords` в `chat-vm.ps1` (там они записаны клавишами US-раскладки).
const WORDS: [(&str, [&str; 3]); 3] = [
    ("en", ["hello", "tomorrow", "thanks"]),
    ("ru", ["привет", "завтра", "когда"]),
    ("uk", ["привіт", "тільки", "після"]),
];

#[test]
fn memory_part_words_count_for_the_language_of_their_layout() {
    for (lang, words) in WORDS {
        let mut s = Sim::new(Arc::new(ls_langdata::builtin_classifier()), lang);
        let (noted, forgot) = s.ctl.word_marks();
        let mut want = String::new();
        for w in words {
            s.type_as(&format!("{w} "), lang);
            want.push_str(w);
            want.push(' ');
        }
        assert_eq!(s.doc, want, "{lang}");
        assert_eq!(s.layout.0, lang);
        assert_eq!(s.ctl.window_languages(s.field.as_ref()), [lang; 3]);
        assert_eq!(s.ctl.word_marks(), (noted + 3, forgot), "{lang}");
    }
}
