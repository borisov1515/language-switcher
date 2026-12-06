//! ls-spike — одноразовый инструмент для опытов M2 (S1, S2, S4). Не продуктовый код.
//!
//! Команды:
//!   ls-spike layouts                       установленные раскладки и раскладка активного окна
//!   ls-spike fg                            активное окно, поле фокуса, раскладка
//!   ls-spike switch <post|postfocus> <hkl> сменить раскладку активного окна и измерить (S1)
//!   ls-spike read                          элемент в фокусе через UIA: тип, пароль, текст (S3/S4)
//!   ls-spike context                       видимый текст активного окна через UIA и время (S4)
//!   ls-spike activate <часть заголовка>     вывести окно на передний план (для стенда)
//!   ls-spike inject <n> <текст> [pace_ms]  n×Backspace и текст Unicode-пакетами SendInput (как агент), без хука
//!   ls-spike injectscan <method> <hkl> <клавиши US> [pace_ms]  сменить раскладку и подать скан-коды (без хука)
//!   ls-spike sel                           выделение и признак пароля в поле с фокусом (S3, S6)
//!   ls-spike agent <post|postfocus> <log> [pace_ms] [uni|scan] [none|del|skip|pass]
//!       uni: текст символами Unicode; scan: сначала смена раскладки, затем те же клавиши скан-кодами
//!   (старая строка) ls-spike agent <post|postfocus> <log> [pace_ms]  хук + перенабор слова по пробелу + отмена Backspace (S2)
//!
//! ВНИМАНИЕ: agent пишет набранные слова в журнал. Только для тестовой ВМ с искусственным текстом.

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{Result, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const MAGIC: usize = 0x4C53_5350; // пометка собственных событий ("LSSP")

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    match cmd {
        "layouts" => cmd_layouts(),
        "fg" => cmd_fg(),
        "switch" => cmd_switch(&args[2], parse_hkl(&args[3])),
        "read" => cmd_read(),
        "context" => cmd_context(),
        "agent" => {
            PACE_MS.store(
                args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0),
                Ordering::Relaxed,
            );
            SCAN_MODE.store(
                args.get(5).map(|s| s == "scan").unwrap_or(false),
                Ordering::Relaxed,
            );
            // guard: none | del | skip | pass — что делать, если в поле есть выделение (подсказка автодополнения);
            // при любом значении, кроме none, поле пароля не исправляется.
            // pass: выделение не читаем; разделитель уходит в поле первым (он сам заменяет выделение),
            // затем стирается слово вместе с ним.
            let g = match args.get(6).map(String::as_str) {
                Some("del") => 1,
                Some("skip") => 2,
                Some("pass") => 3,
                _ => 0,
            };
            GUARD.store(g, Ordering::Relaxed);
            cmd_agent(&args[2], &args[3])
        }
        "sel" => cmd_sel(),
        "activate" => cmd_activate(&args[2]),
        "injectscan" => {
            PACE_MS.store(
                args.get(5).and_then(|s| s.parse().ok()).unwrap_or(0),
                Ordering::Relaxed,
            );
            cmd_injectscan(&args[2], parse_hkl(&args[3]), &args[4])
        }
        "inject" => {
            PACE_MS.store(
                args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0),
                Ordering::Relaxed,
            );
            cmd_inject(args[2].parse().unwrap_or(0), &args[3])
        }
        _ => {
            eprintln!("usage: ls-spike layouts|fg|switch <method> <hkl>|read|context|agent <method> <log>");
            Ok(())
        }
    }
}

// ---------- общие вспомогательные функции ----------

fn parse_hkl(s: &str) -> HKL {
    let v = usize::from_str_radix(s.trim_start_matches("0x"), 16).expect("hkl hex");
    HKL(v as *mut _)
}

fn hkl_hex(h: HKL) -> String {
    format!("{:08X}", h.0 as usize as u32)
}

fn lang_of(h: HKL) -> &'static str {
    match (h.0 as usize as u32) & 0x3FF {
        0x09 => "en",
        0x19 => "ru",
        0x22 => "uk",
        _ => "??",
    }
}

fn installed_layouts() -> Vec<HKL> {
    unsafe {
        let n = GetKeyboardLayoutList(None);
        let mut v = vec![HKL::default(); n as usize];
        GetKeyboardLayoutList(Some(&mut v));
        v
    }
}

struct Fg {
    hwnd: HWND,
    focus: HWND,
    tid: u32,
    pid: u32,
}

