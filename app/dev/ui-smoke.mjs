// Проверка окна настроек в Chromium с подделкой бэкенда: `node app/dev/ui-smoke.mjs [папка для снимков]`.
// Нужен пакет playwright (в CI не запускается).
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import path from "node:path";
import fs from "node:fs";
import http from "node:http";

// playwright подключается через require, чтобы работал NODE_PATH с глобально установленным пакетом.
const { chromium } = createRequire(import.meta.url)("playwright");
const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.join(here, "..", "ui");
const shots = process.argv[2] || path.join(here, "shots");
fs.mkdirSync(shots, { recursive: true });

const mock = fs.readFileSync(path.join(here, "mock-tauri.js"), "utf8");
const server = http.createServer((req, res) => {
  const file = path.join(ui, req.url === "/" ? "index.html" : decodeURIComponent(req.url.slice(1)));
  if (!file.startsWith(ui) || !fs.existsSync(file)) { res.writeHead(404); res.end(); return; }
  const type = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" }[path.extname(file)] || "text/plain";
  res.writeHead(200, { "content-type": type + "; charset=utf-8" });
  res.end(fs.readFileSync(file));
});
await new Promise((r) => server.listen(0, r));
const url = `http://127.0.0.1:${server.address().port}/`;

let failures = 0;
const check = (cond, what) => { if (!cond) { failures++; console.error("НЕ ПРОШЛО:", what); } else console.log("ok:", what); };

