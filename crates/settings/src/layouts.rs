//! Список языков: установленные в системе клавиатуры плюс выбор пользователя (FR-19, ADR-017).
//!
//! Система отдаёт установленные раскладки, пользователь отмечает, какие участвуют в автоматике,
//! и задаёт порядок. Порядок включённых раскладок — это приоритет из настроек, который ядро
//! использует для слов, подходящих двум языкам (ADR-024). Новая клавиатура появляется в списке
//! сама; включённой по умолчанию она становится только при наличии словаря (иначе исправлять
//! слова на этом языке нечем).

use ls_core::types::LayoutId;
use serde::{Deserialize, Serialize};

/// Раскладка, установленная в системе (сведения даёт платформенный слой).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledLayout {
    /// Устойчивый между запусками ключ (в Windows — идентификатор раскладки KLID).
    pub key: String,
    /// Идентификатор для ядра и исполнителя ввода (в Windows — HKL).
    pub id: LayoutId,
    /// Код языка («ru», «uk», «en»); пустая строка — язык неизвестен.
    pub lang: String,
    /// Название для человека: «Русская», «Ukrainian (Enhanced)».
    pub name: String,
}

/// Запись о раскладке в файле настроек. Порядок записей — приоритет пользователя.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLayout {
    pub key: String,
    pub enabled: bool,
}

/// Строка списка для окна настроек.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutRow {
    pub key: String,
    pub lang: String,
    pub name: String,
    /// Короткая подпись, как на плашке.
    pub label: String,
    pub enabled: bool,
    /// Есть словарь для исправления слов на этом языке.
    pub has_dictionary: bool,
    /// Номер в приоритете среди включённых (с 1), `None` у выключенных.
    pub priority: Option<usize>,
    /// Появилась с прошлого сохранения настроек.
    pub is_new: bool,
}

/// Результат сверки сохранённых настроек с системой.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciled {
    /// Записи для сохранения: порядок и признаки, включая снятые с системы клавиатуры.
    pub saved: Vec<SavedLayout>,
    /// Строки для показа: только установленные.
    pub rows: Vec<LayoutRow>,
    /// Включённые установленные раскладки по приоритету.
    pub enabled: Vec<LayoutId>,
}

/// Короткая подпись языка для плашки и списка.
pub fn label_for(lang: &str) -> String {
    match lang {
        "" => "??".into(),
        "uk" => "UA".into(),
        other => other.chars().take(2).collect::<String>().to_uppercase(),
    }
}

/// Языки, которые идут первыми при первом запуске (FR-19).
const FIRST_LANGS: [&str; 3] = ["en", "ru", "uk"];

fn first_rank(lang: &str) -> usize {
    FIRST_LANGS
        .iter()
        .position(|l| *l == lang)
        .unwrap_or(FIRST_LANGS.len())
}

/// Свести сохранённые настройки и установленные клавиатуры.
///
/// `has_dictionary(lang)` говорит, есть ли у ядра словарь языка.
pub fn reconcile(
    saved: &[SavedLayout],
    installed: &[InstalledLayout],
    has_dictionary: &dyn Fn(&str) -> bool,
) -> Reconciled {
    let first_run = saved.is_empty();
    let mut out: Vec<SavedLayout> = Vec::new();
    for s in saved {
        if !out.iter().any(|o| o.key == s.key) {
            out.push(s.clone());
        }
    }
    // Новые клавиатуры — в конец; при первом запуске сначала EN, RU, UA, остальные в порядке системы.
    let mut fresh: Vec<&InstalledLayout> = installed
        .iter()
        .filter(|i| !out.iter().any(|o| o.key == i.key))
        .collect();
    let mut seen = Vec::new();
    fresh.retain(|i| {
        let dup = seen.contains(&&i.key);
        seen.push(&i.key);
        !dup
    });
    if first_run {
        fresh.sort_by_key(|i| first_rank(&i.lang));
    }
    let new_keys: Vec<String> = fresh.iter().map(|i| i.key.clone()).collect();
    for i in fresh {
        out.push(SavedLayout {
            key: i.key.clone(),
            enabled: has_dictionary(&i.lang),
        });
    }

    let mut rows = Vec::new();
    let mut enabled = Vec::new();
    for s in &out {
        let Some(inst) = installed.iter().find(|i| i.key == s.key) else {
            continue;
        };
        let priority = s.enabled.then(|| enabled.len() + 1);
        if s.enabled {
            enabled.push(inst.id.clone());
        }
        rows.push(LayoutRow {
            key: s.key.clone(),
            lang: inst.lang.clone(),
            name: inst.name.clone(),
            label: label_for(&inst.lang),
            enabled: s.enabled,
            has_dictionary: has_dictionary(&inst.lang),
            priority,
            is_new: !first_run && new_keys.contains(&s.key),
        });
    }
    Reconciled {
        saved: out,
        rows,
        enabled,
    }
}

