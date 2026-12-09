//! Затвор между потоком перехвата клавиатуры и потоком контроллера (ADR-033). Без вызовов ОС.
//!
//! Поток перехвата не решает и не ждёт: он кладёт событие в очередь и по заранее опубликованному
//! списку узнаёт, надо ли задержать клавишу. Здесь нет блокировок, выделений памяти и журнала —
//! только атомарные операции (правило проекта для потока перехвата, NFR-01).
//!
//! Три механизма:
//! * очередь событий «один пишет, один читает» на кольце фиксированного размера;
//! * список клавиш, которые запустят действие ядра (`publish`), с номером события, для которого
//!   он посчитан: если контроллер ещё не дошёл до последнего нажатия, список считается
//!   устаревшим и клавиша не задерживается (лучше пропустить, чем испортить);
//! * задержка: после клавиши-запуска все нажатия человека проглатываются и идут в очередь с
//!   пометкой `held`; контроллер после перенабора нажимает их сам и снимает задержку, только
//!   когда очередь пуста. Если контроллер не подаёт признаков жизни `HOLD_LIMIT_MS`, перехват
//!   снимает задержку сам, чтобы клавиатура не «умерла».

use ls_core::controller::Armed;
use ls_core::types::KeyPos;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

/// Размер очереди: с запасом на несколько секунд самого быстрого набора.
pub const QUEUE_CAP: usize = 1024;
/// Сколько миллисекунд без признаков жизни контроллера держится задержка клавиш.
pub const HOLD_LIMIT_MS: u32 = 1500;
/// Значение `hold`, когда задержку начал сам контроллер (горячая клавиша), а не клавиша-запуск.
const ENGINE_HOLD: u64 = u64::MAX;

const O: Ordering = Ordering::SeqCst;

/// Модификаторы в момент нажатия.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods(pub u8);

impl Mods {
    pub const SHIFT: u8 = 1;
    pub const CAPS: u8 = 2;
    pub const CTRL: u8 = 4;
    pub const ALT: u8 = 8;
    pub const WIN: u8 = 16;

    pub fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
    pub fn shift(self) -> bool {
        self.has(Self::SHIFT)
    }
    pub fn caps(self) -> bool {
        self.has(Self::CAPS)
    }
    pub fn ctrl(self) -> bool {
        self.has(Self::CTRL)
    }
    pub fn alt(self) -> bool {
        self.has(Self::ALT)
    }
    pub fn win(self) -> bool {
        self.has(Self::WIN)
    }
    /// Нажат Ctrl, Alt или Win: это сочетание, а не набор текста.
    pub fn chord(self) -> bool {
        self.0 & (Self::CTRL | Self::ALT | Self::WIN) != 0
    }
}

/// Физические клавиши-модификаторы (биты `Gate::phys`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysMod {
    LShift = 1,
    RShift = 2,
    LCtrl = 4,
    RCtrl = 8,
    LAlt = 16,
    RAlt = 32,
    LWin = 64,
    RWin = 128,
}

/// Shift и Ctrl: во время перенабора их нажатия и отпускания задерживаются (см. `Gate::modifier`).
const HELD_MODS: u8 =
    PhysMod::LShift as u8 | PhysMod::RShift as u8 | PhysMod::LCtrl as u8 | PhysMod::RCtrl as u8;

/// Нажатие модификатора `pressed` при уже нажатых `now` (биты `PhysMod`, вместе с ним)
/// похоже на смену раскладки: Win, либо одновременно две группы из Shift, Ctrl, Alt.
fn switch_gesture(now: u8, pressed: u8) -> bool {
    const SHIFT: u8 = PhysMod::LShift as u8 | PhysMod::RShift as u8;
    const CTRL: u8 = PhysMod::LCtrl as u8 | PhysMod::RCtrl as u8;
    const ALT: u8 = PhysMod::LAlt as u8 | PhysMod::RAlt as u8;
    const WIN: u8 = PhysMod::LWin as u8 | PhysMod::RWin as u8;
    if pressed & WIN != 0 {
        return true;
    }
    let groups = [SHIFT, CTRL, ALT].iter().filter(|g| now & **g != 0).count();
    groups >= 2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Нажатие клавиши человеком.
    Key,
    /// Кнопка или колесо мыши.
    Mouse,
    /// Нажатие, которое подала другая программа (не клавиатура и не мы).
    Foreign,
}

/// Событие из очереди перехвата.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawEvent {
    /// Порядковый номер события, с единицы.
    pub seq: u64,
    pub kind: Kind,
    pub scan: u16,
    /// Код виртуальной клавиши: по нему контроллер узнаёт собственные горячие клавиши.
    pub vk: u8,
    pub extended: bool,
    pub mods: Mods,
    /// Клавиша проглочена перехватом: в программу она попадёт, только если её нажмёт контроллер.
    pub held: bool,
}