fn foreground() -> Fg {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut gi = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let focus = if GetGUIThreadInfo(tid, &mut gi).is_ok() && !gi.hwndFocus.is_invalid() {
            gi.hwndFocus
        } else {
            hwnd
        };
        Fg {
            hwnd,
            focus,
            tid,
            pid,
        }
    }
}

fn fg_layout(fg: &Fg) -> HKL {
    unsafe { GetKeyboardLayout(fg.tid) }
}

fn exe_name(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        full.rsplit('\\').next().unwrap_or("").to_string()
    }
}

fn class_of(h: HWND) -> String {
    unsafe {
        let mut b = [0u16; 128];
        let n = GetClassNameW(h, &mut b);
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
}

fn title_of(h: HWND) -> String {
    unsafe {
        let mut b = [0u16; 2048];
        let n = GetWindowTextW(h, &mut b);
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
}

fn jesc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// Запрос смены раскладки активного окна. Возвращает (успех, миллисекунды до подтверждения).
fn switch_layout(method: &str, target: HKL, timeout_ms: u64) -> (bool, u128) {
    let fg = foreground();
    let dest = if method == "postfocus" {
        fg.focus
    } else {
        fg.hwnd
    };
    let t0 = Instant::now();
    unsafe {
        let _ = PostMessageW(
            dest,
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(target.0 as isize),
        );
    }
    loop {
        if fg_layout(&foreground()) == target {
            return (true, t0.elapsed().as_millis());
        }
        if t0.elapsed() > Duration::from_millis(timeout_ms) {
            return (false, t0.elapsed().as_millis());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ---------- простые команды ----------

fn cmd_layouts() -> Result<()> {
    let fg = foreground();
    let list: Vec<String> = installed_layouts()
        .iter()
        .map(|h| format!("\"{}:{}\"", hkl_hex(*h), lang_of(*h)))
        .collect();
    println!(
        "{{\"installed\":[{}],\"foreground\":\"{}\"}}",
        list.join(","),
        hkl_hex(fg_layout(&fg))
    );
    Ok(())
}

fn cmd_fg() -> Result<()> {
    let fg = foreground();
    println!(
        "{{\"exe\":\"{}\",\"title\":\"{}\",\"class\":\"{}\",\"focus_class\":\"{}\",\"layout\":\"{}\"}}",
        jesc(&exe_name(fg.pid)),
        jesc(&title_of(fg.hwnd)),
        jesc(&class_of(fg.hwnd)),
        jesc(&class_of(fg.focus)),
        hkl_hex(fg_layout(&fg))
    );
    Ok(())
}

fn cmd_switch(method: &str, target: HKL) -> Result<()> {
    let fg = foreground();
    let before = fg_layout(&fg);
    let (ok, ms) = switch_layout(method, target, 1000);
    println!(
        "{{\"exe\":\"{}\",\"focus_class\":\"{}\",\"method\":\"{}\",\"before\":\"{}\",\"requested\":\"{}\",\"after\":\"{}\",\"ok\":{},\"ms\":{}}}",
        jesc(&exe_name(fg.pid)),
        jesc(&class_of(fg.focus)),
        method,
        hkl_hex(before),
        hkl_hex(target),
        hkl_hex(fg_layout(&foreground())),
        ok,
        ms
    );
    Ok(())
}

unsafe extern "system" fn enum_proc(h: HWND, lp: LPARAM) -> BOOL {
    let ctx = &mut *(lp.0 as *mut (String, Option<HWND>));
    if IsWindowVisible(h).as_bool() && title_of(h).to_lowercase().contains(&ctx.0) {
        ctx.1 = Some(h);
        return FALSE;
    }
    TRUE
}

fn cmd_activate(substr: &str) -> Result<()> {
    let mut ctx: (String, Option<HWND>) = (substr.to_lowercase(), None);
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize));
        let Some(h) = ctx.1 else {
            println!("{{\"ok\":false,\"error\":\"window not found\"}}");
            return Ok(());
        };
        // Раньше здесь был «тап» Alt, но он переводит окно в режим меню (Notepad уводит фокус на «File»)
        // и портит опыт. Теперь: присоединиться к потоку активного окна и вызвать SetForegroundWindow.
        let cur = GetForegroundWindow();
        let cur_tid = GetWindowThreadProcessId(cur, None);
        let me = GetCurrentThreadId();
        let attached =
            cur_tid != 0 && cur_tid != me && AttachThreadInput(me, cur_tid, true).as_bool();
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        // Безобидный «ввод» (F24 никуда не привязан): процесс «получил последнее событие ввода»,
        // и Windows разрешает смену активного окна. Не Alt: Alt включает режим меню.
        let f24 = [inp_vk(VK_F24, false), inp_vk(VK_F24, true)];
        SendInput(&f24, std::mem::size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(h);
        if attached {
            let _ = AttachThreadInput(me, cur_tid, false);
        }
        std::thread::sleep(Duration::from_millis(300));
        let ok = GetForegroundWindow() == h;
        println!("{{\"ok\":{},\"title\":\"{}\"}}", ok, jesc(&title_of(h)));
    }
    Ok(())
}

/// Диагностика S2: n×Backspace и текст Unicode-пакетами, ровно как это делает агент, но без хука.
fn cmd_inject(backspaces: usize, text: &str) -> Result<()> {
    let t0 = Instant::now();
    let n = send_retype(backspaces, text);
    println!(
        "{{\"inputs_sent\":{},\"total_ms\":{}}}",
        n,
        t0.elapsed().as_millis()
    );
    Ok(())
}

// ---------- UIA: чтение поля и контекста ----------

fn uia() -> Result<IUIAutomation> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }
}

/// Сведения о поле в фокусе для защиты: (пароль, длина выделения в знаках или -1 если неизвестно, откуда узнали).
fn inspect_focus(uia: &IUIAutomation) -> (bool, i32, &'static str) {
    unsafe {
        let Ok(el) = uia.GetFocusedElement() else {
            return (false, -1, "no_focus");
        };
        let is_pw = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
        if is_pw {
            return (true, -1, "password");
        }
        if let Ok(tp) = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
            if let Ok(arr) = tp.GetSelection() {
                let n = arr.Length().unwrap_or(0);
                let mut len = 0;
                for i in 0..n {
                    if let Ok(r) = arr.GetElement(i) {
                        len += r
                            .GetText(500)
                            .map(|b| b.to_string().chars().count() as i32)
                            .unwrap_or(0);
                    }
                }
                return (false, len, "text_pattern");
            }
            return (false, -1, "text_pattern_no_selection_api");
        }
        (false, -1, "no_text_pattern")
    }
}

