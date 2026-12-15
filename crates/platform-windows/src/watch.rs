//! Наблюдатель фокуса: сообщает контроллеру, что окно или элемент с фокусом могли смениться.
//! Сам ничего не читает и не решает. Ещё запоминает, когда созданы окна верхнего уровня: к только
//! что созданному окну контроллер некоторое время не обращается (`window_age`).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::OnceLock;
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetDesktopWindow, GetMessageW, PeekMessageW, PostThreadMessageW,
    CHILDID_SELF, EVENT_OBJECT_CREATE, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, GA_PARENT, MSG,
    OBJID_WINDOW, PM_NOREMOVE, WINEVENT_OUTOFCONTEXT, WM_QUIT,
};

type Notify = Box<dyn Fn() + Send + Sync>;
static NOTIFY: OnceLock<Notify> = OnceLock::new();

/// Сколько раз переднее окно сменилось на другое, и какое окно было передним последним.
static MOVES: AtomicU64 = AtomicU64::new(0);
static FRONT: AtomicUsize = AtomicUsize::new(0);

/// Сколько раз переднее окно сменилось с запуска наблюдателя. По этому числу контроллер
/// узнаёт, что человек ушёл в другое окно и вернулся, даже если сам не успел этого увидеть.
pub fn foreground_moves() -> u64 {
    MOVES.load(Ordering::SeqCst)
}

/// Последние созданные окна верхнего уровня: номер окна и время создания (часы
/// `GetTickCount64`, как у контроллера). Пишет только поток наблюдателя.
const BORN_SLOTS: usize = 64;
static BORN: [AtomicU64; BORN_SLOTS] = [const { AtomicU64::new(0) }; BORN_SLOTS];
static BORN_AT: [AtomicU64; BORN_SLOTS] = [const { AtomicU64::new(0) }; BORN_SLOTS];
static BORN_NEXT: AtomicUsize = AtomicUsize::new(0);

/// Сколько мс назад создано окно верхнего уровня `top`, если оно среди последних созданных
/// после запуска наблюдателя.
pub fn window_age(top: u64, now: u64) -> Option<u64> {
    if top == 0 {
        return None;
    }
    (0..BORN_SLOTS)
        .filter(|&i| BORN[i].load(Ordering::SeqCst) == top)
        .map(|i| BORN_AT[i].load(Ordering::SeqCst))
        .max()
        .map(|at| now.saturating_sub(at))
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_OBJECT_CREATE {
        // Только запомнить: о каждом созданном окне контроллеру сообщать незачем. К самому окну
        // не обращаемся; родитель берётся из данных системы, окну сообщения не посылаются.
        if object == OBJID_WINDOW.0
            && child == CHILDID_SELF as i32
            && GetAncestor(hwnd, GA_PARENT) == GetDesktopWindow()
        {
            let i = BORN_NEXT.fetch_add(1, Ordering::SeqCst) % BORN_SLOTS;
            BORN[i].store(0, Ordering::SeqCst);
            BORN_AT[i].store(GetTickCount64(), Ordering::SeqCst);
            BORN[i].store(hwnd.0 as usize as u64, Ordering::SeqCst);
        }
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        let front = hwnd.0 as usize;
        if FRONT.swap(front, Ordering::SeqCst) != front {
            MOVES.fetch_add(1, Ordering::SeqCst);
        }
    }
    if let Some(notify) = NOTIFY.get() {
        notify();
    }
}

pub struct FocusWatch {
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl FocusWatch {
    /// `notify` вызывается в потоке наблюдателя на каждое событие фокуса.
    pub fn start(notify: impl Fn() + Send + Sync + 'static) -> Result<FocusWatch, String> {
        if NOTIFY.set(Box::new(notify)).is_err() {
            return Err("наблюдатель фокуса уже запущен в этом процессе".into());
        }
        let (ready_tx, ready_rx) = channel::<u32>();
        let handle = std::thread::Builder::new()
            .name("ls-focus".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let hooks = [
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_OBJECT_FOCUS,
                    EVENT_OBJECT_CREATE,
                ]
                .map(|event| {
                    SetWinEventHook(
                        event,
                        event,
                        None,
                        Some(on_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    )
                });
                let _ = ready_tx.send(GetCurrentThreadId());
                loop {
                    let got = GetMessageW(&mut msg, None, 0, 0);
                    if got.0 <= 0 || msg.message == WM_QUIT {
                        break;
                    }
                    DispatchMessageW(&msg);
                }
                for h in hooks {
                    if !h.is_invalid() {
                        let _ = UnhookWinEvent(h);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let thread_id = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "наблюдатель фокуса не запустился".to_string())?;
        Ok(FocusWatch {
            thread_id,
            handle: Some(handle),
        })
    }
}

impl Drop for FocusWatch {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