impl RawEvent {
    pub fn pos(&self) -> KeyPos {
        KeyPos {
            scan: self.scan,
            extended: self.extended,
        }
    }

    fn pack(&self) -> u64 {
        let kind = match self.kind {
            Kind::Key => 0u64,
            Kind::Mouse => 1,
            Kind::Foreign => 2,
        };
        u64::from(self.scan)
            | u64::from(self.vk) << 16
            | u64::from(self.mods.0) << 24
            | u64::from(self.extended) << 32
            | u64::from(self.held) << 33
            | kind << 34
    }

    fn unpack(seq: u64, v: u64) -> RawEvent {
        RawEvent {
            seq,
            kind: match (v >> 34) & 3 {
                0 => Kind::Key,
                1 => Kind::Mouse,
                _ => Kind::Foreign,
            },
            scan: v as u16,
            vk: (v >> 16) as u8,
            mods: Mods((v >> 24) as u8),
            extended: (v >> 32) & 1 != 0,
            held: (v >> 33) & 1 != 0,
        }
    }
}

/// Нажатие клавиши, как его видит перехват.
#[derive(Debug, Clone, Copy)]
pub struct KeyInput {
    pub scan: u16,
    pub vk: u8,
    pub extended: bool,
    /// Часы перехвата, мс (в Windows — `GetTickCount`).
    pub tick: u32,
    /// Shift, Ctrl, Alt, Win по сведениям системы в момент нажатия.
    pub system_mods: Mods,
    pub caps_on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Отдать клавишу программе, как обычно.
    Pass,
    /// Проглотить: клавишу нажмёт контроллер.
    Swallow,
}

/// Счётчики для диагностики и сторожа.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GateStats {
    /// Сколько раз перехват сам снял задержку, не дождавшись контроллера.
    pub hold_trips: u32,
    /// Сколько событий не поместилось в очередь.
    pub overflows: u32,
    /// Самая долгая обработка одного события в перехвате, мкс.
    pub hook_max_us: u32,
    /// Сколько событий перехват обрабатывал дольше 1 мс (NFR-01).
    pub hook_over_1ms: u32,
    pub hook_calls: u64,
}

pub struct Gate {
    ring: Vec<AtomicU64>,
    /// Сколько событий положено.
    head: AtomicU64,
    /// Сколько событий взято.
    tail: AtomicU64,
    /// Номер события, после которого посчитан список `armed`; 0 — списка нет.
    armed_seq: AtomicU64,
    /// Бит на клавишу: скан-код (7 бит) | Shift << 7 | Caps << 8.
    armed: [AtomicU64; 8],
    /// 0 — задержки нет; иначе номер последнего задержанного события (или `ENGINE_HOLD`).
    hold: AtomicU64,
    /// Часы перехвата на момент начала задержки.
    hold_since: AtomicU32,
    /// Часы на момент последнего признака жизни контроллера.
    beat: AtomicU32,
    /// Какие клавиши-модификаторы физически нажаты (по собственным наблюдениям перехвата).
    phys: AtomicU8,
    /// Какие из них дошли до программ. Отличается от `phys`, пока Shift или Ctrl нажат или
    /// отпущен во время перенабора: такое событие задержано, и система о нём ещё не знает.
    sys: AtomicU8,
    caps: AtomicBool,
    /// Контроллер знает, что за поле в фокусе (пароль или нет). Только для состояния и проверок.
    field_known: AtomicBool,
    /// Чьи отпускания надо проглотить: скан-код (8 бит) | extended << 8.
    swallowed: [AtomicU64; 8],
    overflow: AtomicBool,
    /// Часы на момент последнего события, увиденного перехватом (любого, включая движение мыши).
    last_seen: AtomicU32,
    /// Сколько раз человек нажал сочетание, которым в Windows меняют раскладку (см.
    /// `switch_gestures`).
    gestures: AtomicU32,
    hold_trips: AtomicU32,
    overflows: AtomicU32,
    hook_max_us: AtomicU32,
    hook_over_1ms: AtomicU32,
    hook_calls: AtomicU64,
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

fn armed_index(scan: u16, shift: bool, caps: bool) -> Option<usize> {
    (scan < 0x80).then(|| usize::from(scan) | usize::from(shift) << 7 | usize::from(caps) << 8)
}

impl Gate {
    pub fn new() -> Gate {
        Gate {
            ring: (0..QUEUE_CAP).map(|_| AtomicU64::new(0)).collect(),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            armed_seq: AtomicU64::new(0),
            armed: Default::default(),
            hold: AtomicU64::new(0),
            hold_since: AtomicU32::new(0),
            beat: AtomicU32::new(0),
            phys: AtomicU8::new(0),
            sys: AtomicU8::new(0),
            caps: AtomicBool::new(false),
            field_known: AtomicBool::new(false),
            swallowed: Default::default(),
            overflow: AtomicBool::new(false),
            last_seen: AtomicU32::new(0),
            gestures: AtomicU32::new(0),
            hold_trips: AtomicU32::new(0),
            overflows: AtomicU32::new(0),
            hook_max_us: AtomicU32::new(0),
            hook_over_1ms: AtomicU32::new(0),
            hook_calls: AtomicU64::new(0),
        }
    }