/// Диагностика: выделение и признак пароля в поле с фокусом (S6, S3).
fn cmd_sel() -> Result<()> {
    let t0 = Instant::now();
    let uia = uia()?;
    let t1 = Instant::now();
    let (pw, len, src) = inspect_focus(&uia);
    let first_ms = t1.elapsed().as_micros();
    let t2 = Instant::now();
    let _ = inspect_focus(&uia);
    let fg = foreground();
    println!(
        "{{\"exe\":\"{}\",\"focus_class\":\"{}\",\"is_password\":{},\"selection_len\":{},\"source\":\"{}\",\"first_call_us\":{},\"second_call_us\":{},\"total_ms\":{}}}",
        jesc(&exe_name(fg.pid)),
        jesc(&class_of(fg.focus)),
        pw,
        len,
        src,
        first_ms,
        t2.elapsed().as_micros(),
        t0.elapsed().as_millis()
    );
    Ok(())
}

fn cmd_read() -> Result<()> {
    let t0 = Instant::now();
    let uia = uia()?;
    unsafe {
        let el = uia.GetFocusedElement()?;
        let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
        let class = el
            .CurrentClassName()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let ctype = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
        let is_pw = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
        let mut source = "none";
        let mut text = String::new();
        if !is_pw {
            if let Ok(vp) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            {
                if let Ok(v) = vp.CurrentValue() {
                    text = v.to_string();
                    source = "value";
                }
            }
            if source == "none" {
                if let Ok(tp) =
                    el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                {
                    if let Ok(r) = tp.DocumentRange() {
                        if let Ok(v) = r.GetText(4000) {
                            text = v.to_string();
                            source = "text";
                        }
                    }
                }
            }
        }
        println!(
            "{{\"control_type\":{},\"class\":\"{}\",\"name\":\"{}\",\"is_password\":{},\"source\":\"{}\",\"text\":\"{}\",\"ms\":{}}}",
            ctype,
            jesc(&class),
            jesc(&name),
            is_pw,
            source,
            jesc(&text),
            t0.elapsed().as_millis()
        );
    }
    Ok(())
}

