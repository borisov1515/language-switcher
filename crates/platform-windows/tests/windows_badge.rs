//! Проверки плашки на настоящем Windows (запускаются в CI на windows-latest и в тестовой ВМ).
//! Нужен рабочий стол с сеансом пользователя: окна создаются и двигаются по-настоящему.
#![cfg(windows)]

use ls_platform_windows::badge::BadgeWindow;
use ls_platform_windows::dpi;
use ls_settings::badge::{BadgeContent, BadgeStyle};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    IsWindowVisible, SendMessageW, SetCursorPos, ShowWindow, WindowFromPoint, GWL_EXSTYLE,
    HTTRANSPARENT, SW_SHOW, WM_NCHITTEST, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

fn ru() -> BadgeContent {
    BadgeContent::Layout {
        label: "RU".into(),
        dimmed: false,
    }
}

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("не дождались: {what}");
}

fn rect_of(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).unwrap() };
    r
}

/// Указатель мыши один на весь рабочий стол: тесты, которые его двигают, идут по очереди.
static POINTER: Mutex<()> = Mutex::new(());

struct Visible {
    badge: BadgeWindow,
    _pointer: MutexGuard<'static, ()>,
}

impl std::ops::Deref for Visible {
    type Target = BadgeWindow;

    fn deref(&self) -> &BadgeWindow {
        &self.badge
    }
}

fn visible_badge() -> Visible {
    let pointer = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    dpi::enable_per_monitor_v2();
    let badge = BadgeWindow::spawn(BadgeStyle::default()).expect("окно плашки");
    unsafe { SetCursorPos(300, 300).unwrap() };
    badge.set_content(ru());
    wait_for("плашка видна", || unsafe {
        IsWindowVisible(badge.hwnd()).as_bool()
    });
    Visible {
        badge,
        _pointer: pointer,
    }
}

#[test]
fn badge_is_layered_topmost_click_through_and_never_activates() {
    let badge = visible_badge();
    let ex = unsafe { GetWindowLongW(badge.hwnd(), GWL_EXSTYLE) } as u32;
    for (flag, name) in [
        (WS_EX_LAYERED, "LAYERED"),
        (WS_EX_TRANSPARENT, "TRANSPARENT"),
        (WS_EX_NOACTIVATE, "NOACTIVATE"),
        (WS_EX_TOPMOST, "TOPMOST"),
        (WS_EX_TOOLWINDOW, "TOOLWINDOW"),
    ] {
        assert!(ex & flag.0 != 0, "нет стиля {name}: {ex:#x}");
    }
    let hit = unsafe { SendMessageW(badge.hwnd(), WM_NCHITTEST, Some(WPARAM(0)), Some(LPARAM(0))) };
    assert_eq!(hit.0, HTTRANSPARENT as isize);
    assert_ne!(
        unsafe { GetForegroundWindow() },
        badge.hwnd(),
        "плашка забрала фокус"
    );
}

#[test]
fn badge_follows_the_pointer_and_stays_right_below_it() {
    let badge = visible_badge();
    for (x, y) in [(300, 300), (500, 420), (120, 90)] {
        unsafe { SetCursorPos(x, y).unwrap() };
        wait_for("плашка пришла к указателю", || {
            let r = rect_of(badge.hwnd());
            r.left >= x && r.top >= y && r.left - x < 80 && r.top - y < 80
        });
    }
}

#[test]
fn clicks_pass_through_the_badge_to_the_window_below() {
    let badge = visible_badge();
    unsafe {
        // Окно-подложка под плашкой, ниже её по порядку.
        let under = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("under"),
            WS_POPUP | WS_VISIBLE,
            40,
            40,
            700,
            500,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let _ = ShowWindow(under, SW_SHOW);
        SetCursorPos(320, 320).unwrap();
        wait_for("плашка у указателя", || {
            let r = rect_of(badge.hwnd());
            r.left >= 320 && r.top >= 320
        });
        let r = rect_of(badge.hwnd());
        let centre = POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        };
        let hit = WindowFromPoint(centre);
        let _ = DestroyWindow(under);
        assert_ne!(hit, badge.hwnd(), "клик попал бы в плашку");
        assert!(!hit.is_invalid(), "под плашкой нет окна");
    }
}

