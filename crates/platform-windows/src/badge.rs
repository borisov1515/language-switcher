//! Окно плашки раскладки у указателя мыши (FR-20, ADR-015).
//!
//! Слоистое окно (UpdateLayeredWindow) с прозрачностью по пикселям: поверх всех окон, не берёт
//! фокус, пропускает клики и наведение. Форма и цвета считаются в `raster`, GDI рисует только
//! буквы. Содержимое перерисовывается лишь при настоящем изменении, поэтому плашка не мигает;
//! при движении мыши окно только переставляется.

use crate::raster::{self, Palette};
use crate::wide::z;
use ls_settings::badge::{self, BadgeContent, BadgeState, BadgeStyle, Monitor, Placement, Rect};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush,
    GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_SEMIBOLD, HFONT, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, KillTimer, PostMessageW, PostQuitMessage, RegisterClassExW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
    GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST, MA_NOACTIVATE, MSG, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_APP, WM_DESTROY, WM_ENDSESSION,
    WM_MOUSEACTIVATE, WM_NCDESTROY, WM_NCHITTEST, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS_NAME: &str = "TypoglotBadge";
const TIMER: usize = 1;
/// Общая прозрачность плашки: чуть проницаемая, чтобы не быть тяжёлой.
const OPACITY: u8 = 240;

/// То, что общее для окна и тех, кто им управляет.
struct Shared {
    content: Mutex<BadgeContent>,
    style: Mutex<BadgeStyle>,
    hwnd: AtomicIsize,
    /// Что сделать, когда Windows завершает сеанс (см. `BadgeWindow::on_session_end`).
    session_end: Mutex<Option<SessionEnd>>,
}

type SessionEnd = Box<dyn Fn() + Send>;

/// Управление окном плашки из других потоков.
pub struct BadgeWindow {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl BadgeWindow {
    /// Создать окно в отдельном потоке и дождаться его готовности.
    pub fn spawn(style: BadgeStyle) -> Result<BadgeWindow, String> {
        let shared = Arc::new(Shared {
            content: Mutex::new(BadgeContent::Hidden),
            style: Mutex::new(style),
            hwnd: AtomicIsize::new(0),
            session_end: Mutex::new(None),
        });
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        let thread_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("ls-badge".into())
            .spawn(move || run(thread_shared, ready_tx))
            .map_err(|e| e.to_string())?;
        ready_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|_| "окно плашки не создалось за 5 секунд".to_string())??;
        Ok(BadgeWindow {
            shared,
            thread: Some(thread),
        })
    }

    /// Показать новое содержимое. Безопасно вызывать часто: повтор того же значения ничего не
    /// перерисовывает.
    pub fn set_content(&self, content: BadgeContent) {
        *self
            .shared
            .content
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = content;
        self.wake();
    }

    /// Windows завершает сеанс (выключение, перезагрузка, выход из системы): окно плашки узнаёт
    /// об этом как любое окно верхнего уровня и зовёт `f` в своём потоке, пока процесс ещё жив.
    /// Программа успевает записать в журнал, что закрылась вместе с Windows, а не пропала.
    pub fn on_session_end(&self, f: impl Fn() + Send + 'static) {
        *self
            .shared
            .session_end
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
    }

    /// Дескриптор окна (для проверок в тестах).
    pub fn hwnd(&self) -> HWND {
        HWND(self.shared.hwnd.load(Ordering::SeqCst) as *mut _)
    }

    fn wake(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd()), WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for BadgeWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd()),
                windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Состояние окна, живёт в потоке плашки; адрес хранится в GWLP_USERDATA.
struct Inner {
    shared: Arc<Shared>,
    state: BadgeState,
    last: Option<Placement>,
    last_cursor: Option<(i32, i32)>,
    last_move: Instant,
    interval: u32,
    visible: bool,
    /// Шрифт под текущий масштаб: (dpi, шрифт).
    font: Option<(u32, HFONT)>,
}