    // ---------- сторона перехвата ----------

    fn full(&self) -> bool {
        self.head.load(O) - self.tail.load(O) >= QUEUE_CAP as u64
    }

    /// Положить событие. Вызывает только поток перехвата.
    fn push(&self, mut ev: RawEvent) -> bool {
        if self.full() {
            self.overflow.store(true, O);
            self.overflows.fetch_add(1, O);
            return false;
        }
        let head = self.head.load(O);
        ev.seq = head + 1;
        self.ring[(head % QUEUE_CAP as u64) as usize].store(ev.pack(), O);
        self.head.store(head + 1, O);
        true
    }

    /// Перехват увидел событие (любое): для сторожа.
    pub fn touch(&self, tick: u32) {
        self.last_seen.store(tick, O);
    }

    /// Физическая клавиша-модификатор нажата или отпущена.
    ///
    /// Shift и Ctrl во время перенабора задерживаются. Иначе событие человека вклинивается между
    /// нашими собственными нажатиями: исполнитель отпускает Shift перед буквой и возвращает после
    /// неё, и отпускание человека, попавшее в середину, оставляло Shift нажатым («привЕТ,»), а
    /// нажатие делало букву заглавной. Задержанное событие исполнитель подаёт сам, когда
    /// перенабор закончен (`settle_mods`). Alt и Win не задерживаются: исполнитель их не трогает.
    pub fn modifier(&self, which: PhysMod, down: bool, tick: u32) -> Verdict {
        let bit = which as u8;
        // Сначала наблюдение, потом сведения о системе: исполнитель подгоняет второе к первому.
        if down {
            let before = self.phys.fetch_or(bit, O);
            // Автоповтор зажатой клавиши новым нажатием не считается.
            if before & bit == 0 && switch_gesture(before | bit, bit) {
                self.gestures.fetch_add(1, O);
            }
        } else {
            self.phys.fetch_and(!bit, O);
        }
        if bit & HELD_MODS != 0 && self.live_hold(tick) != 0 {
            return Verdict::Swallow;
        }
        if down {
            self.sys.fetch_or(bit, O);
        } else {
            self.sys.fetch_and(!bit, O);
        }
        Verdict::Pass
    }

    /// Номер действующей задержки или 0. Если контроллер молчит дольше `HOLD_LIMIT_MS`, задержка
    /// снимается: клавиатура возвращается человеку.
    fn live_hold(&self, tick: u32) -> u64 {
        let hold = self.hold.load(O);
        if hold == 0 {
            return 0;
        }
        let since = self.hold_since.load(O);
        let beat = self.beat.load(O);
        // Признак жизни считается от более позднего из двух моментов (часы идут по кругу).
        let alive = if beat.wrapping_sub(since) < u32::MAX / 2 {
            beat
        } else {
            since
        };
        let waited = tick.wrapping_sub(alive);
        if waited > HOLD_LIMIT_MS && waited < u32::MAX / 2 {
            self.hold.store(0, O);
            self.hold_trips.fetch_add(1, O);
            return 0;
        }
        hold
    }

    /// Модификаторы, которые держит человек: нажаты и по нашим наблюдениям, и по сведениям
    /// системы. Одних сведений системы мало: во время перенабора там видны наши собственные
    /// нажатия Shift. Одних наблюдений тоже мало: отпускание можно не увидеть (экран блокировки).
    ///
    /// `holding`: идёт перенабор. Тогда верим одним наблюдениям: Shift, нажатый во время
    /// перенабора, до системы ещё не дошёл, а наш собственный Shift в ней виден.
    fn mods(&self, system: Mods, caps_on: bool, holding: bool) -> Mods {
        let phys = self.phys.load(O);
        let both = |bits: u8, sys: u8| phys & bits != 0 && (holding || system.has(sys));
        let mut m = 0;
        if both(PhysMod::LShift as u8 | PhysMod::RShift as u8, Mods::SHIFT) {
            m |= Mods::SHIFT;
        }
        if both(PhysMod::LCtrl as u8 | PhysMod::RCtrl as u8, Mods::CTRL) {
            m |= Mods::CTRL;
        }
        if both(PhysMod::LAlt as u8 | PhysMod::RAlt as u8, Mods::ALT) {
            m |= Mods::ALT;
        }
        if both(PhysMod::LWin as u8 | PhysMod::RWin as u8, Mods::WIN) {
            m |= Mods::WIN;
        }
        if caps_on {
            m |= Mods::CAPS;
        }
        Mods(m)
    }

