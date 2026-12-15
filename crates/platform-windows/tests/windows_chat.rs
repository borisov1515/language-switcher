//! Сквозная проверка функции 2 (язык до первой буквы, FR-14…FR-17) на настоящем Windows (CI на
//! windows-latest).
//!
//! Сборка: текущая из дерева. Программа: сам тест, три окна верхнего уровня, каждое в своём
//! потоке (у каждого потока своя раскладка, как у разных программ): в окне несколько строк
//! текста (класс STATIC) и поле ввода под ними (класс EDIT; в третьем окне — поле пароля).
//! Источник ввода: `SendInput` (щелчки мышью и клавиши по скан-кодам); перехват переведён в
//! режим «принимать ввод программ» (`accept_injected_for_test`). Результат (раскладка потока
//! окна, текст поля) читается вызовами Windows и подтверждается автоматически.
//!
//! Распознавание с экрана здесь выключено: в CI нет распознавателя с кириллицей. Чужие
//! программы (браузеры, редакторы) и аппаратный ввод проверяются в тестовой ВМ.
#![cfg(windows)]

use ls_core::controller::Config;
use ls_core::types::LayoutId;
use ls_platform_windows::engine::EngineConfig;
use ls_platform_windows::hook;
use ls_platform_windows::keyboards;
use ls_platform_windows::service::TypingService;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, LoadKeyboardLayoutW, SendInput, ACTIVATE_KEYBOARD_LAYOUT_FLAGS, INPUT,
    INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, PostMessageW, SetCursorPos, SetWindowTextW,
    TranslateMessage, MSG, WINDOW_STYLE, WM_INPUTLANGCHANGEREQUEST, WS_BORDER, WS_CHILD,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const EN: u32 = 0x0409_0409;
const RU: u32 = 0x0419_0419;
const ES_PASSWORD: u32 = 0x20;
const ES_AUTOHSCROLL: u32 = 0x80;

/// Клавиши g h b d t n: в английской раскладке «ghbdtn», в русской «привет».
const PRIVET: [u16; 6] = [0x22, 0x23, 0x30, 0x20, 0x14, 0x31];
/// Стрелка влево (расширенная клавиша): текста не набирает.
const LEFT: u16 = 0x4B;
const LCTRL: u16 = 0x1D;
const LALT: u16 = 0x38;

/// Строки переписки: больше 40 букв на окно.
const RU_LINES: [&str; 3] = [
    "Привет, завтра встречаемся около десяти возле магазина",
    "Хорошо, возьми документы и ключи от машины",
    "Договорились, позвоню перед выходом",
];
const EN_LINES: [&str; 3] = [
    "Hello, please review the latest changes before the meeting",
    "Sure, I will send the report tomorrow morning",
    "Thanks, see you at the office",
];

fn wait_up_to(what: &str, limit: Duration, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < limit {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("не дождались: {what}");
}

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Окно с текстом и полем ввода под ним.
#[derive(Clone, Copy)]
struct Chat {
    top: isize,
    edit: isize,
}

/// Окно верхнего уровня в своём потоке: строки `lines` и поле ввода под ними.
fn spawn_chat(y: i32, lines: [&'static str; 3], edit_style: u32) -> Chat {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let top = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            w!(""),
            WS_POPUP | WS_VISIBLE | WS_BORDER,
            80,
            y,
            520,
            170,
            None,
            None,
            None,
            None,
        )
        .expect("окно");
        for (i, line) in lines.iter().enumerate() {
            let text = wide(line);
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                PCWSTR(text.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                10,
                8 + 36 * i as i32,
                500,
                28,
                Some(top),
                None,
                None,
                None,
            )
            .expect("строка текста");
        }
        let edit = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(edit_style),
            10,
            120,
            500,
            36,
            Some(top),
            None,
            None,
            None,
        )
        .expect("поле ввода");
        tx.send(Chat {
            top: top.0 as isize,
            edit: edit.0 as isize,
        })
        .unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    rx.recv_timeout(Duration::from_secs(5)).expect("окно")
}

fn text(raw: isize) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd(raw), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn layout_of(raw: isize) -> u32 {
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd(raw), None);
        GetKeyboardLayout(thread).0 as usize as u32
    }
}

/// Сменить раскладку окна запросом со стороны.
fn set_layout(raw: isize, hkl: u32) {
    unsafe {
        PostMessageW(
            Some(hwnd(raw)),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(hkl as isize),
        )
        .expect("запрос раскладки");
    }
    wait_up_to(
        "раскладка окна сменилась",
        Duration::from_secs(5),
        || layout_of(raw) == hkl,
    );
}

fn send(inputs: &[INPUT]) {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(
        sent as usize,
        inputs.len(),
        "SendInput не принят: нужен сеанс с рабочим столом"
    );
}