fn run(shared: Arc<Shared>, ready: std::sync::mpsc::Sender<Result<(), String>>) {
    unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let class = z(CLASS_NAME);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: module.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        // Повторная регистрация того же класса (второе окно в тестах) возвращает 0 и не мешает.
        RegisterClassExW(&wc);
        let hwnd = match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(module.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(format!("не удалось создать окно плашки: {e}")));
                return;
            }
        };
        let inner = Box::new(Inner {
            shared: shared.clone(),
            state: BadgeState::default(),
            last: None,
            last_cursor: None,
            last_move: Instant::now(),
            interval: 100,
            visible: false,
            font: None,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(inner) as isize);
        shared.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
        SetTimer(Some(hwnd), TIMER, 100, None);
        let _ = ready.send(Ok(()));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Inner;
    match msg {
        // Клики и наведение проходят к окну под плашкой.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER | WM_APP => {
            if let Some(inner) = ptr.as_mut() {
                tick(hwnd, inner);
            }
            LRESULT(0)
        }
        // Сеанс действительно завершается (wParam не ноль): после ответа процесс будет снят.
        WM_ENDSESSION if wparam.0 != 0 => {
            if let Some(inner) = ptr.as_ref() {
                let f = inner
                    .shared
                    .session_end
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if let Some(f) = f.as_ref() {
                    f();
                }
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER);
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let inner = Box::from_raw(ptr);
                if let Some((_, font)) = inner.font {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Монитор под указателем с его масштабом.
unsafe fn monitor_at(pt: POINT) -> Option<Monitor> {
    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(hmon, &mut info).as_bool() {
        return None;
    }
    let (mut dx, mut dy) = (96u32, 96u32);
    if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
        dx = 96;
    }
    let r = info.rcMonitor;
    Some(Monitor {
        rect: Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        },
        dpi: dx.max(96),
    })
}

unsafe fn tick(hwnd: HWND, inner: &mut Inner) {
    let content = inner
        .shared
        .content
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let style = *inner.shared.style.lock().unwrap_or_else(|e| e.into_inner());
    let changed = inner.state.set(content.clone());

    if content == BadgeContent::Hidden {
        if inner.visible {
            let _ = ShowWindow(hwnd, SW_HIDE);
            inner.visible = false;
            inner.last = None;
        }
        set_interval(hwnd, inner, badge::poll_interval_ms(0, true));
        return;
    }

    let mut pt = POINT::default();
    if GetCursorPos(&mut pt).is_err() {
        return;
    }
    let moved = inner.last_cursor != Some((pt.x, pt.y));
    if moved {
        inner.last_cursor = Some((pt.x, pt.y));
        inner.last_move = Instant::now();
    }
    let idle = inner.last_move.elapsed().as_millis() as u64;
    set_interval(hwnd, inner, badge::poll_interval_ms(idle, false));
    if !moved && !changed && inner.visible {
        return;
    }

    let Some(monitor) = monitor_at(pt) else {
        return;
    };
    let Some(place) = badge::place((pt.x, pt.y), &[monitor], style) else {
        return;
    };
    let size_changed = inner
        .last
        .is_none_or(|l| l.width != place.width || l.height != place.height || l.dpi != place.dpi);
    if changed || size_changed {
        draw(hwnd, inner, &content, &place);
    }
    if size_changed || inner.last.is_none_or(|l| l.x != place.x || l.y != place.y) || !inner.visible
    {
        let flags = SWP_NOACTIVATE
            | SWP_NOOWNERZORDER
            | if inner.visible {
                Default::default()
            } else {
                SWP_SHOWWINDOW
            };
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            place.x,
            place.y,
            place.width,
            place.height,
            flags,
        );
        inner.visible = true;
    }
    inner.last = Some(place);
}

unsafe fn set_interval(hwnd: HWND, inner: &mut Inner, ms: u32) {
    if inner.interval != ms {
        inner.interval = ms;
        SetTimer(Some(hwnd), TIMER, ms, None);
    }
}

fn caption(content: &BadgeContent) -> (String, Palette) {
    match content {
        BadgeContent::Layout {
            label,
            dimmed: false,
        } => (label.clone(), raster::NORMAL),
        BadgeContent::Layout {
            label,
            dimmed: true,
        } => (label.clone(), raster::DIMMED),
        BadgeContent::Unavailable | BadgeContent::Hidden => ("—".into(), raster::DIMMED),
    }
}

/// Нарисовать содержимое и отдать окну (UpdateLayeredWindow).
unsafe fn draw(hwnd: HWND, inner: &mut Inner, content: &BadgeContent, place: &Placement) {
    let (w, h) = (place.width as u32, place.height as u32);
    let (text, palette) = caption(content);

    let screen = GetDC(None);
    let mem = CreateCompatibleDC(Some(screen));

    // Маска букв: белые на чёрном, серое сглаживание.
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let Ok(bitmap) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        return;
    };
    let old = SelectObject(mem, HGDIOBJ(bitmap.0));

    let font = font_for(inner, place.dpi, h);
    let old_font = SelectObject(mem, HGDIOBJ(font.0));
    SetBkMode(mem, TRANSPARENT);
    SetTextColor(mem, COLORREF(0x00FF_FFFF));
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    };
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(
        mem,
        &mut wide,
        &mut rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // GDI рисует с задержкой: без этого в маске можно прочитать недорисованное.
    let _ = GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    let mask: Vec<u8> = pixels.as_chunks::<4>().0.iter().map(|p| p[1]).collect();
    let radius = place.height as f32 / 2.8;
    let image = raster::render(w, h, radius, palette, &mask);
    pixels.copy_from_slice(&image);

    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: OPACITY,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let size = SIZE {
        cx: w as i32,
        cy: h as i32,
    };
    let src = POINT { x: 0, y: 0 };
    let dst = POINT {
        x: place.x,
        y: place.y,
    };
    let _ = UpdateLayeredWindow(
        hwnd,
        Some(screen),
        Some(&dst),
        Some(&size),
        Some(mem),
        Some(&src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    SelectObject(mem, old_font);
    SelectObject(mem, old);
    let _ = DeleteObject(HGDIOBJ(bitmap.0));
    let _ = DeleteDC(mem);
    ReleaseDC(None, screen);
}

unsafe fn font_for(inner: &mut Inner, dpi: u32, height_px: u32) -> HFONT {
    if let Some((d, f)) = inner.font {
        if d == dpi {
            return f;
        }
        let _ = DeleteObject(HGDIOBJ(f.0));
    }
    // Высота букв — чуть больше половины высоты плашки.
    let px = ((height_px as f32) * 0.56).round() as i32;
    let face = z("Segoe UI");
    let f = CreateFontW(
        -px,
        0,
        0,
        0,
        FW_SEMIBOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        FF_DONTCARE.0 as u32,
        PCWSTR(face.as_ptr()),
    );
    inner.font = Some((dpi, f));
    f
}