    fn is_armed(&self, last_seq: u64, k: &KeyInput, mods: Mods) -> bool {
        if last_seq == 0 || k.extended || mods.chord() {
            return false;
        }
        let Some(i) = armed_index(k.scan, mods.shift(), mods.caps()) else {
            return false;
        };
        // Список годится, только если посчитан после последнего события очереди. Номер читается
        // до и после бита: если контроллер в это время переписывал список, он сначала обнулил
        // номер.
        if self.armed_seq.load(O) != last_seq {
            return false;
        }
        let bit = self.armed[i / 64].load(O) >> (i % 64) & 1 != 0;
        bit && self.armed_seq.load(O) == last_seq
    }

    fn mark_swallowed(&self, scan: u16, extended: bool, on: bool) -> bool {
        let i = usize::from(scan & 0xFF) | usize::from(extended) << 8;
        let mask = 1u64 << (i % 64);
        let cell = &self.swallowed[i / 64];
        if on {
            cell.fetch_or(mask, O) & mask != 0
        } else {
            cell.fetch_and(!mask, O) & mask != 0
        }
    }

    /// Нажатие клавиши человеком (не модификатора). Решение мгновенное.
    pub fn key_down(&self, k: KeyInput) -> Verdict {
        self.caps.store(k.caps_on, O);
        let last_seq = self.head.load(O);
        let hold = self.live_hold(k.tick);
        let mods = self.mods(k.system_mods, k.caps_on, hold != 0);
        let ev = RawEvent {
            seq: 0,
            kind: Kind::Key,
            scan: k.scan,
            vk: k.vk,
            extended: k.extended,
            mods,
            held: true,
        };
        let trigger = hold == 0 && self.is_armed(last_seq, &k, mods);
        if (hold != 0 || trigger) && !self.full() {
            if trigger {
                self.hold_since.store(k.tick, O);
            }
            // Номер задержанного события записывается до того, как событие станет видно
            // контроллеру: иначе он мог бы снять задержку раньше.
            self.hold.store(last_seq + 1, O);
            self.push(ev);
            self.mark_swallowed(k.scan, k.extended, true);
            return Verdict::Swallow;
        }
        self.push(RawEvent { held: false, ..ev });
        // Настоящее нажатие ушло в программу: его отпускание тоже должно дойти.
        self.mark_swallowed(k.scan, k.extended, false);
        Verdict::Pass
    }

    /// Отпускание клавиши: проглотить, если проглочено нажатие.
    pub fn key_up(&self, scan: u16, extended: bool) -> Verdict {
        if self.mark_swallowed(scan, extended, false) {
            Verdict::Swallow
        } else {
            Verdict::Pass
        }
    }

    /// Кнопка или колесо мыши.
    pub fn mouse(&self) {
        self.push(RawEvent {
            seq: 0,
            kind: Kind::Mouse,
            scan: 0,
            vk: 0,
            extended: false,
            mods: Mods(0),
            held: false,
        });
    }

    /// Нажатие, поданное другой программой: слово собирать нельзя, мы не знаем, что это.
    pub fn foreign_key(&self) {
        self.push(RawEvent {
            seq: 0,
            kind: Kind::Foreign,
            scan: 0,
            vk: 0,
            extended: false,
            mods: Mods(0),
            held: false,
        });
    }

    /// Сколько длилась обработка события в перехвате.
    pub fn record_hook_time(&self, micros: u32) {
        self.hook_calls.fetch_add(1, O);
        self.hook_max_us.fetch_max(micros, O);
        if micros > 1000 {
            self.hook_over_1ms.fetch_add(1, O);
        }
    }

    // ---------- сторона контроллера ----------

    /// Взять следующее событие. Вызывает только поток контроллера.
    pub fn pop(&self) -> Option<RawEvent> {
        let tail = self.tail.load(O);
        if tail == self.head.load(O) {
            return None;
        }
        let v = self.ring[(tail % QUEUE_CAP as u64) as usize].load(O);
        self.tail.store(tail + 1, O);
        Some(RawEvent::unpack(tail + 1, v))
    }

    pub fn is_empty(&self) -> bool {
        self.tail.load(O) == self.head.load(O)
    }

