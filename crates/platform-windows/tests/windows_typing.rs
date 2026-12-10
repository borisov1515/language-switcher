//! Сквозная проверка исправления набора на настоящем Windows (CI на windows-latest).
//!
//! Сборка: текущая из дерева. Программа: сам тест, два окна стандартного класса EDIT (обычное
//! и поле пароля). Источник ввода: `SendInput` по скан-кодам; перехват переведён в режим
//! «принимать ввод программ» (`accept_injected_for_test`), иначе такой ввод не разбирается.
//! Результат читается из окна (`GetWindowText`) и подтверждается автоматически.
//!
//! Аппаратный ввод (синтетическая клавиатура Hyper-V) и чужие программы проверяются в тестовой
//! ВМ, не здесь.
#![cfg(windows)]

use ls_core::controller::Config;
use ls_core::types::LayoutId;
use ls_platform_windows::engine::EngineConfig;
use ls_platform_windows::hook;
use ls_platform_windows::keyboards;
use ls_platform_windows::service::TypingService;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, LoadKeyboardLayoutW, SendInput, ACTIVATE_KEYBOARD_LAYOUT_FLAGS, INPUT,
    INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, PostMessageW, SetCursorPos, SetWindowTextW,
    TranslateMessage, MSG, WINDOW_STYLE, WM_INPUTLANGCHANGEREQUEST, WS_BORDER, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};

const EN: u32 = 0x0409_0409;
const RU: u32 = 0x0419_0419;
const ES_PASSWORD: u32 = 0x20;
const ES_AUTOHSCROLL: u32 = 0x80;

// Скан-коды клавиш.
const SPACE: u16 = 0x39;
const BACKSPACE: u16 = 0x0E;
const LSHIFT: u16 = 0x2A;
/// Клавиша «/»: с Shift в английской раскладке «?», в русской «,».
const SLASH: u16 = 0x35;
/// Клавиши g h b d t n: в английской раскладке «ghbdtn», в русской «привет».
const PRIVET: [u16; 6] = [0x22, 0x23, 0x30, 0x20, 0x14, 0x31];
/// Клавиши v b h: в русской раскладке «мир».
const MIR: [u16; 3] = [0x2F, 0x30, 0x23];
/// Клавиши h e l l o: в русской раскладке «руддщ».
const HELLO: [u16; 5] = [0x23, 0x12, 0x26, 0x26, 0x18];

fn wait_for(what: &str, cond: impl FnMut() -> bool) {
    wait_up_to(what, Duration::from_secs(5), cond);
}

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

/// Два окна ввода в отдельном потоке со своим циклом сообщений.
fn spawn_windows() -> (isize, isize) {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let make = |style: u32, y: i32| {
            CreateWindowExW(
                WS_EX_TOPMOST,
                w!("EDIT"),
                w!(""),
                WS_POPUP | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(style),
                80,
                y,
                600,
                48,
                None,
                None,
                None,
                None,
            )
            .expect("окно ввода")
        };
        let plain = make(ES_AUTOHSCROLL, 80);
        let secret = make(ES_AUTOHSCROLL | ES_PASSWORD, 160);
        tx.send((plain.0 as isize, secret.0 as isize)).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    rx.recv_timeout(Duration::from_secs(5)).expect("окна")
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
    wait_for("раскладка окна сменилась", || {
        layout_of(raw) == hkl
    });
}

fn send(inputs: &[INPUT]) {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(
        sent as usize,
        inputs.len(),
        "SendInput не принят: нужен сеанс с рабочим столом"
    );
}

fn key(scan: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_SCANCODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan,
                dwFlags: KEYBD_EVENT_FLAGS(flags.0),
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
        send(&[key(s, false)]);
        std::thread::sleep(Duration::from_millis(40));
        send(&[key(s, true)]);
        std::thread::sleep(Duration::from_millis(80));
    }
}

