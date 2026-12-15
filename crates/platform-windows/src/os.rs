//! Windows для потока контроллера: окно с фокусом, раскладка, смена раскладки, нажатия клавиш
//! (ADR-008, ADR-028). Решений здесь нет: только вызовы системы.

use crate::context::ContextReader;
use crate::diaglog::DiagFile;
use crate::engine::{AppInfo, ContextRequest, DiagEvent, Focus, Guard, Os, Stroke};
use crate::gate::{Gate, PhysMod};
use crate::hook::{self, MAGIC};
use crate::inspect::Inspector;
use crate::tables::{hkl_of, parse_layout};
use crate::{apps, keyboards, klid};
use ls_core::layouts::scan;
use ls_core::types::{LayoutId, Millis};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetLastInputInfo, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, LASTINPUTINFO,
    VIRTUAL_KEY, VK_BACK, VK_DELETE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW,
    SendMessageTimeoutW, GUITHREADINFO, SMTO_ABORTIFHUNG, WM_INPUTLANGCHANGEREQUEST, WM_NULL,
};

/// Сколько ждать подтверждения раскладки от окна (в опытах M2 оно приходило за 5 мс).
const SWITCH_TIMEOUT: Duration = Duration::from_millis(300);
/// Сколько ждать чтения поля перед исправлением (ADR-013).
const GUARD_TIMEOUT: Duration = Duration::from_millis(30);

const LSHIFT: (u16, bool) = (0x2A, false);
const RSHIFT: (u16, bool) = (0x36, false);
const LCTRL: (u16, bool) = (0x1D, false);
const RCTRL: (u16, bool) = (0x1D, true);
const LALT: (u16, bool) = (0x38, false);
const LWIN: (u16, bool) = (0x5B, true);

pub struct WinOs {
    gate: Arc<Gate>,
    inspector: Inspector,
    reader: ContextReader,
    hook_thread: u32,
    diag: Option<DiagFile>,
    mod_settles: u32,
    sync: SyncStats,
    /// Самая долгая запись в журнал диагностики, мс.
    log_max_ms: u64,
}

/// Ожидания окна при перенаборе (`Os::sync`): сколько их было, сколько заняли и сколько не
/// дождались ответа.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub calls: u32,
    pub total_ms: u64,
    pub max_ms: u64,
    pub timeouts: u32,
}

fn hwnd(value: u64) -> HWND {
    HWND(value as usize as *mut core::ffi::c_void)
}

