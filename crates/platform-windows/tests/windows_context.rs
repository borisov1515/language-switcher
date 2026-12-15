//! Сквозная проверка чтения текста у места ввода (функция 2) на настоящем Windows (CI на
//! windows-latest).
//!
//! Сборка: текущая из дерева. Программа: сам тест, шесть собственных окон. В четырёх строки
//! переписки — стандартные элементы STATIC над полем ввода стандартного класса EDIT (обычным
//! или полем пароля), в одном ещё и кнопка BUTTON; в пятом текст нарисован самим окном и через
//! UI Automation не отдаётся; в шестом над полем стоит список LISTBOX, и фокус ставится на его
//! строку (так ведёт себя Telegram Desktop после выбора чата); в конце поле под этим списком
//! скрывается, и строка списка перестаёт быть местом набора. Тип поля: EDIT, однострочное. Источник ввода: щелчок мыши через
//! `SendInput` (фокус); текст черновика ставится в поле через `SetWindowText`, клавиши не
//! нажимаются. `ContextReader` вызывается напрямую, без службы исправления. Результат
//! (язык, источник, отпечаток, время) сверяется автоматически.
//!
//! Распознавание с экрана проверяется, только если в системе есть подходящий распознаватель;
//! его отсутствие тест не проваливает, а печатает. Чужие программы (браузеры, мессенджеры,
//! редакторы) проверяются в тестовой ВМ, не здесь.
#![cfg(windows)]

use ls_core::chat::{Reading, Source};
use ls_core::langdetect::Outcome;
use ls_platform_windows::context::ContextReader;
use ls_platform_windows::engine::{
    context_trace, ContextAnswer, ContextRequest, ContextStatus, Focus,
};
use ls_platform_windows::{dpi, ocr};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DeleteObject, DrawTextW, EndPaint, GetStockObject, SelectObject,
    SetBkMode, UpdateWindow, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DT_NOPREFIX, DT_SINGLELINE, FF_DONTCARE, FW_NORMAL, HBRUSH, HGDIOBJ, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT,
    MOUSE_EVENT_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetGUIThreadInfo,
    GetMessageW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, RegisterClassExW,
    SendMessageW, SetCursorPos, SetWindowTextW, ShowWindow, TranslateMessage, GUITHREADINFO,
    LB_ADDSTRING, LB_SETITEMHEIGHT, MSG, SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_PAINT, WM_SETFONT, WNDCLASSEXW, WS_BORDER, WS_CHILD, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const ES_PASSWORD: u32 = 0x20;
const ES_AUTOHSCROLL: u32 = 0x80;
/// Список не подгоняет высоту под целое число строк.
const LBS_NOINTEGRALHEIGHT: u32 = 0x100;

/// Русская переписка: больше 60 букв, есть буквы ы, э, ъ, ё, которых нет в украинском.
const RU_LINES: [&str; 4] = [
    "Привет, это ты вчера звонил?",
    "Мы были на объекте, всё в порядке.",
    "Сегодня было очень много работы, поэтому вернулись поздно.",
    "Объясни, пожалуйста, ещё раз, где мы встречаемся.",
];
/// Английская переписка: больше 60 букв.
const EN_LINES: [&str; 3] = [
    "Hello, are we still meeting tomorrow at ten?",
    "Yes, see you then. Please bring the documents.",
    "Great, thanks for the quick answer.",
];
/// Слишком мало текста, чтобы назвать язык.
const FEW_LINES: [&str; 1] = ["Ок."];
/// Строки, которые окно рисует само: через UI Automation их не видно.
const PAINTED_LINES: [&str; 3] = [
    "Hello, are we still meeting tomorrow?",
    "Yes, see you then, please bring papers.",
    "Great, thanks for the quick answer.",
];
/// Черновик на другом языке, чем переписка.
/// Строки списка над полем: список рисует их сам, UI Automation отдаёт их именами строк
/// списка, а не текстовыми элементами.
const LISTED_LINES: [&str; 6] = [
    "Good morning everyone",
    "the report is ready",
    "please review it today",
    "thanks for your help",
    "see you at the meeting",
    "have a nice evening",
];
const EN_DRAFT: &str = "Could you please send me the report before our meeting tomorrow";