/// Все нажатия одним пакетом, без пауз: быстрее любого человека.
fn burst(scans: &[u16]) {
    let inputs: Vec<INPUT> = scans
        .iter()
        .flat_map(|&s| [key(s, false), key(s, true)])
        .collect();
    send(&inputs);
}

/// Клик мышью в окно: фокус уходит в него, слово и отмена в программе сбрасываются.
fn click(raw: isize) {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd(raw), &mut r).expect("прямоугольник окна");
        SetCursorPos(r.right - 12, (r.top + r.bottom) / 2).expect("указатель");
    }
    std::thread::sleep(Duration::from_millis(50));
    send(&[mouse(MOUSEEVENTF_LEFTDOWN)]);
    std::thread::sleep(Duration::from_millis(30));
    send(&[mouse(MOUSEEVENTF_LEFTUP)]);
    wait_for("окно в фокусе", || unsafe {
        GetForegroundWindow() == hwnd(raw)
    });
    std::thread::sleep(Duration::from_millis(100));
}

/// Программа узнаёт о поле не мгновенно: чтение поля идёт в фоне, а пока поле неизвестно,
/// исправления нет (ADR-013).
///
/// Первое обращение к UI Automation в процессе — время системы, а не программы: на загруженной
/// машине CI оно занимало больше 4 с. Поэтому первый раз ждём дольше; дальше действует обычный
/// предел, и медленное чтение поля после разогрева остаётся ошибкой теста.
fn field_ready(service: &TypingService) {
    static WARM: AtomicBool = AtomicBool::new(false);
    let limit = if WARM.load(Ordering::SeqCst) {
        Duration::from_secs(5)
    } else {
        Duration::from_secs(30)
    };
    wait_up_to(
        "программа знает поле в фокусе",
        limit,
        || service.field_known(),
    );
    WARM.store(true, Ordering::SeqCst);
}

/// Журнал диагностики запущенной службы: по нему тест узнаёт, что программа уже знает о смене
/// окна (другого способа спросить её об этом нет).
static JOURNAL: OnceLock<std::path::PathBuf> = OnceLock::new();

const FOCUS_NOTE: &str = "\"ev\":\"focus\",\"reason\":\"window\"";

fn journal() -> String {
    JOURNAL
        .get()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
}

fn focus_notes() -> usize {
    journal().matches(FOCUS_NOTE).count()
}

/// Щелчок по окну; если фокус при этом переходит из другого окна, ждём, пока программа узнает
/// о переходе и прочитает новое поле. Windows сообщает о смене окна не мгновенно: на машине CI
/// сообщение однажды пришло через секунду после щелчка, тест за это время успел сменить
/// раскладку и вернуть фокус, и программа приняла смену раскладки за ручной выбор человека
/// (ADR-009).
fn click_seen(raw: isize) {
    let moves = unsafe { GetForegroundWindow() } != hwnd(raw);
    let before = focus_notes();
    click(raw);
    if !moves || JOURNAL.get().is_none() {
        return;
    }
    wait_up_to(
        "программа узнала о смене окна и прочитала поле",
        Duration::from_secs(30),
        || {
            let j = journal();
            let Some(last) = j.rfind(FOCUS_NOTE) else {
                return false;
            };
            j.matches(FOCUS_NOTE).count() > before
                && ["plain", "password"].iter().any(|kind| {
                    j[last..].contains(&format!("\"ev\":\"probe\",\"reason\":\"{kind}\""))
                })
        },
    );
}

/// Очистить поле и начать в нём с заданной раскладкой. Раскладка меняется, пока фокус в соседнем
/// окне: смену раскладки в самом поле программа приняла бы за ручной выбор человека и перестала
/// бы исправлять в нём (ADR-009). Поэтому перед сменой раскладки ждём, пока программа узнает,
/// что фокус ушёл в соседнее окно.
fn fresh(service: &TypingService, target: isize, other: isize, hkl: u32) {
    click_seen(other);
    set_layout(target, hkl);
    unsafe { SetWindowTextW(hwnd(target), w!("")).expect("очистка поля") };
    click_seen(target);
    field_ready(service);
}