fn key(scan: u16, extended: bool, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_SCANCODE.0;
    if up {
        flags |= KEYEVENTF_KEYUP.0;
    }
    if extended {
        flags |= 0x0001; // KEYEVENTF_EXTENDEDKEY
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan,
                dwFlags: KEYBD_EVENT_FLAGS(flags),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Набор как у человека: около 500 знаков в минуту.
fn type_keys(scans: &[u16]) {
    for &s in scans {
        send(&[key(s, false, false)]);
        std::thread::sleep(Duration::from_millis(40));
        send(&[key(s, false, true)]);
        std::thread::sleep(Duration::from_millis(80));
    }
}

/// Все нажатия одним пакетом, без пауз.
fn burst(scans: &[u16]) {
    let inputs: Vec<INPUT> = scans
        .iter()
        .flat_map(|&s| [key(s, false, false), key(s, false, true)])
        .collect();
    send(&inputs);
}

/// Щелчок мышью в поле ввода окна: окно выходит вперёд, фокус попадает в поле. Возвращается
/// сразу, как только окно стало передним.
fn click(chat: Chat) {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd(chat.edit), &mut r).expect("прямоугольник поля");
        SetCursorPos(r.right - 12, (r.top + r.bottom) / 2).expect("указатель");
    }
    std::thread::sleep(Duration::from_millis(50));
    send(&[mouse(MOUSEEVENTF_LEFTDOWN)]);
    std::thread::sleep(Duration::from_millis(30));
    send(&[mouse(MOUSEEVENTF_LEFTUP)]);
    wait_up_to("окно в фокусе", Duration::from_secs(5), || unsafe {
        GetForegroundWindow() == hwnd(chat.top)
    });
}

fn clear(chat: Chat) {
    unsafe { SetWindowTextW(hwnd(chat.edit), w!("")).expect("очистка поля") };
}

/// Раскладка окна стала `hkl` не позже чем через `limit`.
fn layout_becomes(chat: Chat, hkl: u32, limit: Duration, what: &str) -> Duration {
    let start = Instant::now();
    wait_up_to(what, limit, || layout_of(chat.edit) == hkl);
    start.elapsed()
}

/// Раскладка окна остаётся `hkl` всё время `during`.
fn layout_stays(chat: Chat, hkl: u32, during: Duration, what: &str) {
    let start = Instant::now();
    while start.elapsed() < during {
        assert_eq!(layout_of(chat.edit), hkl, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// При провале проверки печатает журнал диагностики: в нём причина каждого решения (без текста).
struct JournalOnPanic(std::path::PathBuf);

impl Drop for JournalOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let journal = std::fs::read_to_string(&self.0).unwrap_or_default();
            println!("журнал диагностики к моменту провала:\n{journal}");
        }
    }
}