/// Первое обращение к UI Automation и первое распознавание в процессе — время системы: на
/// загруженной машине CI первое обращение занимало больше 4 с. Дальше действует обычный предел.
const FIRST_LIMIT: Duration = Duration::from_secs(30);
const LIMIT: Duration = Duration::from_secs(2);

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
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

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Окно теста: окно верхнего уровня, поле ввода в нём и, если есть, кнопка.
#[derive(Clone, Copy)]
struct Chat {
    top: isize,
    edit: isize,
    button: isize,
}

impl Chat {
    fn focus(&self, field: isize) -> Focus {
        let mut pid = 0u32;
        let thread = unsafe { GetWindowThreadProcessId(hwnd(self.top), Some(&mut pid)) };
        Focus {
            top: self.top as u64,
            field: field as u64,
            thread,
            pid,
        }
    }
}

struct Windows {
    ru: Chat,
    en: Chat,
    few: Chat,
    secret: Chat,
    painted: Chat,
    /// Подпись под полем окна с нарисованным текстом; сначала скрыта.
    painted_label: isize,
    /// Окно со списком над полем; `button` — сам список.
    listed: Chat,
}

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Окно, которое рисует свои строки само (как программа с собственной отрисовкой).
unsafe extern "system" fn painted_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg != WM_PAINT {
        return DefWindowProcW(window, msg, wparam, lparam);
    }
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut ps);
    let font = CreateFontW(
        -24,
        0,
        0,
        0,
        FW_NORMAL.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        FF_DONTCARE.0 as u32,
        w!("Segoe UI"),
    );
    let old = SelectObject(dc, HGDIOBJ(font.0));
    SetBkMode(dc, TRANSPARENT);
    for (i, line) in PAINTED_LINES.iter().enumerate() {
        let mut text: Vec<u16> = line.encode_utf16().collect();
        let top = 10 + 38 * i as i32;
        let mut rect = RECT {
            left: 14,
            top,
            right: 590,
            bottom: top + 34,
        };
        DrawTextW(dc, &mut text, &mut rect, DT_SINGLELINE | DT_NOPREFIX);
    }
    SelectObject(dc, old);
    let _ = DeleteObject(HGDIOBJ(font.0));
    let _ = EndPaint(window, &ps);
    LRESULT(0)
}

unsafe extern "system" fn plain_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(window, msg, wparam, lparam)
}

unsafe fn child(parent: HWND, class: PCWSTR, text: &str, style: u32, rect: [i32; 4]) -> HWND {
    let text = wide(text);
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        PCWSTR(text.as_ptr()),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        Some(parent),
        None,
        None,
        None,
    )
    .expect("элемент окна")
}

/// Окно с перепиской: строки STATIC сверху, поле ввода внизу. `button` — кнопка справа от
/// поля.
unsafe fn chat(place: [i32; 4], lines: &[&str], edit_style: u32, button: bool) -> Chat {
    let top = CreateWindowExW(
        WS_EX_TOPMOST,
        w!("TypoglotContextTest"),
        w!(""),
        WS_POPUP | WS_VISIBLE | WS_BORDER,
        place[0],
        place[1],
        place[2],
        place[3],
        None,
        None,
        None,
        None,
    )
    .expect("окно переписки");
    let width = place[2] - 24;
    for (i, line) in lines.iter().enumerate() {
        child(
            top,
            w!("STATIC"),
            line,
            0,
            [10, 8 + 24 * i as i32, width, 22],
        );
    }
    let edit_width = if button { width - 100 } else { width };
    let edit = child(
        top,
        w!("EDIT"),
        "",
        WS_BORDER.0 | ES_AUTOHSCROLL | edit_style,
        [10, place[3] - 44, edit_width, 30],
    );
    let button = if button {
        child(
            top,
            w!("BUTTON"),
            "OK",
            0,
            [10 + edit_width + 10, place[3] - 44, 90, 30],
        )
        .0 as isize
    } else {
        0
    };
    Chat {
        top: top.0 as isize,
        edit: edit.0 as isize,
        button,
    }
}