fn key(scan: u16, extended: bool, up: bool) -> INPUT {
    // Backspace и Delete подаются с кодом клавиши, как в опытах M2; буквы и знаки — только
    // скан-кодом, чтобы символ выбрала раскладка программы (ADR-028).
    let vk = match (scan, extended) {
        (scan::BACKSPACE, false) => VK_BACK,
        (scan::DELETE, true) => VK_DELETE,
        _ => VIRTUAL_KEY(0),
    };
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if vk.0 == 0 {
        flags |= KEYEVENTF_SCANCODE;
    }
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

impl WinOs {
    pub fn new(
        gate: Arc<Gate>,
        inspector: Inspector,
        reader: ContextReader,
        hook_thread: u32,
        diag: Option<DiagFile>,
    ) -> WinOs {
        WinOs {
            gate,
            inspector,
            reader,
            hook_thread,
            diag,
            mod_settles: 0,
            sync: SyncStats::default(),
            log_max_ms: 0,
        }
    }

    /// Служебная строка в журнал диагностики (готовый JSON без пользовательских данных).
    pub fn log_raw(&mut self, json: &str) {
        if let Some(d) = self.diag.as_mut() {
            let started = Instant::now();
            d.raw(json);
            self.log_max_ms = self.log_max_ms.max(started.elapsed().as_millis() as u64);
        }
    }

    /// Журнал включён, выключен или перенесён настройкой.
    pub fn set_diag(&mut self, diag: Option<DiagFile>) {
        self.diag = diag;
    }

    /// Самая долгая запись в журнал диагностики с прошлого вызова, мс.
    pub fn take_log_max_ms(&mut self) -> u64 {
        std::mem::take(&mut self.log_max_ms)
    }

    pub fn inspector_respawns(&self) -> u32 {
        self.inspector.respawns
    }

    /// Сколько раз пришлось заменить поток чтения текста у места ввода.
    pub fn reader_respawns(&self) -> u32 {
        self.reader.respawns
    }

    /// Сколько задержанных нажатий и отпусканий Shift и Ctrl подано после перенабора.
    pub fn mod_settles(&self) -> u32 {
        self.mod_settles
    }

    pub fn sync_stats(&self) -> SyncStats {
        self.sync
    }

    /// Собрать нажатие: модификаторы до клавиши, сама клавиша, модификаторы после.
    fn stroke_inputs(&self, stroke: Stroke) -> (Vec<INPUT>, Vec<INPUT>, Vec<INPUT>) {
        // Модификаторы приводятся к тем, с которыми клавиша была нажата. Отсчёт идёт от того, что
        // считает нажатым система. Во время перенабора Shift и Ctrl человека перехват
        // задерживает, поэтому между нашими нажатиями это состояние не меняется.
        let held = self.gate.sys_bits();
        let is = |m: PhysMod| held & m as u8 != 0;
        let mut before: Vec<INPUT> = Vec::with_capacity(4);
        let mut after: Vec<INPUT> = Vec::with_capacity(4);
        let mut fit = |want: bool, left: (PhysMod, (u16, bool)), right: (PhysMod, (u16, bool))| {
            let (l, r) = (is(left.0), is(right.0));
            if want && !l && !r {
                before.push(key(left.1 .0, left.1 .1, false));
                after.push(key(left.1 .0, left.1 .1, true));
            } else if !want {
                for (down, k) in [(l, left.1), (r, right.1)] {
                    if down {
                        before.push(key(k.0, k.1, true));
                        after.push(key(k.0, k.1, false));
                    }
                }
            }
        };
        fit(
            stroke.shift,
            (PhysMod::LShift, LSHIFT),
            (PhysMod::RShift, RSHIFT),
        );
        fit(
            stroke.ctrl,
            (PhysMod::LCtrl, LCTRL),
            (PhysMod::RCtrl, RCTRL),
        );
        // Alt и Win только добавляются: их одиночное отпускание открывает меню окна или «Пуск».
        if stroke.alt && !is(PhysMod::LAlt) && !is(PhysMod::RAlt) {
            before.push(key(LALT.0, LALT.1, false));
            after.push(key(LALT.0, LALT.1, true));
        }
        if stroke.win && !is(PhysMod::LWin) && !is(PhysMod::RWin) {
            before.push(key(LWIN.0, LWIN.1, false));
            after.push(key(LWIN.0, LWIN.1, true));
        }
        after.reverse();
        let main = vec![
            key(stroke.pos.scan, stroke.pos.extended, false),
            key(stroke.pos.scan, stroke.pos.extended, true),
        ];
        (before, main, after)
    }

    /// Сколько длились пробное и первое обращения к UI Automation, мс.
    pub fn inspector_warm_times(&self) -> (u64, u64) {
        self.inspector.warm_times()
    }
}

impl Os for WinOs {
    fn now(&self) -> Millis {
        unsafe { GetTickCount64() }
    }

    fn focus(&self) -> Option<Focus> {
        unsafe {
            let top = GetForegroundWindow();
            if top.is_invalid() {
                return None;
            }
            let mut pid = 0u32;
            let top_thread = GetWindowThreadProcessId(top, Some(&mut pid));
            if top_thread == 0 {
                return None;
            }
            let focus_of = |thread: u32| {
                let mut info = GUITHREADINFO {
                    cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                (GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid())
                    .then_some(info.hwndFocus)
            };
            // Запрос раскладки отправляется окну с фокусом, а не окну верхнего уровня (опыт S1).
            // Окно с фокусом может жить в другом потоке, чем окно верхнего уровня (встроенный
            // браузер, составные окна): поток 0 означает «тот, в котором сейчас фокус ввода».
            let field = focus_of(0).or_else(|| focus_of(top_thread)).unwrap_or(top);
            // Раскладка принадлежит потоку окна с фокусом: её читаем и подтверждаем по нему.
            let thread = match GetWindowThreadProcessId(field, None) {
                0 => top_thread,
                t => t,
            };
            Some(Focus {
                top: top.0 as usize as u64,
                field: field.0 as usize as u64,
                thread,
                pid,
            })
        }
    }

    fn focus_moves(&self) -> u64 {
        crate::watch::foreground_moves()
    }

    fn window_age(&self, top: u64) -> Option<Millis> {
        crate::watch::window_age(top, self.now())
    }

    fn layout(&self, focus: &Focus) -> Option<LayoutId> {
        let hkl = unsafe { GetKeyboardLayout(focus.thread) }.0 as usize as u32;
        (hkl != 0).then(|| LayoutId(klid::layout_id_text(hkl)))
    }

    fn app(&self, focus: &Focus) -> AppInfo {
        AppInfo {
            name: apps::name_of(focus.pid).unwrap_or_default(),
            elevated: keyboards::is_elevated(focus.pid),
        }
    }

    fn switch_layout(&mut self, focus: &Focus, to: &LayoutId) -> bool {
        let Some(target) = parse_layout(to) else {
            return false;
        };
        let current = |f: &Focus| unsafe { GetKeyboardLayout(f.thread) }.0 as usize as u32;
        if current(focus) == target {
            return true;
        }
        unsafe {
            if PostMessageW(
                Some(hwnd(focus.field)),
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0),
                LPARAM(hkl_of(target).0 as isize),
            )
            .is_err()
            {
                return false;
            }
        }
        let started = Instant::now();
        loop {
            if current(focus) == target {
                return true;
            }
            if started.elapsed() > SWITCH_TIMEOUT {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn tap(&mut self, stroke: Stroke) {
        let (mut inputs, main, after) = self.stroke_inputs(stroke);
        inputs.extend(main);
        inputs.extend(after);
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn sync(&mut self, focus: &Focus, limit_ms: u32) -> bool {
        let started = Instant::now();
        let mut result = 0usize;
        // Ответ приходит, когда поток окна закончил текущую работу и вернулся за сообщениями.
        let answered = unsafe {
            SendMessageTimeoutW(
                hwnd(focus.field),
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                limit_ms,
                Some(&mut result),
            )
        };
        let ms = started.elapsed().as_millis() as u64;
        self.sync.calls += 1;
        self.sync.total_ms += ms;
        self.sync.max_ms = self.sync.max_ms.max(ms);
        if answered.0 == 0 {
            self.sync.timeouts += 1;
        }
        answered.0 != 0
    }

    fn tap_split(&mut self, stroke: Stroke, focus: &Focus, limit_ms: u32) {
        let (before, main, after) = self.stroke_inputs(stroke);
        for part in [before, main, after] {
            if part.is_empty() {
                continue;
            }
            unsafe {
                SendInput(&part, std::mem::size_of::<INPUT>() as i32);
            }
            self.sync(focus, limit_ms);
        }
    }

    fn settle_mods(&mut self) {
        let (press, lift) = self.gate.settle_mods();
        if press | lift == 0 {
            return;
        }
        let mut inputs: Vec<INPUT> = Vec::with_capacity(4);
        for (which, k) in [
            (PhysMod::LShift, LSHIFT),
            (PhysMod::RShift, RSHIFT),
            (PhysMod::LCtrl, LCTRL),
            (PhysMod::RCtrl, RCTRL),
        ] {
            if lift & which as u8 != 0 {
                inputs.push(key(k.0, k.1, true));
            } else if press & which as u8 != 0 {
                inputs.push(key(k.0, k.1, false));
            }
        }
        self.mod_settles += inputs.len() as u32;
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn pause(&mut self, ms: u32) {
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(u64::from(ms)));
        }
    }

    fn guard(&mut self, _focus: &Focus) -> Guard {
        self.inspector.guard(GUARD_TIMEOUT)
    }

    fn inspect(&mut self, _focus: &Focus, token: u64) {
        self.inspector.probe(token);
    }

    fn last_input_tick(&self) -> u32 {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            info.dwTime
        } else {
            self.gate.last_seen()
        }
    }

    fn reinstall_hooks(&mut self) {
        hook::reinstall(self.hook_thread);
    }

    fn log(&mut self, ev: &DiagEvent) {
        if let Some(d) = self.diag.as_mut() {
            let started = Instant::now();
            d.write(unsafe { GetTickCount64() }, ev);
            self.log_max_ms = self.log_max_ms.max(started.elapsed().as_millis() as u64);
        }
    }

    fn read_context(&mut self, focus: &Focus, req: ContextRequest) {
        self.reader.read(focus, req);
    }

    fn log_line(&mut self, json: &str) {
        self.log_raw(json);
    }
}