    /// Опубликовать список клавиш, на которые ядро ответит действием. `seq` — номер последнего
    /// события очереди, которое контроллер обработал.
    pub fn publish(&self, seq: u64, armed: &Armed) {
        self.armed_seq.store(0, O);
        if armed.is_empty() {
            return;
        }
        let mut bits = [0u64; 8];
        let mut set = |scan: u16, shift: bool, caps: bool| {
            if let Some(i) = armed_index(scan, shift, caps) {
                bits[i / 64] |= 1 << (i % 64);
            }
        };
        let all = [(false, false), (true, false), (false, true), (true, true)];
        if armed.undo {
            for (s, c) in all {
                set(ls_core::layouts::scan::BACKSPACE, s, c);
            }
        }
        if armed.separators {
            use ls_core::layouts::scan::{ENTER, SPACE, TAB};
            for key in [SPACE, TAB, ENTER] {
                for (s, c) in all {
                    set(key, s, c);
                }
            }
        }
        for k in &armed.keys {
            if !k.pos.extended {
                set(k.pos.scan, k.shift, k.caps);
            }
        }
        for (cell, v) in self.armed.iter().zip(bits) {
            cell.store(v, O);
        }
        self.armed_seq.store(seq, O);
    }

    /// Контроллер начинает задержку сам (перед перенабором по горячей клавише).
    pub fn engine_hold(&self, tick: u32) -> bool {
        self.hold_since.store(tick, O);
        self.beat.store(tick, O);
        self.hold.compare_exchange(0, ENGINE_HOLD, O, O).is_ok()
    }

    /// Снять задержку, начатую `engine_hold`, если за это время никто ничего не нажал.
    pub fn engine_release(&self) -> bool {
        self.is_empty() && self.hold.compare_exchange(ENGINE_HOLD, 0, O, O).is_ok()
    }

    /// Снять задержку после обработки задержанного события `seq`. Удаётся, только если очередь
    /// пуста и перехват не задержал за это время ещё одну клавишу.
    pub fn release(&self, seq: u64) -> bool {
        self.is_empty() && self.hold.compare_exchange(seq, 0, O, O).is_ok()
    }

    pub fn holding(&self) -> bool {
        self.hold.load(O) != 0
    }

    /// Контроллер жив и работает (вызывается между шагами перенабора).
    pub fn beat(&self, tick: u32) {
        self.beat.store(tick, O);
    }

    /// Очередь переполнялась с прошлого вызова: часть событий потеряна.
    pub fn take_overflow(&self) -> bool {
        self.overflow.swap(false, O)
    }

    /// Shift, Ctrl, Alt, Win, которые человек держит сейчас (по наблюдениям перехвата).
    pub fn phys_mods(&self) -> Mods {
        self.mods(
            Mods(Mods::SHIFT | Mods::CTRL | Mods::ALT | Mods::WIN),
            self.caps.load(O),
            false,
        )
    }

    /// Счётчик сочетаний, которыми в Windows меняют раскладку: Alt+Shift, Ctrl+Shift, Win
    /// (Win+Пробел). По нему контроллер отличает смену раскладки человеком от смены, которую
    /// сделала система (общая раскладка переносится в окно, получившее фокус).
    pub fn switch_gestures(&self) -> u32 {
        self.gestures.load(O)
    }

    /// Какие именно клавиши-модификаторы нажаты (биты `PhysMod`).
    pub fn phys_bits(&self) -> u8 {
        self.phys.load(O)
    }

    /// Какие клавиши-модификаторы считает нажатыми система (биты `PhysMod`): от них исполнитель
    /// отсчитывает свои нажатия. Во время перенабора события человека это значение не меняют.
    pub fn sys_bits(&self) -> u8 {
        self.sys.load(O)
    }

    /// Shift и Ctrl, чьё нажатие или отпускание было задержано: (нажать, отпустить). Исполнитель
    /// подаёт эти события сам; здесь они сразу считаются дошедшими до программ.
    pub fn settle_mods(&self) -> (u8, u8) {
        let phys = self.phys.load(O);
        let diff = (phys ^ self.sys.load(O)) & HELD_MODS;
        let (press, lift) = (diff & phys, diff & !phys);
        if press != 0 {
            self.sys.fetch_or(press, O);
        }
        if lift != 0 {
            self.sys.fetch_and(!lift, O);
        }
        (press, lift)
    }

    /// Есть Shift или Ctrl, чьё нажатие или отпускание задержано и ещё не подано.
    pub fn mods_pending(&self) -> bool {
        (self.phys.load(O) ^ self.sys.load(O)) & HELD_MODS != 0
    }

    pub fn caps_on(&self) -> bool {
        self.caps.load(O)
    }

    pub fn set_field_known(&self, known: bool) {
        self.field_known.store(known, O);
    }

    pub fn field_known(&self) -> bool {
        self.field_known.load(O)
    }