/// Окна теста в отдельном потоке со своим циклом сообщений. Окна не перекрываются и помещаются
/// на экране 1024×768.
fn spawn_windows() -> Windows {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let classes: [(PCWSTR, WindowProc); 2] = [
            (w!("TypoglotContextTest"), plain_proc),
            (w!("TypoglotContextPainted"), painted_proc),
        ];
        for (name, proc) in classes {
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                lpszClassName: name,
                ..Default::default()
            };
            assert_ne!(RegisterClassExW(&class), 0, "класс окна");
        }
        let ru = chat([20, 20, 480, 170], &RU_LINES, 0, false);
        let en = chat([520, 20, 480, 170], &EN_LINES, 0, false);
        let few = chat([20, 210, 480, 170], &FEW_LINES, 0, true);
        let secret = chat([520, 210, 480, 170], &RU_LINES, ES_PASSWORD, false);
        let painted_top = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("TypoglotContextPainted"),
            w!(""),
            WS_POPUP | WS_VISIBLE | WS_BORDER,
            20,
            400,
            620,
            300,
            None,
            None,
            None,
            None,
        )
        .expect("окно с нарисованным текстом");
        let painted_edit = child(
            painted_top,
            w!("EDIT"),
            "",
            WS_BORDER.0 | ES_AUTOHSCROLL,
            [10, 226, 596, 30],
        );
        // Скрытая подпись под полем: пока она скрыта, окно не отдаёт ни одного текста.
        let painted_label = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Chats and folders"),
            WS_CHILD,
            10,
            264,
            596,
            22,
            Some(painted_top),
            None,
            None,
            None,
        )
        .expect("подпись");
        let _ = UpdateWindow(painted_top);
        let listed_top = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("TypoglotContextTest"),
            w!(""),
            WS_POPUP | WS_VISIBLE | WS_BORDER,
            650,
            400,
            364,
            300,
            None,
            None,
            None,
            None,
        )
        .expect("окно со списком");
        let listed_list = child(
            listed_top,
            w!("LISTBOX"),
            "",
            WS_BORDER.0 | LBS_NOINTEGRALHEIGHT,
            [10, 10, 342, 210],
        );
        // Крупный шрифт, как у строк нарисованного окна: по нему работает распознавание.
        let list_font = CreateFontW(
            -20,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            FF_DONTCARE.0 as u32,
            w!("Segoe UI"),
        );
        SendMessageW(
            listed_list,
            WM_SETFONT,
            Some(WPARAM(list_font.0 as usize)),
            Some(LPARAM(1)),
        );
        SendMessageW(
            listed_list,
            LB_SETITEMHEIGHT,
            Some(WPARAM(0)),
            Some(LPARAM(32)),
        );
        for line in LISTED_LINES {
            let text = wide(line);
            SendMessageW(
                listed_list,
                LB_ADDSTRING,
                Some(WPARAM(0)),
                Some(LPARAM(text.as_ptr() as isize)),
            );
        }
        let listed_edit = child(
            listed_top,
            w!("EDIT"),
            "",
            WS_BORDER.0 | ES_AUTOHSCROLL,
            [10, 226, 342, 30],
        );
        let _ = UpdateWindow(listed_top);
        let listed = Chat {
            top: listed_top.0 as isize,
            edit: listed_edit.0 as isize,
            button: listed_list.0 as isize,
        };
        let painted = Chat {
            top: painted_top.0 as isize,
            edit: painted_edit.0 as isize,
            button: 0,
        };
        tx.send(Windows {
            ru,
            en,
            few,
            secret,
            painted,
            painted_label: painted_label.0 as isize,
            listed,
        })
        .unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    rx.recv_timeout(Duration::from_secs(5)).expect("окна")
}

fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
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

fn send(inputs: &[INPUT]) {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(
        sent as usize,
        inputs.len(),
        "SendInput не принят: нужен сеанс с рабочим столом"
    );
}

/// Элемент окна, в котором сейчас фокус клавиатуры.
fn focus_in(top: isize) -> isize {
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd(top), None);
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info).is_err() {
            return 0;
        }
        info.hwndFocus.0 as isize
    }
}

/// Щелчок мышью по элементу окна: окно выходит на передний план, фокус уходит в элемент.
fn click(top: isize, target: isize) {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd(target), &mut r).expect("прямоугольник элемента");
        SetCursorPos(r.right - 12, (r.top + r.bottom) / 2).expect("указатель");
    }
    std::thread::sleep(Duration::from_millis(50));
    send(&[mouse(MOUSEEVENTF_LEFTDOWN)]);
    std::thread::sleep(Duration::from_millis(30));
    send(&[mouse(MOUSEEVENTF_LEFTUP)]);
    wait_for("окно на переднем плане", || unsafe {
        GetForegroundWindow() == hwnd(top)
    });
    wait_for("фокус в элементе", || focus_in(top) == target);
    // Окно дорисовывается, UI Automation узнаёт о новом фокусе.
    std::thread::sleep(Duration::from_millis(200));
}

fn set_text(target: isize, text: &str) {
    let text = wide(text);
    unsafe { SetWindowTextW(hwnd(target), PCWSTR(text.as_ptr())).expect("текст поля") };
}

