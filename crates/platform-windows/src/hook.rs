//! Поток перехвата клавиатуры и мыши (ADR-004, ADR-033).
//!
//! Правило проекта: этот поток не делает работы. Обработчики только читают несколько полей
//! события, выполняют атомарные операции над `Gate` и будят поток контроллера. Никаких
//! блокировок, выделений памяти, журнала и обращений к другим окнам: если обработчик думает
//! дольше тайм-аута, Windows молча снимает перехват.

use crate::gate::{Gate, KeyInput, Mods, PhysMod, Verdict};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::thread::{JoinHandle, Thread};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED,
    LLKHF_LOWER_IL_INJECTED, LLKHF_UP, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_APP, WM_MOUSEMOVE, WM_QUIT,
};

/// Пометка собственных событий ввода (`dwExtraInfo`): перехват их не разбирает.
pub const MAGIC: usize = 0x4C53_5459;

/// Поставить перехват заново (сторож).
const WM_REINSTALL: u32 = WM_APP + 1;
/// Снять перехват и не ставить: только для проверки сторожа.
const WM_DROP: u32 = WM_APP + 2;

/// Только для проверок: считать ввод других программ вводом человека.
static ACCEPT_INJECTED: AtomicBool = AtomicBool::new(false);

/// Проверки без аппаратной клавиатуры (CI) подают клавиши через `SendInput`. В обычной работе
/// такой ввод сбрасывает слово (ADR-033); этот переключатель разрешает разбирать его как набор.
pub fn accept_injected_for_test(on: bool) {
    ACCEPT_INJECTED.store(on, Ordering::Relaxed);
}

static GATE: OnceLock<Arc<Gate>> = OnceLock::new();
static ENGINE: OnceLock<Thread> = OnceLock::new();

fn wake() {
    if let Some(t) = ENGINE.get() {
        t.unpark();
    }
}

fn down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000 != 0 }
}

fn phys_mod(vk: u16) -> Option<PhysMod> {
    Some(match vk {
        v if v == VK_LSHIFT.0 => PhysMod::LShift,
        v if v == VK_RSHIFT.0 => PhysMod::RShift,
        v if v == VK_LCONTROL.0 => PhysMod::LCtrl,
        v if v == VK_RCONTROL.0 => PhysMod::RCtrl,
        v if v == VK_LMENU.0 => PhysMod::LAlt,
        v if v == VK_RMENU.0 => PhysMod::RAlt,
        v if v == VK_LWIN.0 => PhysMod::LWin,
        v if v == VK_RWIN.0 => PhysMod::RWin,
        _ => return None,
    })
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (Some(gate), true) = (GATE.get(), code == HC_ACTION as i32) else {
        return CallNextHookEx(None, code, wparam, lparam);
    };
    let started = Instant::now();
    let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    gate.touch(GetTickCount());
    let verdict = keyboard_event(gate, k);
    gate.record_hook_time(started.elapsed().as_micros() as u32);
    match verdict {
        Verdict::Swallow => LRESULT(1),
        Verdict::Pass => CallNextHookEx(None, code, wparam, lparam),
    }
}