/// Включить или выключить раскладку. `false`, если такой записи нет.
pub fn set_enabled(saved: &mut [SavedLayout], key: &str, enabled: bool) -> bool {
    match saved.iter_mut().find(|s| s.key == key) {
        Some(s) => {
            s.enabled = enabled;
            true
        }
        None => false,
    }
}

/// Сдвинуть раскладку вверх (`delta < 0`) или вниз (`delta > 0`) среди установленных.
/// Снятые с системы записи остаются на местах и не мешают. `false`, если сдвигать некуда.
pub fn move_layout(
    saved: &mut Vec<SavedLayout>,
    installed_keys: &[&str],
    key: &str,
    delta: i32,
) -> bool {
    let visible: Vec<usize> = saved
        .iter()
        .enumerate()
        .filter(|(_, s)| installed_keys.contains(&s.key.as_str()))
        .map(|(i, _)| i)
        .collect();
    let Some(from) = visible.iter().position(|&i| saved[i].key == key) else {
        return false;
    };
    let to = from as i64 + delta as i64;
    if delta == 0 || to < 0 || to >= visible.len() as i64 {
        return false;
    }
    let item = saved.remove(visible[from]);
    // Вставляем на место записи, которую занимали рядом: и при сдвиге вниз (запись справа
    // после удаления сместилась на единицу, а вставка идёт за ней), и при сдвиге вверх (перед ней).
    let insert_at = visible[to as usize];
    saved.insert(insert_at, item);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(key: &str, lang: &str) -> InstalledLayout {
        InstalledLayout {
            key: key.into(),
            id: LayoutId(format!("hkl-{key}")),
            lang: lang.into(),
            name: key.into(),
        }
    }

    fn dict(lang: &str) -> bool {
        matches!(lang, "en" | "ru" | "uk")
    }

    fn keys(saved: &[SavedLayout]) -> Vec<&str> {
        saved.iter().map(|s| s.key.as_str()).collect()
    }

    #[test]
    fn first_run_puts_en_ru_ua_first_and_enables_only_with_dictionary() {
        let installed = [
            inst("de", "de"),
            inst("uk", "uk"),
            inst("en", "en"),
            inst("ru", "ru"),
        ];
        let r = reconcile(&[], &installed, &dict);
        assert_eq!(keys(&r.saved), ["en", "ru", "uk", "de"]);
        let enabled: Vec<_> = r.rows.iter().map(|x| x.enabled).collect();
        assert_eq!(enabled, [true, true, true, false]);
        assert_eq!(
            r.enabled,
            [
                LayoutId("hkl-en".into()),
                LayoutId("hkl-ru".into()),
                LayoutId("hkl-uk".into())
            ]
        );
        assert!(
            r.rows.iter().all(|x| !x.is_new),
            "при первом запуске ничего не «новое»"
        );
        assert_eq!(r.rows[3].priority, None);
        assert_eq!(r.rows[2].priority, Some(3));
        assert_eq!(r.rows[2].label, "UA");
    }

    #[test]
    fn new_keyboard_appears_at_the_end_without_dictionary_disabled() {
        let saved = [
            SavedLayout {
                key: "ru".into(),
                enabled: true,
            },
            SavedLayout {
                key: "en".into(),
                enabled: true,
            },
        ];
        let installed = [inst("en", "en"), inst("ru", "ru"), inst("de", "de")];
        let r = reconcile(&saved, &installed, &dict);
        assert_eq!(
            keys(&r.saved),
            ["ru", "en", "de"],
            "порядок пользователя сохранён"
        );
        let de = &r.rows[2];
        assert!(de.is_new && !de.enabled && !de.has_dictionary);
        assert_eq!(r.enabled.len(), 2);
    }

    #[test]
    fn new_keyboard_with_dictionary_is_enabled_by_default() {
        let saved = [SavedLayout {
            key: "en".into(),
            enabled: true,
        }];
        let r = reconcile(&saved, &[inst("en", "en"), inst("uk", "uk")], &dict);
        assert!(r.rows[1].enabled && r.rows[1].is_new);
    }

    #[test]
    fn removed_keyboard_is_remembered_but_not_shown_or_enabled() {
        let saved = [
            SavedLayout {
                key: "en".into(),
                enabled: true,
            },
            SavedLayout {
                key: "uk".into(),
                enabled: false,
            },
            SavedLayout {
                key: "ru".into(),
                enabled: true,
            },
        ];
        let r = reconcile(&saved, &[inst("en", "en"), inst("ru", "ru")], &dict);
        assert_eq!(keys(&r.saved), ["en", "uk", "ru"]);
        assert_eq!(r.rows.len(), 2);
        // Клавиатуру вернули: прежний выбор пользователя (выключена) сохранён.
        let r2 = reconcile(
            &r.saved,
            &[inst("en", "en"), inst("uk", "uk"), inst("ru", "ru")],
            &dict,
        );
        assert!(!r2.rows[1].enabled && !r2.rows[1].is_new);
    }

    #[test]
    fn duplicate_installed_keys_do_not_duplicate_rows() {
        let r = reconcile(&[], &[inst("en", "en"), inst("en", "en")], &dict);
        assert_eq!(r.rows.len(), 1);
    }

    #[test]
    fn move_skips_removed_entries() {
        let mut saved = vec![
            SavedLayout {
                key: "en".into(),
                enabled: true,
            },
            SavedLayout {
                key: "gone".into(),
                enabled: false,
            },
            SavedLayout {
                key: "ru".into(),
                enabled: true,
            },
            SavedLayout {
                key: "uk".into(),
                enabled: true,
            },
        ];
        let inst = ["en", "ru", "uk"];
        assert!(move_layout(&mut saved, &inst, "uk", -1));
        assert_eq!(keys(&saved), ["en", "gone", "uk", "ru"]);
        assert!(move_layout(&mut saved, &inst, "en", 1));
        assert_eq!(keys(&saved), ["gone", "uk", "en", "ru"], "en ушла за uk");
        assert!(!move_layout(&mut saved, &inst, "ru", 1), "ниже некуда");
        assert!(!move_layout(&mut saved, &inst, "nope", 1));
    }

    #[test]
    fn move_down_and_up_roundtrip() {
        let mut saved: Vec<SavedLayout> = ["a", "b", "c", "d"]
            .iter()
            .map(|k| SavedLayout {
                key: (*k).into(),
                enabled: true,
            })
            .collect();
        let inst = ["a", "b", "c", "d"];
        assert!(move_layout(&mut saved, &inst, "a", 1));
        assert_eq!(keys(&saved), ["b", "a", "c", "d"]);
        assert!(move_layout(&mut saved, &inst, "a", 1));
        assert_eq!(keys(&saved), ["b", "c", "a", "d"]);
        assert!(move_layout(&mut saved, &inst, "a", -1));
        assert!(move_layout(&mut saved, &inst, "a", -1));
        assert_eq!(keys(&saved), ["a", "b", "c", "d"]);
        assert!(!move_layout(&mut saved, &inst, "a", -1));
        assert!(!move_layout(&mut saved, &inst, "d", 1));
    }

    #[test]
    fn labels() {
        assert_eq!(label_for("ru"), "RU");
        assert_eq!(label_for("uk"), "UA");
        assert_eq!(label_for("de"), "DE");
        assert_eq!(label_for(""), "??");
    }
}