fn settled(raw: isize, want: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if text(raw) == want {
            // Текст не должен меняться и после: ждём хвост возможного повтора.
            std::thread::sleep(Duration::from_millis(300));
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(text(raw), want);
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
fn typing_is_fixed_undone_and_guarded_on_real_windows() {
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
    // Сначала слово исправляется только на разделителе: так проверяется сам перенабор (что
    // происходит с клавишами и Shift, пока он идёт). Исправление по началу слова (ADR-038)
    // включается ниже отдельным шагом.
    let mut cfg = EngineConfig::new(Config::new(vec![id("en"), id("ru")]));
    cfg.core.fix_early = false;
    let early_cfg = {
        let mut c = cfg.clone();
        c.core.fix_early = true;
        c
    };
    let (plain, secret) = spawn_windows();
    set_layout(plain, EN);
    click(plain);

    hook::accept_injected_for_test(true);
    let log = std::env::temp_dir().join(format!("ls-typing-test-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    let _journal = JournalOnPanic(log.clone());
    let service = TypingService::start(
        Arc::new(ls_langdata::builtin_classifier()),
        cfg,
        Some(log.clone()),
    )
    .expect("служба исправления");
    JOURNAL.set(log.clone()).expect("журнал задаётся один раз");
    // Окно, которое уже в фокусе при запуске, служба узнаёт без записи о смене окна: первая
    // такая запись в журнале появится от щелчка ниже.
    fresh(&service, plain, secret, EN);

    // FR-01, FR-02: слово в неверной раскладке исправлено по пробелу, раскладка переключена.
    type_keys(&PRIVET);
    assert_eq!(text(plain), "ghbdtn");
    type_keys(&[SPACE]);
    settled(plain, "привет ");
    assert_eq!(layout_of(plain), RU, "раскладка после исправления");

    // FR-02, FR-05: следующее слово набирается уже в новой раскладке и не трогается.
    type_keys(&MIR);
    type_keys(&[SPACE]);
    settled(plain, "привет мир ");

    // FR-01 в обратную сторону: «руддщ» → «hello».
    type_keys(&HELLO);
    assert_eq!(text(plain), "привет мир руддщ");
    type_keys(&[SPACE]);
    settled(plain, "привет мир hello ");
    assert_eq!(layout_of(plain), EN);

    // FR-12: горячая клавиша отмены сразу после исправления возвращает исходный текст и
    // раскладку. Разделитель остаётся на месте, как в сценарии симулятора
    // `fr12_hotkey_undoes_the_correction_without_typing_anything`.
    service.undo_hotkey();
    settled(plain, "привет мир руддщ ");
    assert_eq!(layout_of(plain), RU, "раскладка после отмены");

    // FR-12: Backspace сразу после исправления — обычная клавиша (отмена по Backspace по
    // умолчанию выключена): стёрт один знак, раскладка прежняя.
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET);
    type_keys(&[SPACE]);
    settled(plain, "привет ");
    type_keys(&[BACKSPACE]);
    settled(plain, "привет");
    assert_eq!(layout_of(plain), RU, "раскладка после обычного Backspace");

    // FR-13: после клика мышью отмены нет, горячая клавиша ничего не меняет.
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET);
    type_keys(&[SPACE]);
    settled(plain, "привет ");
    click(plain);
    service.undo_hotkey();
    settled(plain, "привет ");
    assert_eq!(layout_of(plain), RU);

    // ADR-041: окончание, дописанное после стёртого пробела, — продолжение слова, а не слово:
    // «lit», пробел, Backspace, «tle». Без правила «tle» превращалось в «еду».
    fresh(&service, plain, secret, EN);
    type_keys(&[0x26, 0x17, 0x14, SPACE]);
    settled(plain, "lit ");
    type_keys(&[BACKSPACE]);
    settled(plain, "lit");
    type_keys(&[0x14, 0x26, 0x12, SPACE]);
    settled(plain, "little ");
    assert_eq!(layout_of(plain), EN, "раскладка после окончания слова");

    // FR-09: клавиши, нажатые во время исправления, не теряются и идут после слова.
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET);
    let mut tail = vec![SPACE];
    tail.extend(MIR);
    tail.push(SPACE);
    burst(&tail);
    settled(plain, "привет мир ");

    // Shift отпущен, пока идёт исправление (прогон в ВМ 6 декабря: «привет,» выходило как
    // «привЕТ,»). Запятая в русской раскладке набирается с Shift; исправление длится десятки
    // миллисекунд, и человек отпускает Shift в любой его момент. Shift не должен ни сделать
    // буквы заглавными, ни остаться нажатым после исправления.
    for release_after_ms in [0u64, 3, 6, 10, 14, 18, 23, 28, 35, 45, 60] {
        fresh(&service, plain, secret, EN);
        type_keys(&PRIVET);
        send(&[key(LSHIFT, false)]);
        std::thread::sleep(Duration::from_millis(20));
        send(&[key(SLASH, false), key(SLASH, true)]);
        std::thread::sleep(Duration::from_millis(release_after_ms));
        send(&[key(LSHIFT, true)]);
        settled(plain, "привет,");
        type_keys(&MIR[..1]);
        assert_eq!(
            text(plain),
            "привет,м",
            "Shift отпущен через {release_after_ms} мс после знака"
        );
    }

    // Shift нажат, пока идёт исправление: человек начинает следующее слово с заглавной буквы.
    // Буквы исправленного слова остаются строчными, следующая буква заглавная, набрана ли она
    // ещё во время исправления или сразу после него.
    for press_after_ms in [0u64, 5, 10, 16, 24, 34, 48] {
        fresh(&service, plain, secret, EN);
        type_keys(&PRIVET);
        send(&[key(SPACE, false), key(SPACE, true)]);
        std::thread::sleep(Duration::from_millis(press_after_ms));
        send(&[key(LSHIFT, false)]);
        std::thread::sleep(Duration::from_millis(15));
        send(&[key(MIR[0], false), key(MIR[0], true)]);
        std::thread::sleep(Duration::from_millis(30));
        send(&[key(LSHIFT, true)]);
        settled(plain, "привет М");
        type_keys(&MIR[1..]);
        assert_eq!(
            text(plain),
            "привет Мир",
            "Shift нажат через {press_after_ms} мс после пробела"
        );
    }

    // FR-08: в поле пароля программа не вмешивается.
    set_layout(plain, EN);
    unsafe { SetWindowTextW(hwnd(secret), w!("")).unwrap() };
    click(secret);
    field_ready(&service);
    type_keys(&PRIVET);
    type_keys(&[SPACE]);
    settled(secret, "ghbdtn ");
    assert_eq!(layout_of(secret), EN, "раскладка в поле пароля");

    // Набор быстрее человека: либо исправлено, либо не тронуто, но никогда не испорчено.
    fresh(&service, plain, secret, EN);
    let mut word = PRIVET.to_vec();
    word.push(SPACE);
    burst(&word);
    std::thread::sleep(Duration::from_millis(800));
    let got = text(plain);
    assert!(
        got == "привет " || got == "ghbdtn ",
        "пакетный набор испорчен: {got:?}"
    );
    println!("пакетный набор без пауз: {got:?}");

    // NFR-07: Windows молча сняла перехват. Сторож замечает потерю по вводу, которого перехват
    // не видел, и ставит перехват заново; что это произошло, подтверждает журнал ниже.
    service.drop_hooks_for_test();
    std::thread::sleep(Duration::from_millis(1200));
    type_keys(&[SPACE, SPACE]);
    std::thread::sleep(Duration::from_millis(1500));
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET);
    type_keys(&[SPACE]);
    settled(plain, "привет ");

    // ADR-038: начало слова не оставляет сомнений — исправление на четвёртой букве, остальное
    // человек набирает уже в новой раскладке, на пробеле ничего не происходит.
    service.configure(early_cfg.clone());
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET[..4]);
    settled(plain, "прив");
    assert_eq!(
        layout_of(plain),
        RU,
        "раскладка после исправления по началу слова"
    );
    type_keys(&PRIVET[4..]);
    assert_eq!(text(plain), "привет");
    type_keys(&[SPACE]);
    settled(plain, "привет ");

    // Обычный набор двух слов подряд: первое исправлено по началу, второе не тронуто.
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET);
    type_keys(&[SPACE]);
    type_keys(&MIR);
    type_keys(&[SPACE]);
    settled(plain, "привет мир ");

    // Backspace посреди слова после исправления по началу — обычная клавиша.
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET[..5]);
    settled(plain, "приве");
    type_keys(&[BACKSPACE]);
    settled(plain, "прив");
    assert_eq!(layout_of(plain), RU);

    // Набор быстрее человека с исправлением по началу слова: исправлено или не тронуто, но
    // не испорчено.
    fresh(&service, plain, secret, EN);
    let mut word = PRIVET.to_vec();
    word.push(SPACE);
    burst(&word);
    std::thread::sleep(Duration::from_millis(800));
    let got = text(plain);
    assert!(
        got == "привет " || got == "ghbdtn ",
        "пакетный набор с исправлением по началу слова испорчен: {got:?}"
    );
    println!("пакетный набор без пауз, исправление по началу слова: {got:?}");

    // FR-12: горячая клавиша сразу после слова возвращает его целиком, как набрал человек.
    // Идёт после сценариев со словом «привет»: отменённое слово запоминается как «не трогать»
    // в этой программе, и они после него перестали бы исправляться.
    fresh(&service, plain, secret, EN);
    type_keys(&PRIVET);
    type_keys(&[SPACE]);
    settled(plain, "привет ");
    service.undo_hotkey();
    settled(plain, "ghbdtn ");
    assert_eq!(layout_of(plain), EN, "раскладка после отмены");

    // ADR-010: отмена по Backspace, включённая в настройках. Слово другое: «привет» уже
    // запомнено как «не трогать».
    let mut backspace_cfg = early_cfg.clone();
    backspace_cfg.core.undo_with_backspace = true;
    service.configure(backspace_cfg);
    fresh(&service, plain, secret, EN);
    type_keys(&MIR);
    type_keys(&[SPACE]);
    settled(plain, "мир ");
    type_keys(&[BACKSPACE]);
    settled(plain, "vbh ");
    assert_eq!(layout_of(plain), EN, "раскладка после отмены по Backspace");

    let stats = service.stats();
    println!(
        "перехват: вызовов {}, максимум {} мкс, дольше 1 мс: {}, срабатываний предохранителя: {}",
        stats.hook_calls, stats.hook_max_us, stats.hook_over_1ms, stats.hold_trips
    );
    assert_eq!(stats.hold_trips, 0, "предохранитель задержки сработал");
    assert_eq!(stats.overflows, 0, "очередь перехвата переполнялась");
    drop(service);

    // NFR-06, ADR-016: в журнале диагностики нет набранного текста.
    let journal = std::fs::read_to_string(&log).expect("журнал диагностики");
    println!("{journal}");
    for marker in ["ghbdtn", "привет", "hello", "руддщ", "мир"] {
        assert!(!journal.contains(marker), "в журнале текст: {marker}");
    }
    assert!(
        journal.contains("\"ev\":\"fix\""),
        "в журнале нет исправлений"
    );
    assert!(
        journal.contains("\"hook_reinstalls\":1,"),
        "перехват должен быть переустановлен ровно один раз: после снятия"
    );
    // Shift, отпущенный во время исправления, программе подал исполнитель.
    let settles: u32 = journal
        .rsplit("\"mod_settles\":")
        .next()
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .expect("в журнале нет счётчика mod_settles");
    assert!(
        settles > 0,
        "ни один Shift не был задержан на время исправления"
    );
    let _ = std::fs::remove_file(&log);
}
