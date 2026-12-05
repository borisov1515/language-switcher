// Builds review sheets (HTML with live iframes of the mock pages) and prints each to a one-page PDF.
// Usage: node make_pdf.js <siteDir> <outDir>
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const [siteDir, outDir] = process.argv.slice(2).map(p => path.resolve(p));
const SITE = 'file://' + siteDir;
fs.mkdirSync(outDir, { recursive: true });

const W = 1600;
const CSS = `
@font-face{font-family:Manrope;src:url(${SITE}/assets/fonts/Manrope-VF.ttf);font-weight:200 800}
@font-face{font-family:Inter;src:url(${SITE}/assets/fonts/Inter-VF.ttf);font-weight:100 900}
@font-face{font-family:"JetBrains Mono";src:url(${SITE}/assets/fonts/JetBrainsMono-VF.ttf);font-weight:100 800}
@page{margin:0}
*{box-sizing:border-box}
html,body{margin:0}
body{width:${W}px;background:#E4E1DA;color:#1C2360;font:400 17px/27px Inter;-webkit-font-smoothing:antialiased}
.sheet{padding:64px 80px 80px}
.head{display:grid;grid-template-columns:minmax(0,5fr) minmax(0,7fr);gap:48px;align-items:start;margin-bottom:48px}
.num{font:700 15px/20px "JetBrains Mono";color:#565C7C}
h1{font:800 44px/50px Manrope;letter-spacing:-.025em;margin:8px 0 0}
.sub{color:#565C7C;margin-top:10px}
ul.notes{margin:0;padding:0;list-style:none}
ul.notes li{padding:10px 0;border-top:1px solid #C9C5BB}
ul.notes li:last-child{border-bottom:1px solid #C9C5BB}
b{font-weight:600}
code{font:500 15px/1 "JetBrains Mono"}
.frames{display:flex;gap:32px;align-items:flex-start}
.frame{flex:none;border:1px solid #BDB9AF;background:#fff;overflow:hidden}
.frame--phone{border-radius:28px;border:6px solid #1C2360}
.frame iframe{display:block;border:0}
.cap{font:500 13px/18px Inter;color:#565C7C;margin:0 0 10px}
.col{flex:none}
.stack>*+*{margin-top:48px}
/* cover and text sheets */
.dark{background:#1C2360;color:#F6F4EF;height:900px;padding:96px 80px;position:relative}
.dark img.wm{width:300px;display:block}
.dark h1{font:800 88px/92px Manrope;letter-spacing:-.03em;margin-top:150px}
.dark .sub{color:#B4BBE3;font-size:20px;line-height:30px;margin-top:20px}
.dark ol{position:absolute;right:80px;top:96px;width:520px;margin:0;padding:0;list-style:none;counter-reset:n}
.dark ol li{counter-increment:n;display:flex;gap:20px;padding:13px 0;border-top:1px solid #39448F;font-size:18px}
.dark ol li:last-child{border-bottom:1px solid #39448F}
.dark ol li::before{content:counter(n,decimal-leading-zero);font:700 15px/27px "JetBrains Mono";color:#FF5B2E}
.text{min-height:900px}
.cols{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:48px}
.cols h2{font:700 24px/32px Manrope;letter-spacing:-.01em;margin:0 0 14px}
.cols ul{margin:0;padding:0;list-style:none}
.cols li{padding:10px 0;border-top:1px solid #C9C5BB}
.map{display:flex;gap:16px;align-items:stretch;margin:8px 0 56px}
.map div{flex:1;background:#F6F4EF;border:1px solid #BDB9AF;border-radius:16px;padding:20px 22px}
.map div b{display:block;font:700 20px/28px Manrope}
.map div span{display:block;font:500 13px/18px "JetBrains Mono";color:#565C7C;margin:2px 0 10px}
.map div p{margin:0;font-size:15px;line-height:23px;color:#3B4270}
.q{counter-reset:q;display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:0 64px;margin:0;padding:0;list-style:none}
.brandrow{display:flex;gap:24px}
.bcard{flex:1;height:220px;border:1px solid #BDB9AF;border-radius:16px;display:flex;align-items:center;justify-content:center}
.swatches{display:flex;gap:24px;margin-top:36px}
.swatches div{width:150px}.swatches i{display:block;height:72px;border-radius:12px;margin-bottom:10px}
.swatches b{display:block;font:700 15px/20px Manrope}.swatches span{font:500 13px/18px "JetBrains Mono";color:#565C7C}
.q li{counter-increment:q;position:relative;padding:16px 0 16px 52px;border-top:1px solid #C9C5BB}
.q li::before{content:counter(q);position:absolute;left:0;top:16px;width:32px;height:32px;border-radius:50%;border:1px solid #757B9C;display:grid;place-items:center;font:700 14px/1 "JetBrains Mono"}
.q b{display:block}
`;