fn langs(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Запросы к `ContextReader` по одному, с ожиданием ответа.
struct Asker {
    reader: ContextReader,
    answers: Receiver<ContextAnswer>,
    token: u64,
}

impl Asker {
    /// Прочитать текст у места ввода и дождаться ответа не дольше `limit`. Печатает итог
    /// чтения: только коды и числа.
    fn ask(
        &mut self,
        what: &str,
        focus: &Focus,
        list: &[&str],
        screen: bool,
        limit: Duration,
    ) -> ContextAnswer {
        self.token += 1;
        let started = Instant::now();
        self.reader.read(
            focus,
            ContextRequest {
                token: self.token,
                langs: langs(list),
                screen,
                typed: true,
            },
        );
        loop {
            let left = limit
                .checked_sub(started.elapsed())
                .unwrap_or_else(|| panic!("нет ответа за {limit:?}: {what}"));
            match self.answers.recv_timeout(left) {
                Ok(answer) if answer.token == self.token => {
                    println!(
                        "{what}: status={} lang={} source={} outcome={} letters={} print={} \
                         nodes={} kind={} trace={:#x} err={:#x} ms={} screen_ms={} wall_ms={}",
                        answer.status.code(),
                        answer.reading.lang.as_deref().unwrap_or("-"),
                        answer.reading.source.map_or("-", Source::code),
                        answer.reading.outcome.code(),
                        answer.reading.letters,
                        answer.reading.print.len(),
                        answer.nodes,
                        answer.kind,
                        answer.trace,
                        answer.err,
                        answer.ms,
                        answer.screen_ms,
                        started.elapsed().as_millis(),
                    );
                    return answer;
                }
                Ok(_) => continue,
                Err(_) => panic!("нет ответа за {limit:?}: {what}"),
            }
        }
    }
}

#[test]
fn context_is_read_from_real_windows() {
    // Как в программе: процесс сам учитывает масштаб экрана, и прямоугольники окон, элементов
    // и снимка экрана считаются в одних и тех же точках.
    dpi::enable_per_monitor_v2();
    let classifier = Arc::new(ls_langdata::builtin_classifier());
    let windows = spawn_windows();
    let (tx, answers) = channel();
    let reader = ContextReader::start(classifier, move |answer| {
        let _ = tx.send(answer);
    });
    let mut asker = Asker {
        reader,
        answers,
        token: 0,
    };
    let user = ["en", "ru", "uk"];

    // FR-14: язык видимой переписки над полем ввода. Первое чтение в процессе долгое.
    click(windows.ru.top, windows.ru.edit);
    let ru_focus = windows.ru.focus(windows.ru.edit);
    let ru = asker.ask("ru_near_first", &ru_focus, &user, false, FIRST_LIMIT);
    assert_eq!(ru.status, ContextStatus::Read);
    assert_eq!(ru.reading.lang.as_deref(), Some("ru"));
    assert_eq!(ru.reading.source, Some(Source::Near));
    assert_eq!(ru.reading.outcome, Outcome::Clear);
    assert!(ru.reading.letters >= 60, "букв: {}", ru.reading.letters);
    assert!(!ru.reading.print.is_empty());
    assert!(ru.nodes >= 5, "элементов: {}", ru.nodes);
    // Поиск над полем прошёл без ошибок. Заготовки запросов могли создаться со второй
    // попытки (`REBUILT`): это видно в напечатанной строке, сбоем не считается.
    let broken = context_trace::NO_TOOLS
        | context_trace::NO_INPUT_RECT
        | context_trace::NO_TOP
        | context_trace::FIND_NEAR_FAILED
        | context_trace::FIND_WINDOW_FAILED;
    assert_eq!(ru.trace & broken, 0, "ход чтения: {:#x}", ru.trace);
    assert_eq!(ru.screen_ms, 0);

    // Повторное чтение того же окна: обычный предел времени и тот же чат по отпечатку.
    let again = asker.ask("ru_near_again", &ru_focus, &user, false, LIMIT);
    assert_eq!(again.reading.lang.as_deref(), Some("ru"));
    assert_eq!(again.reading.source, Some(Source::Near));
    assert!(again.reading.print.same_chat(&ru.reading.print));

    // Другое окно, другой язык: другой чат.
    click(windows.en.top, windows.en.edit);
    let en_focus = windows.en.focus(windows.en.edit);
    let en = asker.ask("en_near", &en_focus, &user, false, LIMIT);
    assert_eq!(en.status, ContextStatus::Read);
    assert_eq!(en.reading.lang.as_deref(), Some("en"));
    assert_eq!(en.reading.source, Some(Source::Near));
    assert!(!en.reading.print.same_chat(&ru.reading.print));

    // Черновик в самом поле сильнее переписки над ним. Текст ставится, пока фокус в другом
    // окне.
    set_text(windows.ru.edit, EN_DRAFT);
    click(windows.ru.top, windows.ru.edit);
    let draft = asker.ask("en_draft_in_ru_chat", &ru_focus, &user, false, LIMIT);
    assert_eq!(draft.status, ContextStatus::Read);
    assert_eq!(draft.reading.lang.as_deref(), Some("en"));
    assert_eq!(draft.reading.source, Some(Source::Field));
    assert!(!draft.reading.print.is_empty());
    set_text(windows.ru.edit, "");

    // Текста слишком мало: языка нет. Окно текст отдаёт, поэтому распознавания с экрана нет,
    // хотя оно разрешено.
    click(windows.few.top, windows.few.edit);
    let few_focus = windows.few.focus(windows.few.edit);
    let few = asker.ask("few_letters", &few_focus, &user, true, LIMIT);
    assert_eq!(few.status, ContextStatus::Read);
    assert_eq!(few.reading.lang, None);
    assert_eq!(few.reading.outcome, Outcome::FewLetters);
    assert_eq!(few.reading.source, Some(Source::Near));
    assert_eq!(few.screen_ms, 0);

    // Фокус на кнопке: это не место набора.
    click(windows.few.top, windows.few.button);
    let button_focus = windows.few.focus(windows.few.button);
    let button = asker.ask("button", &button_focus, &user, true, LIMIT);
    assert_eq!(button.status, ContextStatus::NotText);
    assert_eq!(button.reading, Reading::empty());

    // ADR-013: в поле пароля не читается ничего, хотя над ним есть текст.
    click(windows.secret.top, windows.secret.edit);
    let secret_focus = windows.secret.focus(windows.secret.edit);
    let secret = asker.ask("password", &secret_focus, &user, true, LIMIT);
    assert_eq!(secret.status, ContextStatus::Password);
    assert_eq!(secret.reading, Reading::empty());
    assert_eq!(secret.nodes, 1);
    assert_eq!(secret.screen_ms, 0);

    // Окно, которое рисует текст само: через UI Automation текста нет.
    let found = ocr::recognizers();
    println!("recognizers: {found:?}");
    click(windows.painted.top, windows.painted.edit);
    let painted_focus = windows.painted.focus(windows.painted.edit);
    let blind = asker.ask("painted_no_screen", &painted_focus, &["en"], false, LIMIT);
    assert_eq!(blind.status, ContextStatus::Read);
    assert_eq!(blind.reading.lang, None);
    assert_eq!(blind.reading.source, Some(Source::Near));
    assert_eq!(blind.screen_ms, 0);
    assert!(blind.reading.print.is_empty());

    // Распознавание с экрана латиницы: если в системе есть распознаватель.
    let latin = ocr::choice(&langs(&["en"]));
    println!("recognizer for en: {latin:?}");
    let shot = asker.ask(
        "painted_screen_en_first",
        &painted_focus,
        &["en"],
        true,
        FIRST_LIMIT,
    );
    assert_eq!(shot.status, ContextStatus::Read);
    if latin.is_some() {
        assert_eq!(shot.reading.source, Some(Source::Screen));
        assert!(shot.screen_ms > 0);
        assert_eq!(shot.reading.lang.as_deref(), Some("en"));
        assert!(!shot.reading.print.is_empty());
        let again = asker.ask(
            "painted_screen_en_again",
            &painted_focus,
            &["en"],
            true,
            LIMIT,
        );
        assert_eq!(again.reading.lang.as_deref(), Some("en"));
        assert_eq!(again.reading.source, Some(Source::Screen));
        assert!(again.reading.print.same_chat(&shot.reading.print));
    } else {
        assert_eq!(shot.reading.lang, None);
        assert_ne!(shot.reading.source, Some(Source::Screen));
        assert_eq!(shot.screen_ms, 0);
    }

    // Среди языков пользователя есть кириллические. Без распознавателя с кириллицей шаг
    // пропускается: английский распознаватель выдал бы за текст латинский мусор.
    let cyrillic = ocr::choice(&langs(&user));
    println!("recognizer for en, ru, uk: {cyrillic:?}");
    let shot = asker.ask(
        "painted_screen_cyrillic",
        &painted_focus,
        &user,
        true,
        FIRST_LIMIT,
    );
    assert_eq!(shot.status, ContextStatus::Read);
    if cyrillic.is_some() {
        assert_eq!(shot.reading.source, Some(Source::Screen));
        assert!(shot.screen_ms > 0);
        // Нарисован английский текст: русским или украинским он не окажется.
        assert!(matches!(shot.reading.lang.as_deref(), None | Some("en")));
    } else {
        assert_eq!(shot.reading.lang, None);
        assert_ne!(shot.reading.source, Some(Source::Screen));
        assert_eq!(shot.screen_ms, 0);
    }

    // Окно текст отдаёт (подпись под полем), но над полем программа не даёт ни строки: так
    // выглядит Telegram Desktop. Область над полем распознаётся с экрана.
    unsafe {
        let _ = ShowWindow(hwnd(windows.painted_label), SW_SHOWNA);
    }
    click(windows.painted.top, windows.painted.edit);
    let silent = asker.ask(
        "painted_with_label_screen",
        &painted_focus,
        &["en"],
        true,
        LIMIT,
    );
    assert_eq!(silent.status, ContextStatus::Read);
    assert!(silent.nodes >= 2, "элементов: {}", silent.nodes);
    if latin.is_some() {
        assert_eq!(silent.reading.source, Some(Source::Screen));
        assert!(silent.screen_ms > 0);
        assert_eq!(silent.reading.lang.as_deref(), Some("en"));
        assert_ne!(
            silent.trace & context_trace::ABOVE_SILENT,
            0,
            "ход чтения: {:#x}",
            silent.trace
        );
    } else {
        assert_eq!(silent.reading.lang, None);
        assert_eq!(silent.screen_ms, 0);
    }
    // Без разрешения на распознавание то же окно языка не даёт.
    let quiet = asker.ask(
        "painted_with_label_no_screen",
        &painted_focus,
        &["en"],
        false,
        LIMIT,
    );
    assert_eq!(quiet.reading.lang, None);
    assert_eq!(quiet.screen_ms, 0);

    // Фокус на строке списка, а под списком поле сообщения: так ведёт себя Telegram Desktop
    // после выбора чата. Местом ввода считается поле, текст над ним распознаётся с экрана:
    // строки списка программа отдаёт именами строк, а не текстовыми элементами.
    click(windows.listed.top, windows.listed.button);
    let list_focus = windows.listed.focus(windows.listed.button);
    let listed = asker.ask("list_item_above_field", &list_focus, &["en"], true, LIMIT);
    assert_eq!(listed.status, ContextStatus::Read);
    assert!(
        matches!(listed.kind, 50007 | 50008),
        "тип элемента с фокусом: {}",
        listed.kind
    );
    assert_ne!(
        listed.trace & context_trace::FIELD_BELOW,
        0,
        "ход чтения: {:#x}",
        listed.trace
    );
    if latin.is_some() {
        assert_eq!(listed.reading.source, Some(Source::Screen));
        assert!(listed.screen_ms > 0);
        assert_eq!(listed.reading.lang.as_deref(), Some("en"));
        assert!(!listed.reading.print.is_empty());
    } else {
        assert_eq!(listed.reading.lang, None);
        assert_eq!(listed.screen_ms, 0);
    }
    // Черновик в поле под списком сильнее текста над ним, хотя фокус на строке списка.
    set_text(windows.listed.edit, EN_DRAFT);
    let draft = asker.ask("list_item_draft_below", &list_focus, &["en"], false, LIMIT);
    assert_eq!(draft.status, ContextStatus::Read);
    assert_eq!(draft.reading.lang.as_deref(), Some("en"));
    assert_eq!(draft.reading.source, Some(Source::Field));
    set_text(windows.listed.edit, "");

    // Под тем же списком поля больше нет (так выглядит список чатов Telegram Desktop: поле
    // сообщения не под ним): строка списка не место набора, читать нечего. Прошлый поиск поле
    // нашёл, так что запомненного «поля нет» для этого списка нет.
    unsafe {
        let _ = ShowWindow(hwnd(windows.listed.edit), SW_HIDE);
    }
    wait_for("поле под списком скрыто", || unsafe {
        !IsWindowVisible(hwnd(windows.listed.edit)).as_bool()
    });
    click(windows.listed.top, windows.listed.button);
    let alone = asker.ask("list_item_without_field", &list_focus, &["en"], true, LIMIT);
    assert!(
        matches!(alone.kind, 50007 | 50008),
        "тип элемента с фокусом: {}",
        alone.kind
    );
    assert_eq!(alone.status, ContextStatus::NotText);
    // Поиск поля, оборванный по времени на загруженной машине, такого вывода не даёт: тогда
    // в ходе чтения стоит `OUT_OF_TIME`, а «не место набора» получается по типу элемента.
    assert_ne!(
        alone.trace & (context_trace::ROW_NO_FIELD | context_trace::OUT_OF_TIME),
        0,
        "ход чтения: {:#x}",
        alone.trace
    );
    assert_eq!(alone.trace & context_trace::FIELD_BELOW, 0);
    assert_eq!(alone.screen_ms, 0);
    assert_eq!(asker.reader.respawns, 0);
}
