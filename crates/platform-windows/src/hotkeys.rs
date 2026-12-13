//! Глобальные горячие клавиши (FR-21): пауза, отмена, принудительное исправление.
//!
//! Отдельный поток с очередью сообщений; горячая клавиша регистрируется системой (RegisterHotKey),
//! а не хуком клавиатуры, поэтому поток хука (ADR-004) к ним не прикасается.

use ls_settings::{HotkeyAction, Hotkeys};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY, WM_QUIT,
};

/// Результат регистрации одной клавиши.
pub type Registration = (HotkeyAction, Result<(), String>);

enum Command {
    Apply(Hotkeys, Sender<Vec<Registration>>),
}

pub struct HotkeyService {
    thread_id: u32,
    commands: Sender<Command>,
    handle: Option<JoinHandle<()>>,
}

fn id_of(action: HotkeyAction) -> i32 {
    match action {
        HotkeyAction::TogglePause => 1,
        HotkeyAction::Undo => 2,
        HotkeyAction::ForceFix => 3,
        HotkeyAction::Mark => 4,
    }
}

fn action_of(id: usize) -> Option<HotkeyAction> {
    HotkeyAction::ALL
        .into_iter()
        .find(|a| id_of(*a) as usize == id)
}

fn modifiers(hk: &ls_settings::Hotkey) -> HOT_KEY_MODIFIERS {
    let mut m = MOD_NOREPEAT;
    if hk.ctrl {
        m |= MOD_CONTROL;
    }
    if hk.alt {
        m |= MOD_ALT;
    }
    if hk.shift {
        m |= MOD_SHIFT;
    }
    if hk.win {
        m |= MOD_WIN;
    }
    m
}

fn register_all(hotkeys: &Hotkeys) -> Vec<Registration> {
    HotkeyAction::ALL
        .into_iter()
        .filter_map(|action| {
            let hk = hotkeys.get(action)?;
            let res = unsafe {
                RegisterHotKey(
                    None,
                    id_of(action),
                    modifiers(&hk),
                    hk.key.windows_vk() as u32,
                )
            }
            .map_err(|_| format!("«{hk}» занято другой программой или системой"));
            Some((action, res))
        })
        .collect()
}

impl HotkeyService {
    /// Запустить поток. `on_hotkey` вызывается в потоке службы: делайте в нём только отправку
    /// события дальше.
    pub fn start(
        on_hotkey: impl Fn(HotkeyAction) + Send + 'static,
    ) -> Result<HotkeyService, String> {
        let (commands, rx): (Sender<Command>, Receiver<Command>) = channel();
        let (ready_tx, ready_rx) = channel::<u32>();
        let handle = std::thread::Builder::new()
            .name("ls-hotkeys".into())
            .spawn(move || {
                let mut msg = MSG::default();
                // Очередь сообщений потока появляется после первого обращения к ней.
                unsafe {
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let _ = ready_tx.send(GetCurrentThreadId());
                }
                loop {
                    let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                    if got.0 <= 0 || msg.message == WM_QUIT {
                        break;
                    }
                    match msg.message {
                        WM_HOTKEY => {
                            if let Some(a) = action_of(msg.wParam.0) {
                                on_hotkey(a);
                            }
                        }
                        WM_APP => {
                            while let Ok(Command::Apply(hotkeys, reply)) = rx.try_recv() {
                                for a in HotkeyAction::ALL {
                                    unsafe {
                                        let _ = UnregisterHotKey(None, id_of(a));
                                    }
                                }
                                let _ = reply.send(register_all(&hotkeys));
                            }
                        }
                        _ => {}
                    }
                }
                for a in HotkeyAction::ALL {
                    unsafe {
                        let _ = UnregisterHotKey(None, id_of(a));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let thread_id = ready_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|_| "поток горячих клавиш не запустился".to_string())?;
        Ok(HotkeyService {
            thread_id,
            commands,
            handle: Some(handle),
        })
    }

    /// Заменить набор горячих клавиш. Возвращает результат по каждому назначенному действию.
    pub fn apply(&self, hotkeys: Hotkeys) -> Result<Vec<Registration>, String> {
        let (tx, rx) = channel();
        self.commands
            .send(Command::Apply(hotkeys, tx))
            .map_err(|_| "служба горячих клавиш остановлена".to_string())?;
        unsafe {
            PostThreadMessageW(self.thread_id, WM_APP, WPARAM(0), LPARAM(0))
                .map_err(|e| e.to_string())?;
        }
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .map_err(|_| "служба горячих клавиш не ответила".to_string())
    }
}

impl Drop for HotkeyService {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