#[test]
fn layout_follows_the_text_of_the_window_on_real_windows() {
    // Русская раскладка на чистой системе не установлена: загружаем на время сеанса.
    unsafe {
        LoadKeyboardLayoutW(w!("00000419"), ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0))
            .expect("русская раскладка");
        LoadKeyboardLayoutW(w!("00000409"), ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0))
            .expect("английская раскладка");
    }
    let installed = keyboards::installed();
    let id = |lang: &str| -> LayoutId {
        installed
            .iter()
            .find(|l| l.lang == lang)
            .unwrap_or_else(|| panic!("нет клавиатуры {lang}: {installed:?}"))
            .id
            .clone()
    };
    let mut cfg = EngineConfig::new(Config::new(vec![id("en"), id("ru")]));
    cfg.chat.enabled = true;
    cfg.chat.screen = false;
    // Окна-чаты созданы этим же процессом; в программе окна своего процесса не читаются.
    cfg.chat.read_own = true;

    // Окна стоят друг под другом и не перекрываются: экран в CI небольшой.
    let ru = spawn_chat(10, RU_LINES, ES_AUTOHSCROLL);
    let en = spawn_chat(190, EN_LINES, ES_AUTOHSCROLL);
    let secret = spawn_chat(370, RU_LINES, ES_AUTOHSCROLL | ES_PASSWORD);
    // Во всех окнах «не та» раскладка: в русском чате английская, в английском русская.
    set_layout(ru.edit, EN);
    set_layout(secret.edit, EN);
    // Английскому чату раскладку ставим уже после щелчка. Пока запрос уходил окну до щелчка,
    // первый шаг ниже проходил в CI за 0 мс: к запуску службы в окне уже была английская
    // раскладка (по-видимому, окно, выходя вперёд, получает раскладку системы). Шаг ничего не
    // проверял, а холодный старт UI Automation доставался следующему шагу с его пятью секундами.
    click(en);
    set_layout(en.edit, RU);
    assert_eq!(
        layout_of(en.edit),
        RU,
        "перед запуском службы в английском чате русская раскладка"
    );

    hook::accept_injected_for_test(true);
    let log = std::env::temp_dir().join(format!("ls-chat-test-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    let _journal = JournalOnPanic(log.clone());
    let service = TypingService::start(
        Arc::new(ls_langdata::builtin_classifier()),
        cfg,
        Some(log.clone()),
    )
    .expect("служба");

    // FR-14: окно, которое уже в фокусе при запуске. Первое обращение к UI Automation в
    // процессе — время системы: в CI оно занимало секунды, поэтому первый раз ждём долго.
    let first = layout_becomes(
        en,
        EN,
        Duration::from_secs(40),
        "английский чат: включена английская раскладка",
    );
    println!("первое решение после запуска: {} мс", first.as_millis());

    // FR-14: переход в русский чат включает русскую раскладку до первой буквы.
    click(ru);
    let took = layout_becomes(
        ru,
        RU,
        Duration::from_secs(5),
        "русский чат: включена русская раскладка",
    );
    println!(
        "русский чат, раскладка через {} мс после щелчка",
        took.as_millis()
    );
    std::thread::sleep(Duration::from_millis(400));
    type_keys(&PRIVET);
    assert_eq!(text(ru.edit), "привет", "первое слово в раскладке чата");

    // И обратно: в английском чате раскладку успели сменить на русскую.
    set_layout(en.edit, RU);
    click(en);
    let took = layout_becomes(
        en,
        EN,
        Duration::from_secs(5),
        "английский чат: раскладка возвращена",
    );
    println!(
        "английский чат, раскладка через {} мс после щелчка",
        took.as_millis()
    );

    // FR-16: человек печатает сразу после перехода. Слово выходит целиком в одной раскладке:
    // либо решение успело раньше первой буквы, либо не применяется вовсе.
    for round in 0..5 {
        click(en);
        set_layout(ru.edit, EN);
        clear(ru);
        click(ru);
        std::thread::sleep(Duration::from_millis(15 * round));
        burst(&PRIVET);
        std::thread::sleep(Duration::from_millis(1200));
        let got = text(ru.edit);
        assert!(
            got == "привет" || got == "ghbdtn",
            "раскладка сменилась посреди слова: {got:?} (пауза {} мс)",
            15 * round
        );
        println!(
            "набор сразу после перехода, пауза {} мс: {got:?}",
            15 * round
        );
    }

    // FR-17: раскладку, которую человек сам выбрал в этом чате, программа не меняет ни при
    // щелчке в том же чате, ни при возврате в него.
    click(en);
    set_layout(ru.edit, EN);
    clear(ru);
    click(ru);
    layout_becomes(
        ru,
        RU,
        Duration::from_secs(5),
        "русский чат перед ручным выбором",
    );
    // Человек меняет раскладку сочетанием клавиш; смену без сочетания программа считает
    // делом системы (ADR-039). Настоящий Alt+Shift зависел бы от настроек машины, поэтому
    // здесь Ctrl+Alt (для программы такое же сочетание), а раскладку меняет запрос.
    send(&[key(LCTRL, false, false), key(LALT, false, false)]);
    std::thread::sleep(Duration::from_millis(40));
    send(&[key(LALT, false, true), key(LCTRL, false, true)]);
    set_layout(ru.edit, EN);
    // О ручной смене программа узнаёт по следующей клавише.
    send(&[key(LEFT, true, false), key(LEFT, true, true)]);
    std::thread::sleep(Duration::from_millis(300));
    click(ru);
    layout_stays(
        ru,
        EN,
        Duration::from_millis(1500),
        "ручной выбор после щелчка в том же чате",
    );
    click(en);
    layout_becomes(en, EN, Duration::from_secs(5), "английский чат");
    click(ru);
    layout_stays(
        ru,
        EN,
        Duration::from_millis(1500),
        "ручной выбор после возврата в чат",
    );

    // FR-08: поле пароля. Текст рядом с ним русский, раскладка остаётся английской.
    click(secret);
    layout_stays(secret, EN, Duration::from_millis(1500), "поле пароля");

    drop(service);
    let journal = std::fs::read_to_string(&log).unwrap_or_default();
    println!("журнал диагностики (функция 2):");
    for line in journal.lines().filter(|l| l.contains("\"ev\":\"context\"")) {
        println!("{line}");
    }
    assert!(
        journal.contains("\"why\":\"switch\""),
        "в журнале нет записи о смене раскладки по тексту"
    );
    assert!(
        journal.contains("\"why\":\"password\""),
        "в журнале нет записи о поле пароля"
    );
    // NFR-06: текста переписки и набранных слов в журнале нет.
    for word in RU_LINES
        .iter()
        .chain(EN_LINES.iter())
        .flat_map(|l| l.split(|c: char| !c.is_alphabetic()))
        .filter(|w| w.chars().count() >= 5)
        .chain(["привет", "ghbdtn"])
    {
        assert!(!journal.contains(word), "в журнале текст: {word}");
    }
}