fn cmd_context() -> Result<()> {
    let t0 = Instant::now();
    let uia = uia()?;
    let fg = foreground();
    unsafe {
        let root = uia.ElementFromHandle(fg.hwnd)?;
        // Нижняя граница «переписки» — верх поля ввода в фокусе (если известен).
        let focus_top = uia
            .GetFocusedElement()
            .and_then(|f| f.CurrentBoundingRectangle())
            .map(|r| r.top)
            .unwrap_or(i32::MAX);
        let cache = uia.CreateCacheRequest()?;
        cache.AddProperty(UIA_NamePropertyId)?;
        cache.AddProperty(UIA_ControlTypePropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.AddProperty(UIA_IsOffscreenPropertyId)?;
        let cond = uia.CreateTrueCondition()?;
        let t1 = Instant::now();
        let all = root.FindAllBuildCache(TreeScope_Descendants, &cond, &cache)?;
        let find_ms = t1.elapsed().as_millis();
        let n = all.Length()?;
        let (mut total, mut above) = (String::new(), String::new());
        let mut text_elems = 0;
        for i in 0..n {
            let e = all.GetElement(i)?;
            let ct = e.CachedControlType().map(|c| c.0).unwrap_or(0);
            if ct != UIA_TextControlTypeId.0 {
                continue;
            }
            if e.CachedIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                continue;
            }
            let name = e.CachedName().map(|b| b.to_string()).unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            text_elems += 1;
            total.push_str(&name);
            total.push('\n');
            if let Ok(r) = e.CachedBoundingRectangle() {
                if r.bottom <= focus_top {
                    above.push_str(&name);
                    above.push('\n');
                }
            }
        }
        let tail: String = {
            let chars: Vec<char> = above.chars().collect();
            chars[chars.len().saturating_sub(600)..].iter().collect()
        };
        println!(
            "{{\"exe\":\"{}\",\"elements\":{},\"text_elements\":{},\"chars_total\":{},\"chars_above_input\":{},\"find_ms\":{},\"total_ms\":{},\"tail_above_input\":\"{}\"}}",
            jesc(&exe_name(fg.pid)),
            n,
            text_elems,
            total.chars().count(),
            above.chars().count(),
            find_ms,
            t0.elapsed().as_millis(),
            jesc(&tail)
        );
    }
    Ok(())
}

// ---------- агент: хук + перенабор (S2) ----------

#[derive(Clone, Copy)]
struct Key {
    scan: u32,
    upper: bool, // Shift xor Caps в момент нажатия
}

enum Job {
    Fix {
        keys: Vec<Key>,
        from: HKL,
        to: HKL,
        typed: String,
        fixed: String,
    },
    Undo {
        keys: Vec<Key>,
        typed: String,
        fixed: String,
        back_to: HKL,
    },
}

struct LastFix {
    keys: Vec<Key>,
    typed: String,
    fixed: String,
    from: HKL,
    hwnd: isize,
}

#[derive(Default)]
struct State {
    buf: Vec<Key>,
    buf_hwnd: isize,
    queued: Vec<Key>,             // нажатия пользователя во время перенабора
    swallowed_down: HashSet<u32>, // чьи отпускания тоже надо проглотить
    last_fix: Option<LastFix>,
    tables: HashMap<usize, HashMap<(u32, bool), char>>, // hkl -> (scan, upper) -> символ
    tx: Option<Sender<Job>>,
}

// HKL — это просто число-идентификатор; передавать между потоками безопасно.
unsafe impl Send for State {}
unsafe impl Send for Job {}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);
static METHOD: OnceLock<String> = OnceLock::new();
/// Пауза (мс) между нажатиями при перенаборе; 0 — всё одним SendInput (как было в первой версии).
static PACE_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Режим подачи: false — Unicode-символы, true — смена раскладки и скан-коды исходных клавиш.
static SCAN_MODE: AtomicBool = AtomicBool::new(false);
/// Защита перед исправлением: 0 — нет, 1 — убрать выделение клавишей Delete, 2 — не исправлять при выделении.
static GUARD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static LOG: OnceLock<Mutex<std::fs::File>> = OnceLock::new();

fn log_line(s: String) {
    if let Some(f) = LOG.get() {
        let mut f = f.lock().unwrap();
        let _ = writeln!(f, "{s}");
        let _ = f.flush();
    }
}

