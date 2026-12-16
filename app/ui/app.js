// Окно настроек. Всё решает программа (Rust); здесь только показ и передача команд.
(() => {
  "use strict";

  const tauri = window.__TAURI__;
  const invoke = (cmd, args) => tauri.core.invoke(cmd, args || {});
  const root = document.getElementById("app");
  const toast = document.getElementById("toast");

  let state = null;
  let capturing = null; // действие горячей клавиши, для которого ждём сочетание
  let picker = null; // список запущенных программ, если открыт
  let toastTimer = 0;

  // ---------- помощники ----------
  function h(tag, attrs, ...children) {
    const el = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v === false || v == null) continue;
      if (k === "class") el.className = v;
      else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
      else if (k === "checked" || k === "disabled" || k === "value") el[k] = v;
      else el.setAttribute(k, v === true ? "" : v);
    }
    for (const c of children.flat()) {
      if (c == null || c === false) continue;
      el.append(c.nodeType ? c : document.createTextNode(String(c)));
    }
    return el;
  }

  function showError(message) {
    toast.textContent = String(message);
    toast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { toast.hidden = true; }, 6000);
  }

  // Вызвать команду программы; ответ — новое состояние.
  async function act(cmd, args) {
    try {
      state = await invoke(cmd, args);
      render();
    } catch (e) {
      showError(e);
      render();
    }
  }

  // Вызвать команду, которая не возвращает состояние: новое состояние придёт событием.
  async function run(cmd, args) {
    try { await invoke(cmd, args); } catch (e) { showError(e); }
  }

  function toggle(key, label, note, checked, onchange, disabled) {
    const input = h("input", { type: "checkbox", role: "switch", "data-k": key, checked, disabled, onchange: (e) => onchange(e.target.checked) });
    return h("label", { class: "row" },
      h("span", { class: "grow" }, h("span", { class: "title" }, label), note ? h("span", { class: "note" }, note) : null),
      h("span", { class: "switch" }, input, h("span", { class: "track" })));
  }

  // ---------- разделы ----------
  function languagesCard() {
    const rows = state.layouts.map((l, i) => {
      const subtitle = [
        l.has_dictionary ? null : "нет словаря: участвует только в выборе языка чата",
      ].filter(Boolean).join(" · ");
      return h("div", { class: "row" },
        h("input", { type: "checkbox", class: "plain", "data-k": "layout:" + l.key, checked: l.enabled, "aria-label": "Участвует в автоматике: " + l.name,
          onchange: (e) => act("set_layout_enabled", { key: l.key, enabled: e.target.checked }) }),
        h("span", { class: "chip" + (l.enabled ? "" : " off") }, l.label),
        h("span", { class: "grow" },
          h("span", { class: "title" }, l.name, l.is_new ? h("span", { class: "tag" }, "новая") : null),
          subtitle ? h("span", { class: "note" }, subtitle) : null),
        h("span", { class: "rank", "aria-label": "Приоритет" }, l.priority ?? ""),
        h("button", { class: "icon", "data-k": "up:" + l.key, title: "Выше", "aria-label": "Выше: " + l.name, disabled: i === 0,
          onclick: () => act("move_layout", { key: l.key, delta: -1 }) }, "▲"),
        h("button", { class: "icon", "data-k": "down:" + l.key, title: "Ниже", "aria-label": "Ниже: " + l.name, disabled: i === state.layouts.length - 1,
          onclick: () => act("move_layout", { key: l.key, delta: 1 }) }, "▼"));
    });
    return h("section", { class: "card" },
      h("h2", null, "Языки"),
      h("p", { class: "lead small" },
        "Список берётся из клавиатур Windows и обновляется сам. Отметьте языки для автоматики. ",
        "Если слово подходит двум языкам (например, русскому и украинскому), выбирается язык по тексту в окне, ",
        "а при равенстве — тот, что выше в списке."),
      state.layouts.length ? rows : h("p", { class: "muted" }, "Система не сообщила ни одной клавиатуры."));
  }

  function behaviourCard() {
    const set = (flag) => (value) => act("set_flag", { flag, value });
    return h("section", { class: "card" },
      h("h2", null, "Работа"),
      toggle("flag:fix_typing", "Исправлять слова, набранные не в той раскладке", null, state.fix_typing, set("fix_typing")),
      toggle("flag:chat_language", "Включать язык чата до первой буквы", null, state.chat_language, set("chat_language")),
      toggle("flag:fix_early", "Исправлять слово, не дожидаясь пробела", "Когда по первым буквам уже ясно, что раскладка не та. Иначе слово исправляется после пробела",
        state.fix_early, set("fix_early")),
      toggle("flag:undo_with_backspace", "Backspace сразу после исправления отменяет его", null, state.undo_with_backspace, set("undo_with_backspace")),
      toggle("flag:fix_obvious", "Исправлять очевидное, даже если раскладку выбрали вручную", "По умолчанию выбор человека сильнее автоматики",
        state.fix_obvious_when_locked, set("fix_obvious_when_locked")),
      toggle("flag:paused", "Пауза автоматики", "Плашка и список языков продолжают работать", state.paused, set("paused")),
      toggle("flag:journal", "Вести журнал работы", "Когда программа запущена, что она решила и почему остановилась. Только коды, числа и названия программ: набранного текста и текста с экрана в журнале нет. Файл остаётся на этом компьютере",
        state.journal, set("journal")));
  }

  function when(seconds) {
    return new Date(seconds * 1000).toLocaleString("ru-RU", { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
  }

  // Обновления (ADR-045). Программа только сообщает о новой версии; ставит её кнопка здесь.
  function updatesCard() {
    const u = state.update;
    if (!u || !u.configured) return null;
    const busy = u.phase === "checking" || u.phase === "downloading" || u.phase === "installing";
    // Ответ проверки приходит событием («проверяю», потом итог); ответ самой команды страницу не
    // перестраивает ещё раз. Вторая перестройка с тем же итогом заменяла кнопку «Установить»
    // новой, и нажатие в этот миг пропадало (CI PR 29, повтор 8 из 8: элемент нажатой кнопки
    // уже не жил, программа нажатия не получила).
    const checkButton = (label) => h("button", { "data-k": "update:check", disabled: busy, onclick: () => run("check_update") }, label || "Проверить сейчас");
    const installButton = (label) => h("button", { class: "primary", "data-k": "update:install", onclick: () => run("install_update") }, label);
    const line = (title, note, ...buttons) => h("div", { class: "row" },
      h("span", { class: "grow" }, h("span", { class: "title" }, title), note ? h("span", { class: "note" }, note) : null), ...buttons);
    let status;
    switch (u.phase) {
      case "checking":
        status = line("Проверяю, нет ли новой версии…"); break;
      case "up_to_date":
        status = line("У вас последняя версия", u.checked_at ? "Проверено " + when(u.checked_at) : null, checkButton()); break;
      case "available":
        status = [
          line("Доступна версия " + u.version, "Программа закроется на время установки и запустится снова. Настройки сохранятся.",
            installButton("Установить и перезапустить")),
          // Описание версии приходит из сети: показывается как текст, не как разметка.
          u.notes ? h("div", { class: "notes", "data-k": "update:notes" }, u.notes) : null];
        break;
      case "downloading":
        status = line("Загружается версия " + u.version + (u.percent == null ? "…" : ": " + u.percent + " %")); break;
      case "installing":
        status = line("Запускается установщик", "Программа сейчас закроется и запустится уже новой версии."); break;
      case "failed":
        status = u.step === "install"
          ? line("Версия " + (u.version || "") + " не установлена", u.why, installButton("Повторить"), checkButton())
          : line("Не удалось проверить обновления", u.why, checkButton("Проверить ещё раз"));
        break;
      default:
        status = line("Проверки в этом запуске ещё не было", null, checkButton());
    }
    return h("section", { class: "card", "data-k": "update:card" },
      h("h2", null, "Обновления"),
      h("p", { class: "lead small" }, "Установлена версия " + u.current + "."),
      status,
      toggle("flag:updates", "Проверять обновления", "Раз в сутки программа читает с сайта typoglot.com один файл с номером версии. О вас и вашем компьютере она при этом ничего не сообщает. Обновление ставится только после вашего нажатия.",
        state.updates, (value) => act("set_flag", { flag: "updates", value })));
  }

  // Лицензия (ADR-046). Ключ или промокод уходит на typoglot.com вместе со случайным номером
  // установки; ответ проверяется по подписи. Пока лицензия ничего в программе не выключает.
  function licenseCard() {
    const l = state.license;
    if (!l || !l.configured) return null;
    const date = (s) => new Date(s * 1000).toLocaleDateString("ru-RU", { day: "numeric", month: "long", year: "numeric" });
    const plan = { full: "Полная лицензия", promo: "Подарочная лицензия", test: "Лицензия для проверки" }[l.plan] || "Лицензия";
    const line = (title, note, ...buttons) => h("div", { class: "row" },
      h("span", { class: "grow" }, h("span", { class: "title" }, title), note ? h("span", { class: "note" }, note) : null), ...buttons);
    const input = h("input", { type: "text", id: "license-key", placeholder: "Ключ TG-… или промокод", "aria-label": "Ключ или промокод",
      autocomplete: "off", spellcheck: "false", disabled: l.busy, onkeydown: (e) => { if (e.key === "Enter") send(); } });
    const send = () => { const v = input.value.trim(); if (v) run("license_activate", { key: v }); };
    const entry = h("div", { class: "add" }, input,
      h("button", { class: "primary", "data-k": "license:activate", disabled: l.busy, onclick: send }, l.busy ? "Проверяю…" : "Активировать"));
    let status;
    switch (l.status) {
      case "active":
        status = [line(plan + (l.ends ? " до " + date(l.ends) : ", бессрочная"),
            "Ключ " + l.key + (l.warn_offline ? ". Программа давно не связывалась с typoglot.com: подключитесь к интернету до " + date(l.until) + "." : ""),
            h("button", { "data-k": "license:release", disabled: l.busy, onclick: () => run("license_release") }, "Освободить этот компьютер"))];
        break;
      case "expired":
        status = [line("Срок лицензии закончился " + date(l.ends), "Введите новый ключ или промокод."), entry]; break;
      case "needs_check":
        status = [line("Лицензию нужно подтвердить", "Программа больше 30 дней не связывалась с typoglot.com.",
          h("button", { class: "primary", "data-k": "license:refresh", disabled: l.busy, onclick: () => run("license_refresh") }, "Подтвердить")), entry];
        break;
      case "invalid":
        status = [line("Запись лицензии на этом компьютере повреждена", "Введите ключ ещё раз."), entry]; break;
      default:
        status = [line("Программа не активирована", "Введите ключ из письма о покупке или промокод."), entry];
    }
    return h("section", { class: "card", "data-k": "license:card" },
      h("h2", null, "Лицензия"),
      ...status,
      l.message ? h("p", { class: "problem", role: "alert" }, l.message) : null,
      h("p", { class: "muted small" }, "Для проверки программа отправляет на typoglot.com только ключ и случайный номер этой установки. Набранный текст никуда не уходит."));
  }

  function badgeCard() {
    return h("section", { class: "card" },
      h("h2", null, "Плашка раскладки"),
      toggle("flag:hide_badge", "Скрыть плашку у указателя мыши", "Маленькая метка рядом с указателем показывает, какая раскладка включена на самом деле",
        state.hide_badge, (value) => act("set_flag", { flag: "hide_badge", value })));
  }

  // Имя клавиши из события браузера в запись, понятную программе.
  function keyName(code) {
    let m;
    if ((m = /^Key([A-Z])$/.exec(code))) return m[1];
    if ((m = /^Digit(\d)$/.exec(code))) return m[1];
    if (/^F\d{1,2}$/.test(code)) return code;
    const map = { Pause: "Pause", ScrollLock: "ScrollLock", PrintScreen: "PrintScreen", Insert: "Insert", Delete: "Delete",
      Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown", ArrowUp: "Up", ArrowDown: "Down",
      ArrowLeft: "Left", ArrowRight: "Right", Space: "Space" };
    return map[code] || null;
  }

  function onCaptureKey(e) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.code === "Escape") { stopCapture(); return; }
    if (/^(Control|Shift|Alt|Meta)(Left|Right)$/.test(e.code)) return; // ждём основную клавишу
    const key = keyName(e.code);
    if (!key) { showError("Эту клавишу нельзя использовать в сочетании"); return; }
    const parts = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    if (e.metaKey) parts.push("Win");
    parts.push(key);
    const action = capturing;
    stopCapture();
    act("set_hotkey", { action, text: parts.join("+") });
  }

  function startCapture(action) {
    capturing = action;
    window.addEventListener("keydown", onCaptureKey, true);
    render();
  }

  function stopCapture() {
    capturing = null;
    window.removeEventListener("keydown", onCaptureKey, true);
    render();
  }

  function hotkeysCard() {
    const rows = state.hotkeys.map((k) => {
      const isCapturing = capturing === k.action;
      return h("div", { class: "row" },
        h("span", { class: "grow" },
          h("span", { class: "title" }, k.title),
          k.problem ? h("span", { class: "problem" }, k.problem) : null,
          k.wired ? null : h("span", { class: "note" }, "Сохраняется; начнёт работать после подключения исправления слов")),
        h("button", { class: isCapturing ? "capturing" : "", "data-k": "hk:" + k.action, onclick: () => (isCapturing ? stopCapture() : startCapture(k.action)) },
          isCapturing ? "Нажмите сочетание… (Esc — отмена)" : h("kbd", { class: "combo" + (k.value ? "" : " empty") }, k.value || "не назначено")),
        h("button", { class: "icon", "data-k": "hkdef:" + k.action, title: "Вернуть по умолчанию", "aria-label": "По умолчанию: " + k.title, disabled: k.value === k.default,
          onclick: () => act("set_hotkey", { action: k.action, text: k.default }) }, "↺"),
        h("button", { class: "icon", "data-k": "hkoff:" + k.action, title: "Снять сочетание", "aria-label": "Снять: " + k.title, disabled: !k.value,
          onclick: () => act("set_hotkey", { action: k.action, text: null }) }, "✕"));
    });
    return h("section", { class: "card" },
      h("h2", null, "Горячие клавиши"),
      h("p", { class: "lead small" }, "Нажмите на сочетание и введите новое. Одиночные буквы и цифры не подходят: они мешали бы набору."),
      rows);
  }

  function autostartCard() {
    const a = state.autostart;
    const enabled = a.status === "enabled";
    const blocked = a.status === "blocked_by_system";
    const unavailable = a.status === "unavailable";
    let note = "При входе в Windows программа запускается в фоне, без окна";
    if (blocked) note = a.reason;
    if (unavailable) note = a.reason;
    return h("section", { class: "card" },
      h("h2", null, "Запуск"),
      toggle("autostart", "Запускать при входе в Windows", note, enabled, (value) => act("set_autostart", { enabled: value }), unavailable));
  }

  async function openPicker() {
    try { picker = await invoke("running_apps"); } catch (e) { showError(e); picker = []; }
    render();
  }

  function appsCard() {
    const input = h("input", { type: "text", id: "app-name", placeholder: "Имя программы, например chrome или notepad", "aria-label": "Имя программы",
      onkeydown: (e) => { if (e.key === "Enter") addTyped(); } });
    const addTyped = () => {
      const v = input.value.trim();
      if (v) act("add_excluded_app", { name: v });
    };
    const chips = state.excluded_apps.map((name) =>
      h("span", { class: "app" }, name,
        h("button", { "aria-label": "Убрать из списка: " + name, title: "Убрать", onclick: () => act("remove_excluded_app", { name }) }, "×")));
    const candidates = picker ? picker.filter((n) => !state.excluded_apps.includes(n)) : null;
    return h("section", { class: "card" },
      h("h2", null, "Программы без автоматики"),
      h("p", { class: "lead small" }, "В этих программах слова не исправляются."),
      chips.length ? h("div", { class: "apps" }, chips) : h("p", { class: "muted small" }, "Список пуст."),
      h("div", { class: "add" }, input, h("button", { class: "primary", onclick: addTyped }, "Добавить"),
        h("button", { onclick: () => (picker ? ((picker = null), render()) : openPicker()) }, picker ? "Скрыть запущенные" : "Из запущенных")),
      candidates ? (candidates.length
        ? h("div", { class: "picker" }, candidates.map((n) => h("button", { onclick: () => act("add_excluded_app", { name: n }) }, n)))
        : h("p", { class: "muted small" }, "Других запущенных программ с окнами нет.")) : null);
  }

  function render() {
    if (!state) return;
    const focusedId = document.activeElement && document.activeElement.id;
    const focusedKey = document.activeElement && document.activeElement.dataset && document.activeElement.dataset.k;
    const typed = document.getElementById("app-name");
    const typedValue = typed ? typed.value : "";
    const typedKey = document.getElementById("license-key");
    const typedKeyValue = typedKey ? typedKey.value : "";
    const scroll = window.scrollY;
    root.replaceChildren(...[
      h("h1", null, "Typoglot"),
      h("p", { class: "lead" }, "Настройки применяются сразу и сохраняются сами."),
      state.load_problem ? h("div", { class: "banner error", role: "alert" },
        "Файл настроек не удалось прочитать, поэтому взяты значения по умолчанию. Испорченный файл сохранён рядом с расширением .bad. Причина: " + state.load_problem) : null,
      ...(state.problems || []).map((text) => h("div", { class: "banner error", role: "alert" },
        text + ". Попробуйте выйти из программы через значок у часов и запустить её снова.")),
      state.crashed_last_time ? h("div", { class: "banner small" },
        "В прошлый раз программа закрылась из-за сбоя. Запись о нём без набранного текста сохранена в журнале работы.") : null,
      state.update && state.update.configured && state.update.phase === "available" ? h("div", { class: "banner row", role: "status", "data-k": "update:banner" },
        h("span", { class: "grow" }, "Доступна версия " + state.update.version + ". Программа закроется на время установки и запустится снова."),
        h("button", { class: "primary", "data-k": "update:install-top", onclick: () => run("install_update") }, "Установить")) : null,
      languagesCard(), behaviourCard(), badgeCard(), hotkeysCard(), autostartCard(), licenseCard(), updatesCard(), appsCard(),
      h("p", { class: "footer" }, "Файл настроек: " + state.settings_path,
        state.journal_path ? h("br") : null, state.journal_path ? "Журнал работы: " + state.journal_path : null)].filter(Boolean));
    const again = document.getElementById("app-name");
    if (again) again.value = typedValue;
    if (focusedId === "app-name" && again) again.focus();
    const keyAgain = document.getElementById("license-key");
    if (keyAgain) keyAgain.value = typedKeyValue;
    if (focusedId === "license-key" && keyAgain) keyAgain.focus();
    if (focusedKey) {
      const el = root.querySelector('[data-k="' + CSS.escape(focusedKey) + '"]');
      if (el && !el.disabled) el.focus();
    }
    window.scrollTo(0, scroll);
  }

  // ---------- запуск ----------
  invoke("get_state").then((s) => { state = s; render(); }).catch(showError);
  // Программа сообщает о состоянии и тогда, когда для окна ничего не изменилось: например, при
  // каждой смене окна на переднем плане (у него своя раскладка). Страница строится заново
  // целиком, и нажатие, пришедшее во время такой перестройки, пропадает: кнопка, на которую
  // нажали, уже удалена. Так терялся первый щелчок по окну настроек сразу после перехода в него
  // из другого окна (CI PR 28: окно на передний план, перестройка через 15 мс, нажатие
  // «Установить» не дошло до программы). Поэтому то же самое состояние не перерисовывается.
  tauri.event.listen("state-changed", (e) => {
    if (state && JSON.stringify(e.payload) === JSON.stringify(state)) return;
    state = e.payload;
    if (!capturing) render();
  });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && picker) { picker = null; render(); } });
})();
