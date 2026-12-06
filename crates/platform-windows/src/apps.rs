//! Запущенные программы с окнами: для выбора «отключить для программы» (FR-21).
//! Возвращаются только имена файлов программ; заголовки окон не читаются, потому что в них бывает
//! текст переписки (NFR-06).

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE,
    GW_OWNER, WS_EX_TOOLWINDOW,
};

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut Vec<u32>);
    let visible = IsWindowVisible(hwnd).as_bool();
    let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
    let tool = (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0 != 0;
    if visible && !owned && !tool {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            out.push(pid);
        }
    }
    BOOL(1)
}

fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Имя программы по номеру процесса: имя файла без пути и «.exe», строчными — так его
/// сравнивает ядро (`FieldInfo.app`).
pub fn name_of(pid: u32) -> Option<String> {
    exe_of(pid).and_then(|path| ls_settings::apps::normalize_app(&path).ok())
}

/// Имена программ с видимыми окнами в порядке алфавита, без повторов.
pub fn running() -> Vec<String> {
    let mut pids: Vec<u32> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut pids as *mut Vec<u32> as isize));
    }
    pids.sort_unstable();
    pids.dedup();
    let mut names: Vec<String> = pids
        .into_iter()
        .filter_map(exe_of)
        .filter_map(|path| ls_settings::apps::normalize_app(&path).ok())
        .collect();
    names.sort();
    names.dedup();
    names
}