fn dict(lang: &str) -> &'static [&'static str] {
    match lang {
        "ru" => &[
            "привет",
            "спасибо",
            "как",
            "дела",
            "мир",
            "хорошо",
            "что",
            "это",
            "сегодня",
            "работа",
            "тест",
        ],
        "uk" => &[
            "привіт",
            "дякую",
            "як",
            "справи",
            "світ",
            "добре",
            "що",
            "це",
            "сьогодні",
            "їжа",
        ],
        "en" => &[
            "hello", "thanks", "world", "how", "are", "you", "test", "the", "this", "today", "work",
        ],
        _ => &[],
    }
}

/// Клавиши буквенного блока (скан-коды набора 1), включая знаки, которые в кириллице — буквы.
fn is_typing_scan(scan: u32) -> bool {
    matches!(scan, 0x02..=0x0D | 0x10..=0x1B | 0x1E..=0x29 | 0x2B..=0x35)
}

fn build_table(hkl: HKL) -> HashMap<(u32, bool), char> {
    let mut t = HashMap::new();
    unsafe {
        for scan in 0x02u32..=0x35 {
            if !is_typing_scan(scan) {
                continue;
            }
            let vk = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, hkl);
            if vk == 0 {
                continue;
            }
            for upper in [false, true] {
                let mut ks = [0u8; 256];
                if upper {
                    ks[VK_SHIFT.0 as usize] = 0x80;
                }
                let mut out = [0u16; 8];
                // флаг 4: не менять состояние клавиатуры (Windows 10 1607+)
                let n = ToUnicodeEx(vk, scan, &ks, &mut out, 4, hkl);
                if n == 1 {
                    if let Some(c) = char::from_u32(out[0] as u32) {
                        t.insert((scan, upper), c);
                    }
                }
            }
        }
    }
    t
}

fn render(
    tables: &HashMap<usize, HashMap<(u32, bool), char>>,
    hkl: HKL,
    keys: &[Key],
) -> Option<String> {
    let t = tables.get(&(hkl.0 as usize))?;
    keys.iter()
        .map(|k| t.get(&(k.scan, k.upper)).copied())
        .collect()
}