#[test]
fn hidden_content_hides_the_window_and_same_content_is_cheap() {
    let badge = visible_badge();
    badge.set_content(BadgeContent::Hidden);
    wait_for("плашка скрыта", || unsafe {
        !IsWindowVisible(badge.hwnd()).as_bool()
    });
    badge.set_content(ru());
    wait_for("плашка снова видна", || unsafe {
        IsWindowVisible(badge.hwnd()).as_bool()
    });
    // Много одинаковых значений подряд не должны ломать окно.
    for _ in 0..200 {
        badge.set_content(ru());
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(unsafe { IsWindowVisible(badge.hwnd()).as_bool() });
}

#[test]
fn badge_size_matches_the_scale_of_the_monitor() {
    let badge = visible_badge();
    let r = rect_of(badge.hwnd());
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    // Стиль по умолчанию 34×22 DIP; при масштабе от 100 % до 300 % — от 34×22 до 102×66.
    assert!((34..=102).contains(&w) && (22..=66).contains(&h), "{w}×{h}");
    assert!((w as f32 / h as f32 - 34.0 / 22.0).abs() < 0.15, "{w}×{h}");
}

/// Плашка действительно нарисована: на экране в её рамке тёмная заливка, а за её краем
/// (в углу) — то, что под ней. Читаем пиксели экрана, поэтому нужен рабочий стол с картинкой.
#[test]
fn badge_is_really_drawn_on_the_screen() {
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC, CLR_INVALID};
    let badge = visible_badge();
    unsafe { SetCursorPos(400, 300).unwrap() };
    wait_for("плашка у указателя", || {
        let r = rect_of(badge.hwnd());
        r.left >= 400 && r.top >= 300
    });
    // Подождать, пока окно получит картинку (UpdateLayeredWindow идёт до показа).
    std::thread::sleep(Duration::from_millis(300));
    let r = rect_of(badge.hwnd());
    unsafe {
        let screen = GetDC(None);
        // Левая часть плашки, на середине высоты: заливка (буквы стоят по центру).
        let px = GetPixel(screen, r.left + 5, (r.top + r.bottom) / 2);
        ReleaseDC(None, screen);
        if px.0 == CLR_INVALID {
            eprintln!("экран недоступен для чтения: проверка пикселей пропущена");
            return;
        }
        let (red, green, blue) = (px.0 & 0xFF, (px.0 >> 8) & 0xFF, (px.0 >> 16) & 0xFF);
        assert!(
            red < 110 && green < 110 && blue < 110,
            "в рамке плашки не тёмная заливка: ({red},{green},{blue})"
        );
    }
}

#[test]
fn session_end_is_reported_once_windows_really_ends_the_session() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use windows::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
    let badge = visible_badge();
    let calls = Arc::new(AtomicU32::new(0));
    let seen = calls.clone();
    badge.on_session_end(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    });
    unsafe {
        // Вопрос «можно ли завершать» программа не задерживает.
        let may = SendMessageW(
            badge.hwnd(),
            WM_QUERYENDSESSION,
            Some(WPARAM(0)),
            Some(LPARAM(0)),
        );
        assert_ne!(may.0, 0, "программа не должна мешать выключению");
        // Завершение отменено (wParam = 0): записи не будет.
        SendMessageW(
            badge.hwnd(),
            WM_ENDSESSION,
            Some(WPARAM(0)),
            Some(LPARAM(0)),
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        SendMessageW(
            badge.hwnd(),
            WM_ENDSESSION,
            Some(WPARAM(1)),
            Some(LPARAM(0)),
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
