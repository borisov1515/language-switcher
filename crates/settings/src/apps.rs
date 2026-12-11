//! Программы, для которых автоматика отключена (FR-21, ADR-014).
//!
//! Ядро сравнивает `FieldInfo::app` без учёта регистра и без «.exe» («cursor», «code»), поэтому
//! в настройках храним то же: имя файла программы без пути и расширения, строчными буквами.

/// Программы, в которых слова не исправляются никогда (ADR-014): терминалы (команды и пароли без
/// признака пароля), удалённые рабочие столы и окна виртуальных машин (нажатия уходят в другую
/// систему, где раскладка своя). Список не редактируется и в файл настроек не пишется.
pub const BUILTIN_EXCLUDED: &[&str] = &[
    "windowsterminal",
    "openconsole",
    "conhost",
    "cmd",
    "powershell",
    "pwsh",
    "wsl",
    "wslhost",
    "putty",
    "kitty",
    "mintty",
    "alacritty",
    "wezterm-gui",
    "mstsc",
    "msrdc",
    // Клиент Windows 365 и «Приложение Windows» (облачный компьютер): то же, что удалённый
    // рабочий стол. Найден в журнале владельца 10 декабря 2026.
    "windows365",
    "vmconnect",
    "vmware",
    "vmware-vmx",
    "virtualboxvm",
    "anydesk",
    "teamviewer",
    "parsecd",
];

/// Привести то, что ввёл человек или выдала система («C:\Program Files\Chrome\Chrome.exe»,
/// «"notepad.exe"», «Telegram»), к имени для списка.
pub fn normalize_app(input: &str) -> Result<String, String> {
    let trimmed = input.trim().trim_matches('"').trim();
    let name = trimmed.rsplit(['\\', '/']).next().unwrap_or("").trim();
    let lower = name.to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower).trim();
    if stem.is_empty() {
        return Err("введите имя программы, например chrome или notepad".into());
    }
    if stem
        .chars()
        .any(|c| c.is_control() || "<>:\"|?*".contains(c))
    {
        return Err(format!("«{stem}» не похоже на имя программы"));
    }
    Ok(stem.to_string())
}

/// Добавить программу без повторов. `Ok(true)`, если список изменился.
pub fn add_app(list: &mut Vec<String>, input: &str) -> Result<bool, String> {
    let name = normalize_app(input)?;
    if list.contains(&name) {
        return Ok(false);
    }
    list.push(name);
    list.sort();
    Ok(true)
}

pub fn remove_app(list: &mut Vec<String>, input: &str) -> bool {
    let Ok(name) = normalize_app(input) else {
        return false;
    };
    let before = list.len();
    list.retain(|a| *a != name);
    list.len() != before
}

/// Привести список из файла к каноническому виду: без пустых и повторов, по алфавиту.
pub fn canonical(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter_map(|a| normalize_app(a).ok()).collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths_quotes_case_and_extension() {
        for (input, want) in [
            ("C:\\Program Files\\Google\\Chrome\\Chrome.EXE", "chrome"),
            ("\"notepad.exe\"", "notepad"),
            ("  Telegram ", "telegram"),
            ("/usr/bin/Code", "code"),
            ("Cursor", "cursor"),
        ] {
            assert_eq!(normalize_app(input).unwrap(), want, "{input}");
        }
    }

    #[test]
    fn rejects_empty_and_garbage() {
        for bad in ["", "   ", ".exe", "C:\\dir\\", "a|b", "what?"] {
            assert!(normalize_app(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn add_remove_without_duplicates() {
        let mut list = Vec::new();
        assert_eq!(add_app(&mut list, "Notepad.exe"), Ok(true));
        assert_eq!(add_app(&mut list, "chrome"), Ok(true));
        assert_eq!(add_app(&mut list, "NOTEPAD"), Ok(false));
        assert_eq!(list, ["chrome", "notepad"]);
        assert!(remove_app(&mut list, "C:\\x\\Chrome.exe"));
        assert!(!remove_app(&mut list, "chrome"));
        assert_eq!(list, ["notepad"]);
    }

    #[test]
    fn canonical_cleans_a_hand_edited_list() {
        let raw = ["Zoom.exe", "", "zoom", "app"].map(String::from);
        assert_eq!(canonical(&raw), ["app", "zoom"]);
    }
}
