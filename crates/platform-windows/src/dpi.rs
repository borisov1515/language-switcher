//! Масштаб экрана: программа учитывает свой масштаб у каждого монитора (ADR-015).

use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// Включить Per-Monitor DPI v2 для процесса. Возвращает `false`, если уже задано (например,
/// манифестом Tauri): это нормально.
pub fn enable_per_monitor_v2() -> bool {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() }
}