    pub fn last_seen(&self) -> u32 {
        self.last_seen.load(O)
    }

    pub fn stats(&self) -> GateStats {
        GateStats {
            hold_trips: self.hold_trips.load(O),
            overflows: self.overflows.load(O),
            hook_max_us: self.hook_max_us.load(O),
            hook_over_1ms: self.hook_over_1ms.load(O),
            hook_calls: self.hook_calls.load(O),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ls_core::controller::TypedKey;
    use ls_core::layouts::scan::{BACKSPACE, SPACE};
    use std::sync::Arc;

    fn key(scan: u16, tick: u32) -> KeyInput {
        KeyInput {
            scan,
            vk: 0,
            extended: false,
            tick,
            system_mods: Mods(0),
            caps_on: false,
        }
    }

    fn separators() -> Armed {
        Armed {
            separators: true,
            ..Armed::default()
        }
    }

    #[test]
    fn events_come_out_in_order_with_numbers() {
        let g = Gate::new();
        assert_eq!(g.key_down(key(0x10, 1)), Verdict::Pass);
        g.mouse();
        g.foreign_key();
        let a = g.pop().unwrap();
        assert_eq!((a.seq, a.kind, a.scan, a.held), (1, Kind::Key, 0x10, false));
        assert_eq!(g.pop().unwrap().kind, Kind::Mouse);
        let c = g.pop().unwrap();
        assert_eq!((c.seq, c.kind), (3, Kind::Foreign));
        assert!(g.pop().is_none() && g.is_empty());
    }

    #[test]
    fn pack_roundtrip_keeps_every_field() {
        let ev = RawEvent {
            seq: 7,
            kind: Kind::Key,
            scan: 0x35,
            vk: 0xBF,
            extended: true,
            mods: Mods(Mods::SHIFT | Mods::CAPS | Mods::WIN),
            held: true,
        };
        assert_eq!(RawEvent::unpack(7, ev.pack()), ev);
    }

    #[test]
    fn trigger_is_swallowed_only_when_list_is_fresh() {
        let g = Gate::new();
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        // Контроллер ещё не опубликовал список: пробел проходит.
        assert_eq!(g.key_down(key(SPACE, 2)), Verdict::Pass);
        let sp = g.pop().unwrap();
        assert!(!sp.held);
        // Список посчитан для события 1, а в очереди уже было событие 2: устарел.
        g.publish(ev.seq, &separators());
        assert_eq!(g.key_down(key(SPACE, 3)), Verdict::Pass);
        let sp2 = g.pop().unwrap();
        // Список для последнего события: пробел задержан.
        g.publish(sp2.seq, &separators());
        assert_eq!(g.key_down(key(SPACE, 4)), Verdict::Swallow);
        let held = g.pop().unwrap();
        assert!(held.held && g.holding());
        assert_eq!(g.key_up(SPACE, false), Verdict::Swallow);
        assert_eq!(g.key_up(SPACE, false), Verdict::Pass);
        assert!(g.release(held.seq) && !g.holding());
    }

    #[test]
    fn chords_and_extended_keys_never_trigger() {
        let g = Gate::new();
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        g.publish(ev.seq, &separators());
        g.modifier(PhysMod::LCtrl, true, 1);
        let mut k = key(SPACE, 2);
        k.system_mods = Mods(Mods::CTRL);
        assert_eq!(g.key_down(k), Verdict::Pass);
        assert!(g.pop().unwrap().mods.ctrl());
        g.modifier(PhysMod::LCtrl, false, 1);
        g.publish(2, &separators());
        let mut k = key(0x1C, 3);
        k.extended = true; // Enter цифрового блока
        assert_eq!(g.key_down(k), Verdict::Pass);
    }

    #[test]
    fn signs_are_armed_per_shift_and_caps() {
        let g = Gate::new();
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        let armed = Armed {
            keys: vec![TypedKey {
                pos: KeyPos {
                    scan: 0x35,
                    extended: false,
                },
                shift: true,
                caps: false,
            }],
            ..Armed::default()
        };
        g.publish(ev.seq, &armed);
        // Без Shift клавиша не в списке.
        assert_eq!(g.key_down(key(0x35, 2)), Verdict::Pass);
        let ev = g.pop().unwrap();
        g.publish(ev.seq, &armed);
        g.modifier(PhysMod::RShift, true, 1);
        let mut k = key(0x35, 3);
        k.system_mods = Mods(Mods::SHIFT);
        assert_eq!(g.key_down(k), Verdict::Swallow);
        assert!(g.pop().unwrap().mods.shift());
    }

    #[test]
    fn shift_counts_only_when_both_sources_agree() {
        let g = Gate::new();
        // Система говорит «Shift нажат» (наш собственный Shift при перенаборе), человек не жал.
        let mut k = key(0x10, 1);
        k.system_mods = Mods(Mods::SHIFT);
        g.key_down(k);
        assert!(!g.pop().unwrap().mods.shift());
        // Человек нажал Shift, а отпускание мы не увидели: система говорит «не нажат».
        g.modifier(PhysMod::LShift, true, 1);
        g.key_down(key(0x10, 2));
        assert!(!g.pop().unwrap().mods.shift());
        let mut k = key(0x10, 3);
        k.system_mods = Mods(Mods::SHIFT);
        g.key_down(k);
        assert!(g.pop().unwrap().mods.shift());
    }

    #[test]
    fn shift_and_ctrl_are_held_back_during_hold_and_settled_after() {
        let g = Gate::new();
        let (shift, ctrl, alt) = (
            PhysMod::LShift as u8,
            PhysMod::RCtrl as u8,
            PhysMod::LAlt as u8,
        );
        // Без задержки модификаторы проходят сразу.
        assert_eq!(g.modifier(PhysMod::LShift, true, 1), Verdict::Pass);
        assert_eq!((g.phys_bits(), g.sys_bits()), (shift, shift));
        assert_eq!(g.settle_mods(), (0, 0));
        // Задержка: клавиша-запуск с Shift.
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        let armed = Armed {
            keys: vec![TypedKey {
                pos: KeyPos {
                    scan: 0x35,
                    extended: false,
                },
                shift: true,
                caps: false,
            }],
            ..Armed::default()
        };
        g.publish(ev.seq, &armed);
        let mut sign = key(0x35, 2);
        sign.system_mods = Mods(Mods::SHIFT);
        assert_eq!(g.key_down(sign), Verdict::Swallow);
        let trigger = g.pop().unwrap();
        assert!(trigger.mods.shift());
        // Человек отпустил Shift и нажал Ctrl: программа пока не знает ни о том, ни о другом.
        assert_eq!(g.modifier(PhysMod::LShift, false, 3), Verdict::Swallow);
        assert_eq!(g.modifier(PhysMod::RCtrl, true, 3), Verdict::Swallow);
        assert_eq!((g.phys_bits(), g.sys_bits()), (ctrl, shift));
        // Alt исполнитель не трогает: он проходит и во время задержки.
        assert_eq!(g.modifier(PhysMod::LAlt, true, 3), Verdict::Pass);
        assert_eq!(g.modifier(PhysMod::LAlt, false, 3), Verdict::Pass);
        assert_eq!(g.sys_bits() & alt, 0);
        // Клавиша во время задержки: модификаторы берутся из наблюдений, а не из системы, где
        // ещё виден прежний Shift и не виден новый Ctrl.
        let mut k = key(0x2F, 4);
        k.system_mods = Mods(Mods::SHIFT);
        assert_eq!(g.key_down(k), Verdict::Swallow);
        let held = g.pop().unwrap();
        assert!(held.mods.ctrl() && !held.mods.shift());
        // После перенабора исполнитель подаёт оба события сам, один раз.
        assert_eq!(g.settle_mods(), (ctrl, shift));
        assert_eq!((g.phys_bits(), g.sys_bits()), (ctrl, ctrl));
        assert_eq!(g.settle_mods(), (0, 0));
        assert!(g.release(held.seq));
        assert_eq!(g.modifier(PhysMod::RCtrl, false, 5), Verdict::Pass);
        assert_eq!(g.sys_bits(), 0);
    }

    #[test]
    fn shift_is_not_held_back_when_engine_is_silent() {
        let g = Gate::new();
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        g.publish(ev.seq, &separators());
        assert_eq!(g.key_down(key(SPACE, 2)), Verdict::Swallow);
        assert_eq!(g.modifier(PhysMod::LShift, true, 3), Verdict::Swallow);
        assert_eq!(g.modifier(PhysMod::LShift, false, 4), Verdict::Swallow);
        // Контроллер молчит дольше предела: Shift проходит, задержка снята.
        assert_eq!(
            g.modifier(PhysMod::LShift, true, 3 + HOLD_LIMIT_MS + 10),
            Verdict::Pass
        );
        assert!(!g.holding());
        assert_eq!(g.stats().hold_trips, 1);
        assert_eq!(g.sys_bits(), PhysMod::LShift as u8);
    }

    #[test]
    fn keys_typed_during_hold_are_held_and_release_waits_for_them() {
        let g = Gate::new();
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        g.publish(ev.seq, &separators());
        assert_eq!(g.key_down(key(SPACE, 2)), Verdict::Swallow);
        let trigger = g.pop().unwrap();
        // Человек печатает дальше, пока идёт перенабор.
        assert_eq!(g.key_down(key(0x10, 3)), Verdict::Swallow);
        assert_eq!(g.key_down(key(0x11, 4)), Verdict::Swallow);
        // Очередь не пуста: задержку снять нельзя.
        assert!(!g.release(trigger.seq));
        let a = g.pop().unwrap();
        assert!(a.held && !g.release(a.seq));
        let b = g.pop().unwrap();
        // Очередь пуста, но номер старый: тоже нельзя.
        assert!(!g.release(a.seq));
        assert!(g.release(b.seq));
        // Задержка снята: следующая клавиша идёт в программу напрямую.
        assert_eq!(g.key_down(key(0x12, 5)), Verdict::Pass);
    }

    #[test]
    fn key_up_passes_after_a_real_key_down_went_through() {
        let g = Gate::new();
        g.key_down(key(0x22, 1));
        let ev = g.pop().unwrap();
        g.publish(ev.seq, &separators());
        assert_eq!(g.key_down(key(SPACE, 2)), Verdict::Swallow);
        let held = g.pop().unwrap();
        assert!(g.release(held.seq));
        // Клавишу всё ещё держат: автоповтор идёт в программу, значит и отпускание должно дойти.
        assert_eq!(g.key_down(key(SPACE, 3)), Verdict::Pass);
        assert_eq!(g.key_up(SPACE, false), Verdict::Pass);
    }

    #[test]
    fn hold_is_dropped_when_engine_is_silent() {
        let g = Gate::new();
        g.key_down(key(0x22, 1000));
        let ev = g.pop().unwrap();
        g.publish(ev.seq, &separators());
        assert_eq!(g.key_down(key(SPACE, 1010)), Verdict::Swallow);
        // Контроллер жив: подаёт признаки жизни, задержка держится дольше предела.
        g.beat(1010 + HOLD_LIMIT_MS);
        assert_eq!(
            g.key_down(key(0x10, 1010 + HOLD_LIMIT_MS + 500)),
            Verdict::Swallow
        );
        // Контроллер замолчал: клавиатура возвращается человеку.
        let late = 1010 + 2 * HOLD_LIMIT_MS + 1;
        assert_eq!(g.key_down(key(0x11, late)), Verdict::Pass);
        assert!(!g.holding());
        assert_eq!(g.stats().hold_trips, 1);
    }

    #[test]
    fn overflow_passes_keys_through_and_is_reported() {
        let g = Gate::new();
        for i in 0..QUEUE_CAP as u32 {
            assert_eq!(g.key_down(key(0x10, i)), Verdict::Pass);
        }
        g.publish(QUEUE_CAP as u64, &separators());
        // Очередь полна: даже клавиша-запуск проходит мимо.
        assert_eq!(g.key_down(key(SPACE, 5000)), Verdict::Pass);
        assert!(!g.holding());
        assert!(g.take_overflow() && !g.take_overflow());
        assert_eq!(g.stats().overflows, 1);
    }

    #[test]
    fn undo_arms_backspace_and_engine_hold_is_released_only_when_idle() {
        let g = Gate::new();
        g.key_down(key(SPACE, 1));
        let ev = g.pop().unwrap();
        g.publish(
            ev.seq,
            &Armed {
                undo: true,
                ..Armed::default()
            },
        );
        assert_eq!(g.key_down(key(BACKSPACE, 2)), Verdict::Swallow);
        let held = g.pop().unwrap();
        assert!(g.release(held.seq));

        assert!(g.engine_hold(10));
        assert!(g.holding());
        assert_eq!(g.key_down(key(0x10, 11)), Verdict::Swallow);
        // Человек успел нажать клавишу: задержку снимет обработка этой клавиши.
        assert!(!g.engine_release());
        let k = g.pop().unwrap();
        assert!(!g.engine_release() && g.release(k.seq));
        assert!(g.engine_hold(20) && g.engine_release());
    }

    #[test]
    fn two_threads_lose_nothing_and_keep_order() {
        let g = Arc::new(Gate::new());
        const N: u64 = 200_000;
        let writer = {
            let g = g.clone();
            std::thread::spawn(move || {
                let mut sent = 0u64;
                while sent < N {
                    if !g.full() {
                        g.key_down(key((sent % 0x30) as u16 + 2, sent as u32));
                        sent += 1;
                    } else {
                        std::thread::yield_now();
                    }
                }
            })
        };
        let mut got = 0u64;
        while got < N {
            match g.pop() {
                Some(ev) => {
                    got += 1;
                    assert_eq!(ev.seq, got);
                    assert_eq!(u64::from(ev.scan), (got - 1) % 0x30 + 2);
                }
                None => std::thread::yield_now(),
            }
        }
        writer.join().unwrap();
        assert!(g.is_empty());
        assert_eq!(g.stats().overflows, 0);
    }
}
