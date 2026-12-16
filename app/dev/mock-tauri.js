// Подделка бэкенда Tauri для проверки окна настроек в обычном браузере (без Windows и без Rust).
// Повторяет форму ответов `ls_settings::Model`, но не его правила: настоящие правила проверяют
// тесты крейта ls-settings. Здесь проверяется только страница.
(() => {
  const state = {
    layouts: [
      { key: "00000409", lang: "en", name: "США", label: "EN", enabled: true, has_dictionary: true, priority: 1, is_new: false },
      { key: "00000419", lang: "ru", name: "Русская", label: "RU", enabled: true, has_dictionary: true, priority: 2, is_new: false },
      { key: "00000422", lang: "uk", name: "Украинская", label: "UA", enabled: true, has_dictionary: true, priority: 3, is_new: false },
      { key: "00000407", lang: "de", name: "Немецкая", label: "DE", enabled: false, has_dictionary: false, priority: null, is_new: true },
    ],
    fix_typing: true, chat_language: true, undo_with_backspace: false, fix_early: true, fix_obvious_when_locked: false,
    paused: false, hide_badge: false, journal: true, updates: true,
    update: { configured: true, current: "0.1.0", phase: "up_to_date", checked_at: 1797170000 },
    license: { configured: true, status: "none", key: null, busy: false, message: null, checked_at: null, warn_offline: false }, problems: [], crashed_last_time: false, journal_path: "C:\\Users\\me\\AppData\\Local\\Typoglot\\journal\\typoglot.jsonl",
    hotkeys: [
      { action: "toggle_pause", title: "Пауза автоматики", value: "Ctrl+Alt+Shift+P", default: "Ctrl+Alt+Shift+P", wired: true, problem: null },
      { action: "undo", title: "Отменить исправление", value: "Pause", default: "Pause", wired: false, problem: null },
      { action: "mark", title: "Отметить: сейчас сработало неправильно", value: "Ctrl+Alt+Shift+M", default: "Ctrl+Alt+Shift+M", wired: true, problem: null },
      { action: "force_fix", title: "Исправить принудительно", value: "Ctrl+Alt+Shift+F", default: "Ctrl+Alt+Shift+F", wired: false, problem: null },
    ],
    excluded_apps: ["windowsterminal"],
    autostart: { status: "disabled" },
    settings_path: "C:\\Users\\User\\AppData\\Local\\Typoglot\\settings.json",
    load_problem: null,
  };
  const calls = [];
  const renumber = () => { let n = 0; state.layouts.forEach((l) => { l.priority = l.enabled ? ++n : null; }); };
  const clone = () => JSON.parse(JSON.stringify(state));
  const handlers = {
    get_state: () => clone(),
    set_layout_enabled: ({ key, enabled }) => { state.layouts.find((l) => l.key === key).enabled = enabled; renumber(); return clone(); },
    move_layout: ({ key, delta }) => {
      const i = state.layouts.findIndex((l) => l.key === key), j = i + delta;
      if (j >= 0 && j < state.layouts.length) { const [x] = state.layouts.splice(i, 1); state.layouts.splice(j, 0, x); }
      renumber(); return clone();
    },
    set_flag: ({ flag, value }) => { state[flag === "fix_obvious_when_locked" ? "fix_obvious_when_locked" : flag] = value; return clone(); },
    set_hotkey: ({ action, text }) => {
      if (text && /^[A-Z]$/.test(text)) throw "«" + text + "» мешало бы обычному набору: добавьте Ctrl, Alt или Win";
      const taken = state.hotkeys.find((k) => k.action !== action && k.value === text);
      if (text && taken) throw "«" + text + "» уже занято: " + taken.title;
      state.hotkeys.find((k) => k.action === action).value = text; return clone();
    },
    add_excluded_app: ({ name }) => {
      const n = name.split(/[\\/]/).pop().toLowerCase().replace(/\.exe$/, "");
      if (!n) throw "введите имя программы, например chrome или notepad";
      if (!state.excluded_apps.includes(n)) state.excluded_apps.push(n);
      state.excluded_apps.sort(); return clone();
    },
    remove_excluded_app: ({ name }) => { state.excluded_apps = state.excluded_apps.filter((a) => a !== name); return clone(); },
    set_autostart: ({ enabled }) => { state.autostart = { status: enabled ? "enabled" : "disabled" }; return clone(); },
    // Как у программы: итог проверки приходит событием, ответ команды тот же.
    check_update: () => { state.update = { configured: true, current: "0.1.0", phase: "available", version: "0.2.0", notes: "Исправлены лишние смены языка.\n<b>не разметка</b>", checked_at: 1797180000 }; window.__mock.emit("state-changed", clone()); return clone(); },
    install_update: () => { state.update = { configured: true, current: "0.1.0", phase: "downloading", version: "0.2.0", percent: 40, checked_at: 1797180000 }; window.__mock.emit("state-changed", clone()); return null; },
    license_activate: ({ key }) => {
      if (/^tg-/i.test(key) || key.toUpperCase() === "FRIENDS-2026") {
        state.license = { configured: true, status: "active", plan: key.toUpperCase() === "FRIENDS-2026" ? "promo" : "full", ends: null, until: 1799900000,
          key: "TG-G546R-HUFU8-GHPUC-G2WJM", busy: false, message: null, checked_at: 1797300000, warn_offline: false };
        window.__mock.emit("state-changed", clone());
        return clone();
      }
      state.license = { ...state.license, message: "Такого промокода нет или он выключен." };
      window.__mock.emit("state-changed", clone());
      throw state.license.message;
    },
    license_refresh: () => clone(),
    license_release: () => { state.license = { configured: true, status: "none", key: null, busy: false, message: null, checked_at: 1797300000, warn_offline: false }; window.__mock.emit("state-changed", clone()); return clone(); },
    running_apps: () => ["chrome", "code", "notepad", "telegram", "windowsterminal"],
  };
  const listeners = {};
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { calls.push([cmd, args]); const f = handlers[cmd]; if (!f) throw "нет команды " + cmd; return f(args || {}); } },
    event: { listen: async (name, cb) => { (listeners[name] ||= []).push(cb); } },
  };
  window.__mock = { state, calls, emit: (name, payload) => (listeners[name] || []).forEach((cb) => cb({ payload })) };
})();