fn is_word(lang: &str, s: &str) -> bool {
    let low = s.to_lowercase();
    dict(lang).iter().any(|w| *w == low)
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wp.0 as u32 != WM_MOUSEMOVE {
        if let Ok(mut st) = STATE.get().unwrap().try_lock() {
            st.buf.clear();
            st.last_fix = None;
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn kbd_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        return CallNextHookEx(None, code, wp, lp);
    }
    let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
    if k.dwExtraInfo == MAGIC {
        return CallNextHookEx(None, code, wp, lp);
    }
    let down = wp.0 as u32 == WM_KEYDOWN || wp.0 as u32 == WM_SYSKEYDOWN;
    let vk = VIRTUAL_KEY(k.vkCode as u16);
    let scan = k.scanCode;
    let mut st = STATE.get().unwrap().lock().unwrap();

    if !down {
        if st.swallowed_down.remove(&scan) {
            return LRESULT(1);
        }
        return CallNextHookEx(None, code, wp, lp);
    }

    let is_mod = matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CAPITAL
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    );
    let chord = key_down(VK_CONTROL) || key_down(VK_MENU) || key_down(VK_LWIN) || key_down(VK_RWIN);
    let upper = key_down(VK_SHIFT) ^ ((GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0);

    // Идёт перенабор: задержать нажатия пользователя, они будут впечатаны после него.
    if BUSY.load(Ordering::SeqCst) {
        if is_mod {
            return CallNextHookEx(None, code, wp, lp);
        }
        if !chord && (is_typing_scan(scan) || vk == VK_SPACE) {
            st.queued.push(Key { scan, upper });
            st.swallowed_down.insert(scan);
            return LRESULT(1);
        }
        return CallNextHookEx(None, code, wp, lp);
    }
    if is_mod {
        return CallNextHookEx(None, code, wp, lp);
    }

    let fg = foreground();
    let hwnd_id = fg.focus.0 as isize;
    if st.buf_hwnd != hwnd_id {
        st.buf.clear();
        st.last_fix = None;
        st.buf_hwnd = hwnd_id;
    }

    // Отмена: Backspace сразу после исправления.
    if vk == VK_BACK && !chord {
        if let Some(lf) = st.last_fix.take() {
            if lf.hwnd == hwnd_id {
                BUSY.store(true, Ordering::SeqCst);
                st.swallowed_down.insert(scan);
                st.buf.clear();
                let _ = st.tx.as_ref().unwrap().send(Job::Undo {
                    keys: lf.keys,
                    typed: lf.typed,
                    fixed: lf.fixed,
                    back_to: lf.from,
                });
                return LRESULT(1);
            }
        }
        st.buf.pop();
        return CallNextHookEx(None, code, wp, lp);
    }
    st.last_fix = None;

    if chord {
        st.buf.clear();
        return CallNextHookEx(None, code, wp, lp);
    }
    if is_typing_scan(scan) {
        st.buf.push(Key { scan, upper });
        return CallNextHookEx(None, code, wp, lp);
    }
    if vk == VK_SPACE && st.buf.len() >= 2 {
        let cur = fg_layout(&fg);
        let keys = std::mem::take(&mut st.buf);
        if let Some(typed) = render(&st.tables, cur, &keys) {
            if !is_word(lang_of(cur), &typed) {
                let mut hit: Option<(HKL, String)> = None;
                let mut hits = 0;
                for h in installed_layouts() {
                    if h == cur {
                        continue;
                    }
                    if let Some(c) = render(&st.tables, h, &keys) {
                        if is_word(lang_of(h), &c) {
                            hits += 1;
                            hit = Some((h, c));
                        }
                    }
                }
                if hits == 1 {
                    let (to, fixed) = hit.unwrap();
                    BUSY.store(true, Ordering::SeqCst);
                    st.swallowed_down.insert(scan);
                    st.last_fix = Some(LastFix {
                        keys: keys.clone(),
                        typed: typed.clone(),
                        fixed: fixed.clone(),
                        from: cur,
                        hwnd: hwnd_id,
                    });
                    let _ = st.tx.as_ref().unwrap().send(Job::Fix {
                        keys,
                        from: cur,
                        to,
                        typed,
                        fixed,
                    });
                    return LRESULT(1); // пробел проглочен, его напечатает исполнитель
                }
            }
        }
        return CallNextHookEx(None, code, wp, lp);
    }
    st.buf.clear();
    CallNextHookEx(None, code, wp, lp)
}

fn inp_vk(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn inp_uni(u: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: u,
                dwFlags: if up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn send_retype(backspaces: usize, text: &str) -> u32 {
    let mut v = Vec::new();
    for _ in 0..backspaces {
        v.push(inp_vk(VK_BACK, false));
        v.push(inp_vk(VK_BACK, true));
    }
    for u in text.encode_utf16() {
        v.push(inp_uni(u, false));
        v.push(inp_uni(u, true));
    }
    if v.is_empty() {
        return 0;
    }
    let pace = PACE_MS.load(Ordering::Relaxed);
    if pace == 0 {
        return unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32) };
    }
    // Темп: по одному нажатию (down+up) с паузой — проверка гипотезы, что Notepad путает символы при пакетной подаче.
    let mut sent = 0;
    for pair in v.chunks(2) {
        sent += unsafe { SendInput(pair, std::mem::size_of::<INPUT>() as i32) };
        std::thread::sleep(Duration::from_millis(pace as u64));
    }
    sent
}

fn inp_scan(scan: u32, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan as u16,
                dwFlags: if up {
                    KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_SCANCODE
                },
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

/// Подать клавиши скан-кодами (символ определит раскладка окна). Заглавные — через Shift.
/// Упрощение опыта: состояние Caps Lock не учитывается.
fn send_scans(keys: &[Key], trailing_space: bool) -> u32 {
    let mut groups: Vec<Vec<INPUT>> = Vec::new();
    for k in keys {
        let mut g = Vec::new();
        if k.upper && k.scan != 0x39 {
            g.push(inp_scan(0x2A, false));
        }
        g.push(inp_scan(k.scan, false));
        g.push(inp_scan(k.scan, true));
        if k.upper && k.scan != 0x39 {
            g.push(inp_scan(0x2A, true));
        }
        groups.push(g);
    }
    if trailing_space {
        groups.push(vec![inp_scan(0x39, false), inp_scan(0x39, true)]);
    }
    let pace = PACE_MS.load(Ordering::Relaxed);
    let size = std::mem::size_of::<INPUT>() as i32;
    if pace == 0 {
        let flat: Vec<INPUT> = groups.into_iter().flatten().collect();
        if flat.is_empty() {
            return 0;
        }
        return unsafe { SendInput(&flat, size) };
    }
    let mut sent = 0;
    for g in groups {
        sent += unsafe { SendInput(&g, size) };
        std::thread::sleep(Duration::from_millis(pace as u64));
    }
    sent
}

fn us_scan(c: char) -> Option<u32> {
    const ROWS: [(&str, u32); 4] = [
        ("1234567890-=", 0x02),
        ("qwertyuiop[]", 0x10),
        ("asdfghjkl;'`", 0x1E),
        ("\\zxcvbnm,./", 0x2B),
    ];
    if c == ' ' {
        return Some(0x39);
    }
    for (row, base) in ROWS {
        if let Some(i) = row.chars().position(|x| x == c) {
            return Some(base + i as u32);
        }
    }
    None
}

/// Диагностика без хука: сменить раскладку активного окна и подать клавиши скан-кодами.
fn cmd_injectscan(method: &str, target: HKL, us_keys: &str) -> Result<()> {
    let t0 = Instant::now();
    let (ok, sw_ms) = switch_layout(method, target, 300);
    let keys: Vec<Key> = us_keys
        .chars()
        .filter_map(|c| {
            let low = c.to_ascii_lowercase();
            us_scan(low).map(|scan| Key {
                scan,
                upper: c.is_ascii_uppercase(),
            })
        })
        .collect();
    let sent = send_scans(&keys, false);
    println!(
        "{{\"switch_ok\":{},\"switch_ms\":{},\"keys\":{},\"inputs_sent\":{},\"pace_ms\":{},\"total_ms\":{}}}",
        ok,
        sw_ms,
        keys.len(),
        sent,
        PACE_MS.load(Ordering::Relaxed),
        t0.elapsed().as_millis()
    );
    Ok(())
}

/// Впечатать задержанные нажатия пользователя символами целевой раскладки и снять BUSY.
fn flush_queue(target: HKL) -> usize {
    let mut total = 0;
    loop {
        let (keys, text) = {
            let mut st = STATE.get().unwrap().lock().unwrap();
            if st.queued.is_empty() {
                BUSY.store(false, Ordering::SeqCst);
                return total;
            }
            let keys = std::mem::take(&mut st.queued);
            let t = st.tables.get(&(target.0 as usize));
            let text: String = keys
                .iter()
                .map(|k| {
                    if k.scan == 0x39 {
                        ' '
                    } else {
                        t.and_then(|t| t.get(&(k.scan, k.upper)).copied())
                            .unwrap_or('?')
                    }
                })
                .collect();
            (keys, text)
        };
        total += keys.len();
        if SCAN_MODE.load(Ordering::Relaxed) {
            send_scans(&keys, false);
        } else {
            send_retype(0, &text);
        }
    }
}

fn worker(rx: std::sync::mpsc::Receiver<Job>) {
    let method = METHOD.get().unwrap().clone();
    let guard = GUARD.load(Ordering::Relaxed);
    let uia_client = if guard != 0 { uia().ok() } else { None };
    for job in rx {
        let fg = foreground();
        let exe = exe_name(fg.pid);
        let t0 = Instant::now();
        // Защита (S3, S6): пароль не трогаем; выделение (подсказка автодополнения) убираем или пропускаем слово.
        let mut pre_delete = false;
        if let (Some(u), Job::Fix { from, typed, .. }) = (&uia_client, &job) {
            let (pw, sel, src) = inspect_focus(u);
            let guard_us = t0.elapsed().as_micros();
            let skip = pw || (sel > 0 && guard == 2);
            if skip {
                STATE.get().unwrap().lock().unwrap().last_fix = None;
                send_scans(&[], true); // вернуть проглоченный пробел
                let queued = flush_queue(*from);
                log_line(format!(
                    "{{\"event\":\"skip\",\"exe\":\"{}\",\"reason\":\"{}\",\"typed_len\":{},\"selection_len\":{},\"source\":\"{}\",\"guard_us\":{},\"queued_keys\":{}}}",
                    jesc(&exe), if pw { "password" } else { "selection" }, typed.chars().count(), sel, src, guard_us, queued
                ));
                continue;
            }
            if sel > 0 && guard == 1 {
                pre_delete = true;
            }
            log_line(format!(
                "{{\"event\":\"guard\",\"exe\":\"{}\",\"selection_len\":{},\"source\":\"{}\",\"guard_us\":{},\"pre_delete\":{}}}",
                jesc(&exe), sel, src, guard_us, pre_delete
            ));
        }
        if pre_delete {
            let del = [inp_vk(VK_DELETE, false), inp_vk(VK_DELETE, true)];
            unsafe { SendInput(&del, std::mem::size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(
                PACE_MS.load(Ordering::Relaxed).max(3) as u64,
            ));
        }
        match job {
            Job::Fix {
                keys,
                from,
                to,
                typed,
                fixed,
            } => {
                let scan_mode = SCAN_MODE.load(Ordering::Relaxed);
                let (sent, send_us, ok, sw_ms);
                if scan_mode {
                    // Сначала стереть и сменить раскладку, затем те же клавиши скан-кодами.
                    let s1 = if guard == 3 {
                        // Разделитель первым: он заменяет выделенный хвост подсказки, потом стираем слово и его.
                        let s0 = send_scans(&[], true);
                        std::thread::sleep(Duration::from_millis(
                            PACE_MS.load(Ordering::Relaxed).max(3) as u64,
                        ));
                        s0 + send_retype(keys.len() + 1, "")
                    } else {
                        send_retype(keys.len(), "")
                    };
                    let r = switch_layout(&method, to, 300);
                    ok = r.0;
                    sw_ms = r.1;
                    sent = s1 + send_scans(&keys, true);
                    send_us = t0.elapsed().as_micros();
                } else {
                    sent = send_retype(keys.len(), &format!("{fixed} "));
                    send_us = t0.elapsed().as_micros();
                    let r = switch_layout(&method, to, 300);
                    ok = r.0;
                    sw_ms = r.1;
                }
                let queued = flush_queue(to);
                log_line(format!(
                    "{{\"event\":\"fix\",\"exe\":\"{}\",\"focus_class\":\"{}\",\"typed\":\"{}\",\"fixed\":\"{}\",\"from\":\"{}\",\"to\":\"{}\",\"inputs_sent\":{},\"send_us\":{},\"switch_method\":\"{}\",\"switch_ok\":{},\"switch_ms\":{},\"queued_keys\":{},\"total_ms\":{},\"mode\":\"{}\",\"pace_ms\":{}}}",
                    jesc(&exe), jesc(&class_of(fg.focus)), jesc(&typed), jesc(&fixed), hkl_hex(from), hkl_hex(to), sent, send_us, method, ok, sw_ms, queued, t0.elapsed().as_millis(), if scan_mode { "scan" } else { "uni" }, PACE_MS.load(Ordering::Relaxed)
                ));
            }
            Job::Undo {
                keys,
                typed,
                fixed,
                back_to,
            } => {
                let (sent, ok, sw_ms);
                if SCAN_MODE.load(Ordering::Relaxed) {
                    let s1 = send_retype(fixed.chars().count() + 1, "");
                    let r = switch_layout(&method, back_to, 300);
                    ok = r.0;
                    sw_ms = r.1;
                    sent = s1 + send_scans(&keys, true);
                } else {
                    sent = send_retype(fixed.chars().count() + 1, &format!("{typed} "));
                    let r = switch_layout(&method, back_to, 300);
                    ok = r.0;
                    sw_ms = r.1;
                }
                let queued = flush_queue(back_to);
                log_line(format!(
                    "{{\"event\":\"undo\",\"exe\":\"{}\",\"restored\":\"{}\",\"removed\":\"{}\",\"inputs_sent\":{},\"switch_ok\":{},\"switch_ms\":{},\"queued_keys\":{},\"total_ms\":{}}}",
                    jesc(&exe), jesc(&typed), jesc(&fixed), sent, ok, sw_ms, queued, t0.elapsed().as_millis()
                ));
            }
        }
    }
}

fn cmd_agent(method: &str, log: &str) -> Result<()> {
    METHOD.set(method.to_string()).ok();
    let f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .expect("log file");
    LOG.set(Mutex::new(f)).ok();
    let (tx, rx) = channel::<Job>();
    let mut st = State::default();
    for h in installed_layouts() {
        st.tables.insert(h.0 as usize, build_table(h));
    }
    st.tx = Some(tx);
    let layouts: Vec<String> = installed_layouts()
        .iter()
        .map(|h| format!("{}:{}", hkl_hex(*h), lang_of(*h)))
        .collect();
    STATE.set(Mutex::new(st)).ok();
    log_line(format!(
        "{{\"event\":\"start\",\"method\":\"{}\",\"layouts\":\"{}\"}}",
        method,
        layouts.join(" ")
    ));
    std::thread::spawn(move || worker(rx));
    unsafe {
        let _kh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_proc), None, 0)?;
        let _mh = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0)?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