const page = (body) => `<!doctype html><html lang="ru"><head><meta charset="utf-8"><style>${CSS}</style></head><body>${body}</body></html>`;

function head(num, title, sub, notes) {
  return `<div class="head"><div><div class="num">${num}</div><h1>${title}</h1>${sub ? `<p class="sub">${sub}</p>` : ''}</div>
  <ul class="notes">${notes.map(n => `<li>${n}</li>`).join('')}</ul></div>`;
}

// A window onto a mock page: width w, showing [offset, offset+h) of a page whose full height is full.
function frame(src, w, full, { offset = 0, h = full, phone = false } = {}) {
  return `<div class="frame${phone ? ' frame--phone' : ''}" style="width:${w + (phone ? 12 : 2)}px;height:${h + (phone ? 12 : 2)}px">
    <iframe src="${SITE}/${src}" style="width:${w}px;height:${full}px;margin-top:-${offset}px" scrolling="no"></iframe></div>`;
}

(async () => {
  const browser = await chromium.launch();

  // Measure page heights and section tops at a given width.
  async function measure(src, w) {
    const p = await browser.newPage({ viewport: { width: w, height: 600 } });
    await p.goto(`${SITE}/${src}`);
    await p.evaluate(() => document.fonts.ready);
    await p.waitForTimeout(300);
    const m = await p.evaluate(() => ({
      h: document.documentElement.scrollHeight,
      tops: [...document.querySelectorAll('main > section, main > div, .closing')].map(e => Math.round(e.getBoundingClientRect().top + scrollY)),
    }));
    await p.close();
    return m;
  }
  // Split a tall page into n columns, breaking at section tops closest to equal parts.
  function split(m, n) {
    const cuts = [0];
    for (let i = 1; i < n; i++) {
      const target = (m.h * i) / n;
      const best = m.tops.filter(t => t > cuts[cuts.length - 1] + 200).sort((a, b) => Math.abs(a - target) - Math.abs(b - target))[0];
      cuts.push(best);
    }
    cuts.push(m.h);
    return cuts.slice(0, -1).map((c, i) => ({ offset: c, h: cuts[i + 1] - c }));
  }

  const D = 1440, M = 390;
  const home = await measure('index.html', D), homeDark = await measure('index.html?theme=dark', D);
  const dl = await measure('download.html', D), soon = await measure('soon.html', D);
  const priv = await measure('privacy.html', D), nf = await measure('404.html', D);
  const mHome = await measure('index.html', M), mDl = await measure('download.html', M);
  const mSoon = await measure('soon.html', M), mNf = await measure('404.html', M);
  const mHomeDark = await measure('index.html?theme=dark', M);

  const Z = 0.84;
  // A row of phone frames scaled down to fit the sheet; heights are the visible heights of the frames.
  const phones = (html, heights) => `<div style="height:${Math.ceil((Math.max(...heights) + 12) * Z)}px"><div class="frames" style="gap:28px;transform:scale(${Z});transform-origin:0 0;width:${Math.round(100 / Z)}%">${html}</div></div>`;

  const sheets = [];

  sheets.push(page(`<div class="dark">
    <img class="wm" src="${SITE}/assets/img/typoglot-wordmark-inverse.svg">
    <h1>Макеты сайта</h1>
    <p class="sub">typoglot.com, версия 3, цвет «синие чернила»<br>5 декабря 2026</p>
    <ol>
      <li>Как устроен сайт</li>
      <li>Главная, компьютер</li>
      <li>Скачивание, компьютер</li>
      <li>Главная, телефон</li>
      <li>Скачивание и служебные, телефон</li>
      <li>Тёмная тема</li>
      <li>Заглушка до выхода программы</li>
      <li>Privacy и страница 404</li>
      <li>Логотип и значок в новом цвете</li>
      <li>Что нужно решить</li>
    </ol></div>`));

  sheets.push(page(`<div class="sheet text">
    <div class="num">01</div><h1 style="margin-bottom:40px">Как устроен сайт</h1>
    <div class="map">
      <div><b>Главная</b><span>typoglot.com</span><p>Что это, как работает, почему можно доверять. Кнопка скачивания сверху и снизу.</p></div>
      <div><b>Скачивание</b><span>/download</span><p>Кнопка, версия, требования, три шага после установки, история версий.</p></div>
      <div><b>Privacy</b><span>/privacy</span><p>Короткий текст: что программа читает, что хранит, что отправляет (ничего).</p></div>
      <div><b>404</b><span>любой неверный адрес</span><p>«Page not found», набранное не в той раскладке и исправленное.</p></div>
      <div><b>Заглушка</b><span>до выхода программы</span><p>Первый экран главной без кнопки скачивания: «Coming soon for Windows».</p></div>
    </div>
    <div class="cols">
      <div><h2>Из бренд-бука</h2><ul>
        <li>Фон paper, блоки демонстраций ink. Ink теперь не чёрный, а «синие чернила» <code>#1C2360</code>. Signal только на главной кнопке, стрелках и зачёркивании.</li>
        <li>Manrope в заголовках, Inter в тексте, JetBrains Mono в примерах набора и кодах языков.</li>
        <li>Порядок сообщений как в разделе «Голос»: что это, как, почему можно доверять, контроль, призыв.</li>
        <li>Языки без флагов. В примерах только проверенные EN, RU, UA.</li>
        <li>Без «AI-powered», «magic», «seamless» и без восклицательных знаков.</li>
      </ul></div>
      <div><h2>Что добавлено сверх него</h2><ul>
        <li>Слоган, набранный в русской раскладке, над заголовком: <code>Ензу шт фтн дфтпгфпую</code>. Сайт начинается с той самой ошибки, которую программа исправляет.</li>
        <li>Клавиши с двумя буквами, как на настоящей клавиатуре: объясняют без слов, почему <code>ghbdtn</code> это «привет».</li>
        <li>Тёмная полоса про приватность в середине страницы и тёмный финал с крупным символом.</li>
      </ul></div>
      <div><h2>Что будет живым</h2><ul>
        <li>Один раз при загрузке: серая строка зачёркивается, заголовок появляется на её месте.</li>
        <li>Панель с клавишами проигрывает три примера по очереди: русский, английский, украинский.</li>
        <li>Вопросы раскрываются по нажатию. Больше движения нет; настройка «уменьшить движение» отключает и это.</li>
        <li>Тёмная тема включается сама по настройке системы.</li>
      </ul></div>
    </div></div>`));

  sheets.push(page(`<div class="sheet">${head('02', 'Главная, компьютер', 'Ширина окна 1440 px, страница целиком', [
    'Первый экран по бренд-буку: логотип, слоган, демонстрация «до → после», кнопка <b>Download for Windows</b>.',
    'Дальше три опоры: <b>Fix as you type</b>, <b>Match the chat</b> и <b>Private by design</b> (тёмная полоса).',
    'Затем контроль и объяснимость: отмена через Backspace и окно Why panel с причинами решений.',
    'Чат, Why panel и клавиши нарисованы, это не снимки экрана. Когда программа будет готова, чат и Why panel можно заменить настоящими снимками.',
    'Цифр (миллисекунды, проценты) нет: по бренд-буку они появляются после замеров на релизной сборке.',
  ])}<div class="frames">${frame('index.html', D, home.h)}</div></div>`));

  sheets.push(page(`<div class="sheet">${head('03', 'Скачивание, компьютер', 'Ширина окна 1440 px, страница целиком', [
    'Одна главная кнопка. Рядом имя файла и размер, ниже требования и контрольная сумма файла.',
    '<b>Версия, дата, размер и контрольная сумма здесь образцы.</b> Настоящие подставятся при выпуске.',
    'Справа три шага после скачивания: запустить, найти значок в трее, печатать.',
    'Ниже: обновления (программа не выходит в сеть, поэтому новые версии берут на этой странице), удаление, Mac и история версий.',
  ])}<div class="frames">${frame('download.html', D, dl.h)}</div></div>`));

  const hc = split(mHome, 4);
  sheets.push(page(`<div class="sheet">${head('04', 'Главная, телефон', 'Ширина экрана 390 px. Одна страница, разрезанная на четыре части сверху вниз', [
    'Те же блоки в том же порядке, в одну колонку. Меню на телефоне нет: остаются логотип и кнопка Download.',
    'Кнопка скачивания во всю ширину экрана. Программа ставится на компьютер, поэтому с телефона кнопка ведёт на страницу скачивания с требованиями.',
    'Список чатов в иллюстрации превращается в ряд вкладок.',
  ])}${phones(hc.map(c => frame('index.html', M, mHome.h, { ...c, phone: true })).join(''), hc.map(c => c.h))}</div>`));

  const dc = split(mDl, 2);
  sheets.push(page(`<div class="sheet">${head('05', 'Скачивание и служебные, телефон', 'Ширина экрана 390 px', [
    'Слева направо: страница скачивания (две части), страница 404, заглушка до выхода программы.',
    'Требования на телефоне складываются: название сверху, значение под ним.',
  ])}${phones(dc.map(c => frame('download.html', M, mDl.h, { ...c, phone: true })).join('') +
      frame('404.html', M, Math.max(mNf.h, 760), { phone: true }) + frame('soon.html', M, mSoon.h, { phone: true }),
      [...dc.map(c => c.h), Math.max(mNf.h, 760), mSoon.h])}</div>`));

  const darkCut = homeDark.tops.find(t => t > 2300) || 2700;
  sheets.push(page(`<div class="sheet">${head('06', 'Тёмная тема', 'Главная, 1440 px и 390 px, верхняя часть страницы', [
    'Включается сама, если в системе выбрана тёмная тема. Отдельного переключателя на сайте нет.',
    'Фон страницы в цвете синих чернил, текст paper, блоки демонстраций темнее фона, с тонкой рамкой.',
    'Кнопка и стрелки остаются signal, логотип берётся в светлом варианте.',
  ])}<div class="frames" style="gap:28px;flex-direction:column">${frame('index.html?theme=dark', D, homeDark.h, { h: darkCut })}
    ${phones(split(mHomeDark, 4).slice(0, 2).map(c => frame('index.html?theme=dark', M, mHomeDark.h, { ...c, phone: true })).join(''), split(mHomeDark, 4).slice(0, 2).map(c => c.h))}</div></div>`));

  sheets.push(page(`<div class="sheet">${head('07', 'Заглушка до выхода программы', 'Ширина окна 1440 px', [
    'Одна страница на время, пока программу нельзя скачать: тот же первый экран, вместо кнопки надпись <b>Coming soon for Windows</b>.',
    'Формы подписки нет: для неё нужен сбор адресов почты, а это расходится с обещанием «ничего не собираем». Если подписка нужна, добавлю отдельным блоком.',
    'В день выпуска заглушка заменяется полным сайтом одним слиянием в Git.',
  ])}<div class="frames">${frame('soon.html', D, Math.max(soon.h, 820))}</div></div>`));

  sheets.push(page(`<div class="sheet">${head('08', 'Privacy и страница 404', 'Ширина окна 1440 px', [
    'Privacy: шаблон любой текстовой страницы. Текст написан по требованиям к программе; перед запуском его стоит показать юристу.',
    '404: «Page not found», набранное в русской раскладке (<code>Зфпу тще ащгтв</code>) и исправленное. Единственная шутка на сайте.',
  ])}<div class="stack">${frame('privacy.html', D, priv.h)}${frame('404.html', D, Math.max(nf.h, 760))}</div></div>`));

  sheets.push(page(`<div class="sheet text">
    <div class="num">09</div><h1>Логотип и значок в новом цвете</h1>
    <p class="sub" style="margin-bottom:36px;max-width:860px">Чёрный <code>#16181D</code> заменён синими чернилами <code>#1C2360</code> везде: в логотипе, значке программы, плашке раскладки и картинках для ссылок. Оранжевый и бумажный фон прежние. Текст на бумаге читается с запасом (контраст 13:1), текст на оранжевой кнопке проходит норму (4,7:1).</p>
    <div class="brandrow">
      <div class="bcard" style="background:#F6F4EF"><img src="${SITE}/assets/img/typoglot-wordmark-color.svg" style="width:340px"></div>
      <div class="bcard" style="background:#1C2360;border-color:#1C2360"><img src="${SITE}/assets/img/typoglot-wordmark-inverse.svg" style="width:340px"></div>
      <div class="bcard" style="background:#F6F4EF;gap:28px"><img src="${SITE}/assets/img/typoglot-app-icon.svg" style="width:128px"><img src="${SITE}/assets/img/typoglot-app-icon.svg" style="width:64px"><img src="${SITE}/assets/img/typoglot-app-icon-small.svg" style="width:32px"><img src="${SITE}/assets/img/typoglot-app-icon-small.svg" style="width:16px"></div>
    </div>
    <p class="cap" style="margin-top:36px">Картинка, которая показывается при отправке ссылки на сайт</p>
    <img src="${SITE}/assets/img/typoglot-og-1200x630.png" style="width:760px;border-radius:16px;display:block">
    <div class="swatches">
      <div><i style="background:#1C2360"></i><b>Ink</b><span>#1C2360</span></div>
      <div><i style="background:#2C3682"></i><b>Ink raised</b><span>#2C3682</span></div>
      <div><i style="background:#4551A3"></i><b>Graphite</b><span>#4551A3</span></div>
      <div><i style="background:#B4BBE3"></i><b>Stone</b><span>#B4BBE3</span></div>
      <div><i style="background:#F6F4EF;border:1px solid #BDB9AF"></i><b>Paper</b><span>#F6F4EF</span></div>
      <div><i style="background:#FF5B2E"></i><b>Signal</b><span>#FF5B2E</span></div>
    </div></div>`));

  sheets.push(page(`<div class="sheet text">
    <div class="num">10</div><h1>Что нужно решить</h1>
    <p class="sub" style="margin-bottom:36px;max-width:820px">Макеты от этих ответов не ломаются, меняются отдельные строки. Можно ответить коротко по номерам.</p>
    <ol class="q">
      <li><b>Цена</b>На кнопке сейчас «Download for Windows» без слова free. Программа бесплатная, с пробным периодом или платная?</li>
      <li><b>Что показываем до выхода программы</b>Заглушку (лист 07) или сразу полный сайт, где вместо кнопки стоит «Coming soon»?</li>
      <li><b>Почта для связи</b>В подвале стоит hello@typoglot.com. Такого ящика пока нет: завести его на домене или указать другой адрес?</li>
      <li><b>Издатель</b>Чьё имя или название компании стоит в подвале и в Privacy? Сейчас там просто «Typoglot».</li>
      <li><b>Подпись установщика</b>Если установщик выйдет без подписи кода, Windows покажет предупреждение SmartScreen. Тогда на странице скачивания нужна подсказка, что нажимать.</li>
      <li><b>Обновления</b>По требованиям в программе нет сетевого кода, поэтому на сайте написано, что новые версии берут на странице скачивания. Оставляем так?</li>
      <li><b>Счётчик посещений</b>По умолчанию не ставлю ничего: на сайте обещано «no cookies and no trackers». Если статистика нужна, у Vercel есть счётчик без cookie.</li>
      <li><b>Тариф Vercel</b>Аккаунт на тарифе Hobby, а он разрешён только для некоммерческих сайтов. Если Typoglot будет продаваться, понадобится Pro.</li>
    </ol></div>`));

  const pg = await browser.newPage({ viewport: { width: W, height: 900 } });
  await pg.emulateMedia({ media: 'screen' });
  for (let i = 0; i < sheets.length; i++) {
    const f = path.join(outDir, `sheet-${String(i).padStart(2, '0')}.html`);
    fs.writeFileSync(f, sheets[i]);
    await pg.goto('file://' + f, { waitUntil: 'load' });
    await pg.evaluate(async () => {
      await document.fonts.ready;
      await Promise.all([...document.querySelectorAll('iframe')].map(fr => fr.contentDocument && fr.contentDocument.fonts ? fr.contentDocument.fonts.ready : null));
    });
    await pg.waitForTimeout(400);
    const h = await pg.evaluate(() => Math.ceil(document.documentElement.scrollHeight));
    await pg.pdf({ path: f.replace('.html', '.pdf'), width: W + 'px', height: (h + 1) + 'px', printBackground: true, pageRanges: '1' });
    console.log(path.basename(f), h);
  }
  await browser.close();
})();