const browser = await chromium.launch();
for (const scheme of ["light", "dark"]) {
  const ctx = await browser.newContext({ viewport: { width: 560, height: 900 }, colorScheme: scheme, deviceScaleFactor: 2 });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await page.addInitScript(mock);
  await page.goto(url);
  await page.waitForSelector("h1");
  await page.screenshot({ path: path.join(shots, `settings-${scheme}.png`), fullPage: true });

  if (scheme === "light") {
    check((await page.locator(".card").count()) === 8, "восемь разделов");
    check((await page.locator("text=новая").count()) === 1, "новая клавиатура помечена");
    check((await page.locator("text=нет словаря").count()) === 1, "у языка без словаря есть пояснение");

    // Порядок: поднять украинскую выше русской.
    await page.click('[data-k="up:00000422"]');
    const order = await page.locator('.row .chip').allTextContents();
    check(order.slice(0, 3).join() === "EN,UA,RU", "приоритет меняется кнопкой «Выше»: " + order.join());
    check(await page.evaluate(() => document.activeElement?.dataset.k) === "up:00000422", "фокус остаётся на кнопке после перерисовки");

    // Включить немецкую.
    await page.check('[data-k="layout:00000407"]');
    check((await page.locator('.row .rank').allTextContents()).filter(Boolean).length === 4, "включённая получает номер приоритета");

    // Флаги.
    await page.check('[data-k="flag:paused"]');
    check(await page.evaluate(() => window.__mock.state.paused) === true, "пауза включилась");
    check(await page.locator(".banner.error").count() === 0, "без сбоев окно не показывает тревожных сообщений");
    check((await page.textContent("#app")).includes("Журнал работы: "), "путь к журналу работы виден внизу окна");
    await page.uncheck('[data-k="flag:journal"]');
    check(await page.evaluate(() => window.__mock.state.journal) === false, "журнал работы можно выключить");
    await page.check('[data-k="flag:journal"]');
    await page.evaluate(() => { window.__mock.state.problems = ["Исправление слов и выбор языка по окну не запущены: перехват клавиатуры не установлен"]; window.__mock.state.crashed_last_time = true; window.__mock.emit("state-changed", window.__mock.state); });
    await page.waitForSelector(".banner.error");
    check((await page.textContent(".banner.error")).includes("не запущены"), "окно говорит, что исправление не запустилось");
    check((await page.textContent("#app")).includes("закрылась из-за сбоя"), "окно говорит о сбое в прошлый раз");
    await page.screenshot({ path: path.join(shots, "problem.png"), fullPage: true });
    await page.evaluate(() => { window.__mock.state.problems = []; window.__mock.state.crashed_last_time = false; window.__mock.emit("state-changed", window.__mock.state); });
    await page.check('[data-k="flag:hide_badge"]');
    check(await page.evaluate(() => window.__mock.state.hide_badge) === true, "плашку можно скрыть");

    // Горячая клавиша: захват сочетания.
    await page.click('[data-k="hk:undo"]');
    check((await page.locator('button.capturing').count()) === 1, "кнопка ждёт сочетание");
    await page.keyboard.down("Control"); await page.keyboard.down("Alt");
    await page.keyboard.press("KeyU");
    await page.keyboard.up("Alt"); await page.keyboard.up("Control");
    check(await page.evaluate(() => window.__mock.state.hotkeys[1].value) === "Ctrl+Alt+U", "сочетание записано как Ctrl+Alt+U");
    // Занятое сочетание.
    await page.click('[data-k="hk:force_fix"]');
    await page.keyboard.down("Control"); await page.keyboard.down("Alt"); await page.keyboard.down("Shift");
    await page.keyboard.press("KeyP");
    await page.keyboard.up("Shift"); await page.keyboard.up("Alt"); await page.keyboard.up("Control");
    await page.waitForSelector("#toast:not([hidden])");
    check((await page.textContent("#toast")).includes("уже занято"), "занятое сочетание показывает причину");
    await page.screenshot({ path: path.join(shots, "settings-error.png") });
    // Esc отменяет захват.
    await page.click('[data-k="hk:force_fix"]');
    await page.keyboard.press("Escape");
    check((await page.locator('button.capturing').count()) === 0, "Esc отменяет ввод сочетания");

    // Программы.
    await page.fill("#app-name", "C:\\Program Files\\Zoom\\Zoom.exe");
    await page.press("#app-name", "Enter");
    check((await page.locator(".app").allTextContents()).some((t) => t.startsWith("zoom")), "программа добавлена по полному пути");
    await page.click("text=Из запущенных");
    check((await page.locator(".picker button").count()) === 4, "в списке запущенных нет уже исключённых");
    await page.click('.picker button:has-text("notepad")');
    check((await page.locator(".app").allTextContents()).some((t) => t.startsWith("notepad")), "программа выбрана из запущенных");
    await page.click('button[aria-label="Убрать из списка: zoom"]');
    check(!(await page.locator(".app").allTextContents()).some((t) => t.startsWith("zoom")), "программа убрана");

    // Событие от программы обновляет страницу.
    await page.evaluate(() => { window.__mock.state.layouts.push({ key: "00000415", lang: "pl", name: "Польская", label: "PL", enabled: false, has_dictionary: false, priority: null, is_new: true }); window.__mock.emit("state-changed", JSON.parse(JSON.stringify(window.__mock.state))); });
    check((await page.locator("text=Польская").count()) === 1, "новая клавиатура появляется без перезапуска окна");

    // Обновления (ADR-045): программа сообщает о версии, ставит только кнопка.
    check((await page.textContent('[data-k="update:card"]')).includes("Установлена версия 0.1.0"), "раздел обновлений показывает версию программы");
    check((await page.locator('[data-k="update:banner"]').count()) === 0, "пока новой версии нет, полосы об обновлении нет");
    await page.uncheck('[data-k="flag:updates"]');
    check(await page.evaluate(() => window.__mock.state.updates) === false, "проверку обновлений можно выключить");
    await page.check('[data-k="flag:updates"]');
    await page.click('[data-k="update:check"]');
    check((await page.textContent('[data-k="update:banner"]')).includes("Доступна версия 0.2.0"), "после проверки видна полоса о новой версии");
    check(await page.evaluate(() => !window.__mock.calls.some((c) => c[0] === "install_update")), "найденная версия сама не ставится");
    check((await page.locator('[data-k="update:notes"] b').count()) === 0 && (await page.textContent('[data-k="update:notes"]')).includes("<b>не разметка</b>"), "описание версии из сети показано текстом, не разметкой");
    await page.screenshot({ path: path.join(shots, "update-available.png"), fullPage: true });
    await page.click('[data-k="update:install"]');
    check((await page.textContent('[data-k="update:card"]')).includes("Загружается версия 0.2.0: 40 %"), "после нажатия видна загрузка с долей");
    check((await page.locator('[data-k="update:check"]').count()) === 0 && (await page.locator('[data-k="update:install"]').count()) === 0, "во время загрузки кнопок проверки и установки нет");
    const showUpdate = (update) => page.evaluate((u) => { window.__mock.state.update = u; window.__mock.emit("state-changed", JSON.parse(JSON.stringify(window.__mock.state))); }, update);
    await showUpdate({ configured: true, current: "0.1.0", phase: "installing", version: "0.2.0", checked_at: 1797180000 });
    check((await page.textContent('[data-k="update:card"]')).includes("Запускается установщик"), "перед перезапуском окно говорит, что программа закроется");
    await showUpdate({ configured: true, current: "0.1.0", phase: "failed", step: "install", version: "0.2.0", why: "подпись не сошлась", checked_at: 1797180000 });
    check((await page.textContent('[data-k="update:card"]')).includes("подпись не сошлась") && (await page.locator('[data-k="update:install"]').count()) === 1, "неудачную установку можно повторить, причина видна");
    await showUpdate({ configured: true, current: "0.1.0", phase: "failed", step: "check", version: null, why: "нет сети", checked_at: null });
    check((await page.textContent('[data-k="update:card"]')).includes("Не удалось проверить обновления") && (await page.locator('[data-k="update:install"]').count()) === 0, "неудачная проверка: причина и кнопка повторить, ставить нечего");
    await showUpdate({ configured: false, current: "0.1.0", phase: "idle", checked_at: null });
    check((await page.locator('[data-k="update:card"]').count()) === 0, "в сборке без адреса обновлений раздела нет");
    await showUpdate({ configured: true, current: "0.1.0", phase: "up_to_date", checked_at: 1797170000 });

    // Лицензия (ADR-046): ключ или промокод, отказ словами, освобождение компьютера.
    check((await page.textContent('[data-k="license:card"]')).includes("Программа не активирована"), "без ключа раздел лицензии предлагает ввести ключ");
    await page.fill("#license-key", "nope-code");
    await page.click('[data-k="license:activate"]');
    await page.waitForSelector('[data-k="license:card"] .problem');
    check((await page.textContent('[data-k="license:card"] .problem')).includes("Такого промокода нет"), "отказ сервера виден словами");
    check(await page.inputValue("#license-key") === "nope-code", "набранный ключ не стирается после отказа");
    await page.fill("#license-key", "friends-2026");
    await page.press("#license-key", "Enter");
    check((await page.textContent('[data-k="license:card"]')).includes("Подарочная лицензия, бессрочная"), "промокод даёт подарочную лицензию");
    check((await page.textContent('[data-k="license:card"]')).includes("TG-G546R"), "выданный ключ виден в окне");
    await page.screenshot({ path: path.join(shots, "license-active.png"), fullPage: true });
    await page.click('[data-k="license:release"]');
    check((await page.locator("#license-key").count()) === 1, "после освобождения можно ввести ключ снова");
    await page.evaluate(() => { const s = JSON.parse(JSON.stringify(window.__mock.state)); s.license.configured = false; window.__mock.emit("state-changed", s); });
    check((await page.locator('[data-k="license:card"]').count()) === 0, "в сборке без ключа проверки раздела лицензии нет");
    await page.evaluate(() => window.__mock.emit("state-changed", JSON.parse(JSON.stringify(window.__mock.state))));

    // Автозапуск: причина блокировки видна.
    await page.evaluate(() => { const s = JSON.parse(JSON.stringify(window.__mock.state)); s.autostart = { status: "blocked_by_system", reason: "Автозапуск выключен в диспетчере задач" }; window.__mock.emit("state-changed", s); });
    check((await page.locator("text=выключен в диспетчере задач").count()) === 1, "причина блокировки автозапуска показана");
    await page.screenshot({ path: path.join(shots, "settings-after.png"), fullPage: true });

    // Узкое окно: без горизонтальной прокрутки.
    await page.setViewportSize({ width: 360, height: 800 });
    check(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), "в узком окне нет горизонтальной прокрутки");
  }
  check(errors.length === 0, `нет ошибок в консоли (${scheme}): ${errors.join("; ")}`);
  await ctx.close();
}
await browser.close();
server.close();
process.exit(failures ? 1 : 0);