fn keyboard_event(gate: &Gate, k: &KBDLLHOOKSTRUCT) -> Verdict {
    // Собственные нажатия исполнителя.
    if k.dwExtraInfo == MAGIC {
        return Verdict::Pass;
    }
    let up = k.flags.contains(LLKHF_UP);
    let injected = k.flags.contains(LLKHF_INJECTED) || k.flags.contains(LLKHF_LOWER_IL_INJECTED);
    if injected && !ACCEPT_INJECTED.load(Ordering::Relaxed) {
        // Ввод другой программы: слово из него собирать нельзя.
        if !up {
            gate.foreign_key();
            wake();
        }
        return Verdict::Pass;
    }
    let vk = k.vkCode as u16;
    if let Some(which) = phys_mod(vk) {
        // Во время перенабора Shift и Ctrl задерживаются вместе с остальными клавишами.
        return gate.modifier(which, !up, unsafe { GetTickCount() });
    }
    if vk == VK_CAPITAL.0 {
        return Verdict::Pass;
    }
    let scan = k.scanCode as u16;
    let extended = k.flags.contains(LLKHF_EXTENDED);
    if up {
        return gate.key_up(scan, extended);
    }
    let mut system = 0;
    if down(VK_SHIFT.0) {
        system |= Mods::SHIFT;
    }
    if down(VK_CONTROL.0) {
        system |= Mods::CTRL;
    }
    if down(VK_MENU.0) {
        system |= Mods::ALT;
    }
    if down(VK_LWIN.0) || down(VK_RWIN.0) {
        system |= Mods::WIN;
    }
    let caps_on = unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1 != 0;
    let verdict = gate.key_down(KeyInput {
        scan,
        vk: vk as u8,
        extended,
        tick: unsafe { GetTickCount() },
        system_mods: Mods(system),
        caps_on,
    });
    wake();
    verdict
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let (Some(gate), true) = (GATE.get(), code == HC_ACTION as i32) {
        let m = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        gate.touch(GetTickCount());
        // Движение мыши ничего не меняет; кнопки и колесо сбрасывают слово и отмену (FR-13).
        if wparam.0 as u32 != WM_MOUSEMOVE && m.dwExtraInfo != MAGIC {
            gate.mouse();
            wake();
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

struct Hooks {
    keyboard: Option<HHOOK>,
    mouse: Option<HHOOK>,
}

impl Hooks {
    fn install() -> Hooks {
        unsafe {
            let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
            Hooks {
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0).ok(),
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0).ok(),
            }
        }
    }

    fn remove(&mut self) {
        unsafe {
            if let Some(h) = self.keyboard.take() {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Some(h) = self.mouse.take() {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    }
}

pub struct HookThread {
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl HookThread {
    /// Запустить поток перехвата. `engine` — поток контроллера: его будят после каждого события.
    /// В процессе может быть только один перехват.
    pub fn start(gate: Arc<Gate>, engine: Thread) -> Result<HookThread, String> {
        if GATE.set(gate).is_err() || ENGINE.set(engine).is_err() {
            return Err("перехват клавиатуры уже запущен в этом процессе".into());
        }
        let (ready_tx, ready_rx) = channel::<Result<u32, String>>();
        let handle = std::thread::Builder::new()
            .name("ls-hook".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                // Очередь сообщений потока появляется после первого обращения к ней.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                // Потоку нельзя опаздывать: иначе Windows снимет перехват.
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let mut hooks = Hooks::install();
                if hooks.keyboard.is_none() {
                    hooks.remove();
                    let _ =
                        ready_tx.send(Err("Windows не дала поставить перехват клавиатуры".into()));
                    return;
                }
                // Сторож сравнивает время ввода в системе с последним событием перехвата: отсчёт
                // начинается с установки, иначе до первой клавиши перехват выглядел бы потерянным.
                let seen_now = || {
                    if let Some(gate) = GATE.get() {
                        gate.touch(GetTickCount());
                    }
                };
                seen_now();
                let _ = ready_tx.send(Ok(GetCurrentThreadId()));
                loop {
                    let got = GetMessageW(&mut msg, None, 0, 0);
                    if got.0 <= 0 || msg.message == WM_QUIT {
                        break;
                    }
                    match msg.message {
                        WM_REINSTALL => {
                            hooks.remove();
                            hooks = Hooks::install();
                            seen_now();
                        }
                        WM_DROP => hooks.remove(),
                        _ => {}
                    }
                }
                hooks.remove();
            })
            .map_err(|e| e.to_string())?;
        let thread_id = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "поток перехвата не запустился".to_string())??;
        Ok(HookThread {
            thread_id,
            handle: Some(handle),
        })
    }

    pub fn thread_id(&self) -> u32 {
        self.thread_id
    }
}

/// Попросить поток перехвата поставить перехват заново.
pub fn reinstall(thread_id: u32) {
    unsafe {
        let _ = PostThreadMessageW(thread_id, WM_REINSTALL, WPARAM(0), LPARAM(0));
    }
}

/// Снять перехват, как это молча делает Windows. Только для проверки сторожа.
pub fn drop_for_test(thread_id: u32) {
    unsafe {
        let _ = PostThreadMessageW(thread_id, WM_DROP, WPARAM(0), LPARAM(0));
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
