//! Каталог клавиатур Windows: что установлено и какая раскладка включена сейчас (FR-19).
//! Таблицы клавиш (ToUnicodeEx) строит исполнитель ввода, здесь только список и активная.

use crate::klid::{self, KlidSource};
use crate::reg::{Hive, Key};
use crate::wide::{from_buf, pcwstr, z};
use ls_core::types::LayoutId;
use ls_settings::badge::ActiveLayout;
use ls_settings::InstalledLayout;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, LOCALE_SLOCALIZEDDISPLAYNAME,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO,
};

const LAYOUTS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";

/// Все установленные для пользователя клавиатуры.
pub fn installed() -> Vec<InstalledLayout> {
    let mut hkls = vec![HKL::default(); 64];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut hkls)) };
    let n = (n.max(0) as usize).min(hkls.len());
    let mut out: Vec<InstalledLayout> = Vec::new();
    for hkl in &hkls[..n] {
        let value = hkl.0 as usize as u32;
        let info = describe(value);
        if !out.iter().any(|o| o.key == info.key) {
            out.push(info);
        }
    }
    out
}

/// Сведения о раскладке по HKL.
pub fn describe(hkl: u32) -> InstalledLayout {
    let lang_id = klid::lang_id(hkl);
    let locale = locale_name(lang_id);
    let lang = locale.split('-').next().unwrap_or("").to_lowercase();
    let klid_text = match klid::klid_source(hkl) {
        KlidSource::Direct(k) => Some(klid::klid_text(k)),
        KlidSource::ByLayoutId { id, lang } => find_klid_by_layout_id(id, lang),
        KlidSource::Ime => None,
    };
    let name = klid_text
        .as_deref()
        .and_then(layout_display_name)
        .or_else(|| locale_display_name(&locale))
        .unwrap_or_else(|| format!("Раскладка {hkl:08x}"));
    InstalledLayout {
        key: klid_text.unwrap_or_else(|| klid::layout_id_text(hkl)),
        id: LayoutId(klid::layout_id_text(hkl)),
        lang,
        name,
    }
}

/// Код языка раскладки («en», «ru», «uk»); пустая строка, если язык не определён.
pub fn lang_of(hkl: u32) -> String {
    let locale = locale_name(klid::lang_id(hkl));
    locale.split('-').next().unwrap_or("").to_lowercase()
}

fn locale_name(lang_id: u16) -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(lang_id as u32, Some(&mut buf), LOCALE_ALLOW_NEUTRAL_NAMES) };
    if n <= 0 {
        return String::new();
    }
    from_buf(&buf)
}

fn locale_display_name(locale: &str) -> Option<String> {
    if locale.is_empty() {
        return None;
    }
    let name = z(locale);
    let mut buf = [0u16; 128];
    let n = unsafe { GetLocaleInfoEx(pcwstr(&name), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut buf)) };
    (n > 0).then(|| from_buf(&buf))
}

fn find_klid_by_layout_id(id: u16, lang: u16) -> Option<String> {
    let root = Key::open(Hive::LocalMachine, LAYOUTS_KEY)?;
    root.sub_keys()
        .into_iter()
        .filter(|k| klid::klid_has_lang(k, lang))
        .find(|k| {
            root.open_sub(k)
                .and_then(|sub| sub.string("Layout Id"))
                .and_then(|v| klid::parse_layout_id(&v))
                == Some(id)
        })
        .map(|k| k.to_lowercase())
}

/// Название раскладки для человека на языке системы: «Русская», «Украинская (расширенная)».
fn layout_display_name(klid_text: &str) -> Option<String> {
    let root = Key::open(Hive::LocalMachine, LAYOUTS_KEY)?;
    let sub = root.open_sub(klid_text)?;
    if let Some(indirect) = sub.string("Layout Display Name") {
        let src = z(&indirect);
        let mut out = [0u16; 128];
        if unsafe { SHLoadIndirectString(pcwstr(&src), &mut out, None) }.is_ok() {
            let s = from_buf(&out);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    sub.string("Layout Text").filter(|s| !s.is_empty())
}

/// HKL окна, в которое сейчас идёт ввод, и признак «окно с правами администратора».
pub fn active() -> Option<(u32, bool)> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // Раскладка принадлежит потоку, в котором фокус ввода, а не потоку верхнего окна.
        let focus: HWND = if GetGUIThreadInfo(0, &mut info).is_ok() && !info.hwndFocus.is_invalid()
        {
            info.hwndFocus
        } else {
            fg
        };
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(focus, Some(&mut pid));
        if tid == 0 {
            return None;
        }
        let hkl = GetKeyboardLayout(tid);
        Some((hkl.0 as usize as u32, is_elevated(pid)))
    }
}

/// Для плашки: язык активной раскладки.
pub fn active_layout() -> Option<ActiveLayout> {
    let (hkl, elevated) = active()?;
    thread_local! {
        /// Последняя раскладка и её язык: при опросе десять раз в секунду имя языка не меняется.
        static LAST: std::cell::RefCell<Option<(u32, String)>> = const { std::cell::RefCell::new(None) };
    }
    let lang = LAST.with(|last| {
        let mut last = last.borrow_mut();
        match &*last {
            Some((h, lang)) if *h == hkl => lang.clone(),
            _ => {
                let locale = locale_name(klid::lang_id(hkl));
                let lang = locale.split('-').next().unwrap_or("").to_lowercase();
                *last = Some((hkl, lang.clone()));
                lang
            }
        }
    });
    Some(ActiveLayout { lang, elevated })
}

/// Запущен ли процесс с повышенными правами. Если токен прочитать нельзя из-за отказа в доступе,
/// считаем окно повышенным (обычная программа так же не может в него вводить, ADR-018).
pub fn is_elevated(pid: u32) -> bool {
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return false;
    }
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        let mut token = Default::default();
        let elevated = if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok() {
            let mut info = TOKEN_ELEVATION::default();
            let mut size = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut info as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && info.TokenIsElevated != 0
        } else {
            true
        };
        let _ = CloseHandle(process);
        elevated
    }
}
