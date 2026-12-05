// Builds the color-variants review PDF sheets. Usage: node make_variants_pdf.js <siteDir> <outDir>
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const [siteDir, outDir] = process.argv.slice(2).map(p => path.resolve(p));
const SITE = 'file://' + siteDir;
fs.mkdirSync(outDir, { recursive: true });
const W = 1600;

const lum = h => { const c = [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255).map(v => v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; };
const cr = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return ((x + 0.05) / (y + 0.05)).toFixed(1).replace('.', ','); };
const PAPER = '#F6F4EF', SIGNAL = '#FF5B2E';

const V = [
  { id: 'base', letter: '0', name: 'Как сейчас', dark: '#16181D', sw: ['#16181D', PAPER, SIGNAL],
    line: 'Холодный почти чёрный.',
    notes: ['Точка отсчёта: то, что было в первой версии макетов.', 'Тёмные блоки нейтральные, без оттенка. На тёплой бумаге они и дают ощущение «грустно».'] },
  { id: 'coal', letter: 'А', name: 'Тёплый уголь', dark: '#24201D', sw: ['#24201D', PAPER, SIGNAL],
    line: 'Чёрный остаётся, но тёплый.',
    notes: ['Самая осторожная правка: чёрный с коричневым подтоном, в одну температуру с бумагой и оранжевым.', 'Логотип и значок почти не меняются. Разницу с текущим вариантом заметит не каждый.'] },
  { id: 'navy', letter: 'Б', name: 'Полночь', dark: '#14213D', sw: ['#14213D', PAPER, SIGNAL],
    line: 'Тёмно-синий вместо чёрного.',
    notes: ['Синий и оранжевый стоят напротив друг друга на цветовом круге, поэтому кнопка и стрелки на нём горят ярче, чем на чёрном.', 'Спокойный, «надёжный» характер: хорошо поддерживает обещание про приватность.', 'Текст на бумаге остаётся почти нейтральным, синева видна только в крупных блоках.'] },
  { id: 'indigo', letter: 'В', name: 'Синие чернила', dark: '#1C2360', sw: ['#1C2360', PAPER, SIGNAL],
    line: 'Яркий чернильный синий.',
    notes: ['Фирменный цвет называется ink, «чернила». Здесь он становится настоящими синими чернилами.', 'Самый живой из тёмных вариантов: блоки перестают быть «чёрными дырами» и сами становятся цветом бренда.', 'Весь текст на сайте тоже становится тёмно-синим. Это заметнее, чем в варианте Б.'] },
  { id: 'pine', letter: 'Г', name: 'Хвоя', dark: '#0C2F2A', sw: ['#0C2F2A', PAPER, SIGNAL],
    line: 'Глубокий зелёный.',
    notes: ['Тёплый, «домашний» характер, хорошо сидит на кремовой бумаге. Похожий ход у Wispr Flow.', 'Оранжевый на зелёном смотрится по-осеннему, чуть менее технологично.'] },
  { id: 'plum', letter: 'Д', name: 'Слива', dark: '#2A1838', sw: ['#2A1838', PAPER, SIGNAL],
    line: 'Тёмный фиолетовый.',
    notes: ['Оранжевый со сливовым дают «закатную» пару: тепло и немного празднично.', 'Самый необычный вариант, такого у программ для набора текста почти нет. Он же самый рискованный: фиолетовый нравится не всем.'] },
  { id: 'light', letter: 'Е', name: 'Без тёмного', dark: '#16181D', sw: ['#FFE6DB', PAPER, SIGNAL, '#16181D'],
    line: 'Тёмных блоков нет совсем.',
    notes: ['Демонстрации стоят на персиковой подложке (осветлённый signal), блок про приватность белый, финал оранжевый с тёмной кнопкой.', 'Логотип, значок и плашка остаются как в бренд-буке: чёрный живёт только в тексте и в знаке.', 'Самый лёгкий и весёлый вариант. Цена: оранжевого становится заметно больше, чем «10 %» из бренд-бука.'] },
];

const CSS = `
@font-face{font-family:Manrope;src:url(${SITE}/assets/fonts/Manrope-VF.ttf);font-weight:200 800}
@font-face{font-family:Inter;src:url(${SITE}/assets/fonts/Inter-VF.ttf);font-weight:100 900}
@font-face{font-family:"JetBrains Mono";src:url(${SITE}/assets/fonts/JetBrainsMono-VF.ttf);font-weight:100 800}
@page{margin:0}
*{box-sizing:border-box}
html,body{margin:0}
html{background:#E4E1DA}
body{width:${W}px;background:#E4E1DA;color:#16181D;font:400 17px/27px Inter;-webkit-font-smoothing:antialiased}
.sheet{padding:64px 80px 80px}
.head{display:grid;grid-template-columns:minmax(0,5fr) minmax(0,7fr);gap:48px;align-items:start;margin-bottom:48px}
.num{font:700 15px/20px "JetBrains Mono";color:#5B606B}
h1{font:800 44px/50px Manrope;letter-spacing:-.025em;margin:8px 0 0}
h2{font:700 24px/32px Manrope;letter-spacing:-.01em;margin:0}
.sub{color:#5B606B;margin-top:10px}
ul.notes{margin:0;padding:0;list-style:none}
ul.notes li{padding:10px 0;border-top:1px solid #C9C5BB}
ul.notes li:last-child{border-bottom:1px solid #C9C5BB}
b{font-weight:600}
code{font:500 14px/1 "JetBrains Mono"}
.frame{border:1px solid #BDB9AF;background:#fff;overflow:hidden}
.frame iframe{display:block;border:0}
.sw{display:flex;gap:6px;margin-top:14px}
.sw i{width:44px;height:44px;border-radius:10px;border:1px solid rgba(22,24,29,.18)}
.sw--sm i{width:28px;height:28px;border-radius:7px}
.meta{font:500 13px/20px "JetBrains Mono";color:#5B606B;margin-top:10px}
.dark{background:#16181D;color:#F6F4EF;height:940px;padding:96px 80px;position:relative}
.dark img.wm{width:300px;display:block}
.dark h1{font:800 88px/92px Manrope;letter-spacing:-.03em;margin-top:150px}
.dark .sub{color:#9AA0AA;font-size:20px;line-height:30px;margin-top:20px;max-width:640px}
.strip{position:absolute;right:80px;top:96px;display:grid;grid-template-columns:repeat(2,150px);gap:12px}
.strip i{height:150px;border-radius:16px;border:1px solid #3A3F4A}
.grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:40px 28px}
.cell h2{font-size:20px;line-height:26px}
.cell h2 span{font:700 13px/26px "JetBrains Mono";color:#C93A12;margin-right:8px}
.cell p{margin:2px 0 12px;font-size:14px;line-height:20px;color:#5B606B}
.refs{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:20px;margin-bottom:56px}
.ref{background:#F6F4EF;border:1px solid #BDB9AF;border-radius:16px;padding:20px}
.ref b{display:block;font:700 19px/26px Manrope}
.ref span{display:block;font-size:13px;line-height:18px;color:#5B606B;margin-top:2px}
.ref p{margin:12px 0 0;font-size:15px;line-height:22px}
.cols{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:48px}
.cols p{margin:10px 0 0}
.text{min-height:900px}
.pick{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:64px;margin-top:40px}
.pick ul{margin:14px 0 0;padding:0;list-style:none}
.pick li{padding:12px 0;border-top:1px solid #C9C5BB}
`;
const page = body => `<!doctype html><html lang="ru"><head><meta charset="utf-8"><style>${CSS}</style></head><body>${body}</body></html>`;
const sw = (list, sm) => `<div class="sw${sm ? ' sw--sm' : ''}">${list.map(c => `<i style="background:${c}"></i>`).join('')}</div>`;

(async () => {
  const browser = await chromium.launch();
  const p0 = await browser.newPage({ viewport: { width: 1440, height: 600 } });
  await p0.goto(`${SITE}/index.html?short=1`);
  await p0.evaluate(() => document.fonts.ready); await p0.waitForTimeout(300);
  const H = await p0.evaluate(() => document.documentElement.scrollHeight);
  await p0.close();
  const D = 1440;
  // Thumbnails for the overview sheet are bitmaps: scaled live frames do not paginate reliably in print.
  for (const v of V) {
    const tp = await browser.newPage({ viewport: { width: D, height: 600 }, deviceScaleFactor: 1 });
    await tp.goto(`${SITE}/index.html?short=1&v=${v.id}`);
    await tp.evaluate(() => document.fonts.ready); await tp.waitForTimeout(300);
    await tp.screenshot({ path: path.join(outDir, `thumb-${v.id}.png`), fullPage: true });
    await tp.close();
  }
  const src = v => `${SITE}/index.html?short=1&v=${v.id}`;
  const sheets = [];

  sheets.push(page(`<div class="dark">
    <img class="wm" src="${SITE}/assets/img/typoglot-wordmark-inverse.svg">
    <h1>Варианты цвета</h1>
    <p class="sub">Макеты сайта typoglot.com, версия 2. Чем заменить «грустный» чёрный: шесть вариантов на одной и той же главной странице.<br>5 декабря 2026</p>
    <div class="strip">${V.slice(1).map(v => `<i style="background:${v.sw[0]}"></i>`).join('')}</div></div>`));

  sheets.push(page(`<div class="sheet text">
    <div class="num">01</div><h1 style="margin-bottom:12px">Что делают другие</h1>
    <p class="sub" style="margin-bottom:36px;max-width:900px">Пять сайтов программ из соседних категорий: запуск команд, диктовка, проверка текста, автозамена и прямой конкурент. Цвета сняты с живых страниц 5 декабря.</p>
    <div class="refs">
      <div class="ref"><b>Raycast</b><span>запуск команд, для разработчиков</span>${sw(['#07080A', '#434345', '#E6E6E6'])}<p>Весь сайт чёрный. Так делают инструменты для программистов.</p></div>
      <div class="ref"><b>Wispr Flow</b><span>диктовка голосом</span>${sw(['#FFFFEB', '#034F46', '#F0D7FF', '#FF6C4C'])}<p>Кремовый фон, а тёмный цвет зелёный, не чёрный. Плюс сиреневый и оранжевый.</p></div>
      <div class="ref"><b>LanguageTool</b><span>проверка грамматики</span>${sw(['#FFFFFF', '#F1F3F9', '#041A37', '#239AFF'])}<p>Белый фон, тёмные блоки тёмно-синие, кнопка голубая.</p></div>
      <div class="ref"><b>TextExpander</b><span>автозамена текста</span>${sw(['#FFFFFF', '#273244', '#F79927', '#E2F5F5'])}<p>Белый фон, сине-серый вместо чёрного, оранжевая кнопка.</p></div>
      <div class="ref"><b>Caramba Switcher</b><span>переключатель раскладки, прямой конкурент</span>${sw(['#FFFFFF', '#FDF8F0', '#171717', '#FFAC50'])}<p>Белый, чёрный и оранжевый. Почти наша текущая гамма.</p></div>
    </div>
    <div class="cols">
      <div><h2>Чёрный берут «для своих»</h2><p>Чисто чёрный сайт у программы для разработчиков. Программы для письма и языка, рассчитанные на обычных людей, берут цветной тёмный или обходятся без него.</p></div>
      <div><h2>Чёрный с оранжевым занят</h2><p>У прямого конкурента именно эта пара. Цветной тёмный сразу отделяет Typoglot от него, даже если оранжевый остаётся.</p></div>
      <div><h2>Тёплая бумага уже есть</h2><p>Кремовый фон у нас из бренд-бука, и он работает. Менять нужно только то, что на него кладётся: тёмные блоки.</p></div>
    </div></div>`));

  const Z = 0.2375;
  sheets.push(page(`<div class="sheet">
    <div class="num">02</div><h1 style="margin-bottom:12px">Все варианты рядом</h1>
    <p class="sub" style="margin-bottom:40px;max-width:900px">Одна и та же главная (первый экран, Fix as you type, блок про приватность, финал). Меняется только тёмный цвет. Крупно каждый вариант на следующих листах.</p>
    <div class="grid">${V.map(v => `<div class="cell"><h2><span>${v.letter}</span>${v.name}</h2><p>${v.line}</p>
      <img src="thumb-${v.id}.png" style="display:block;width:100%;border:1px solid #BDB9AF">
      ${sw(v.sw, true)}</div>`).join('')}</div></div>`));

  V.forEach((v, i) => {
    const isLight = v.id === 'light';
    const meta = isLight ? 'персик #FFE6DB, оранжевый #FF5B2E, чёрный только в тексте и логотипе'
      : `${v.dark} · на бумаге ${cr(v.dark, PAPER)} : 1 · текст кнопки на оранжевом ${cr(v.dark, SIGNAL)} : 1`;
    sheets.push(page(`<div class="sheet"><div class="head"><div><div class="num">${String(i + 3).padStart(2, '0')}</div>
      <h1>${v.letter === '0' ? '' : v.letter + '. '}${v.name}</h1><p class="sub">${v.line}</p>${sw(v.sw)}<div class="meta">${meta}</div></div>
      <ul class="notes">${v.notes.map(n => `<li>${n}</li>`).join('')}</ul></div>
      <div class="frame" style="width:${D + 2}px;height:${H + 2}px"><iframe src="${src(v)}" style="width:${D}px;height:${H}px" scrolling="no"></iframe></div></div>`));
  });

  sheets.push(page(`<div class="sheet text">
    <div class="num">${String(V.length + 3).padStart(2, '0')}</div><h1>Что я советую и что это меняет</h1>
    <div class="pick">
      <div><h2>Совет: В, «Синие чернила»</h2><ul>
        <li>Снимает «грустно» сильнее остальных тёмных вариантов: блоки становятся цветом, а не отсутствием цвета.</li>
        <li>Оставляет характер бренда: одна тёмная краска, бумага и оранжевый акцент. Название ink получает буквальный смысл.</li>
        <li>Оранжевая кнопка на синем заметнее, чем на чёрном, а сайт перестаёт быть похожим на Caramba.</li>
        <li>Если хочется спокойнее, то же самое даёт Б, «Полночь». Если хочется совсем без тёмного, то Е.</li>
        <li>Варианты можно смешивать: например, тёмный из В и оранжевый финал из Е.</li>
      </ul></div>
      <div><h2>Что меняется вместе с выбором</h2><ul>
        <li><b>А–Д</b> меняют фирменный тёмный цвет целиком: правая половинка «o» в логотипе, фон значка программы, плашка раскладки, окна настроек. Всё это пересобирается скриптами из одного значения в <code>tokens.json</code>.</li>
        <li><b>Е</b> бренд-бук почти не трогает: добавляется один новый цвет (персиковая подложка) и правило про оранжевый финал.</li>
        <li>После выбора обновлю бренд-бук, файлы логотипа и значка, и все страницы сайта, включая тёмную тему и телефон.</li>
        <li>Контраст текста во всех вариантах проверен: не ниже 4,5 : 1.</li>
      </ul></div>
    </div></div>`));

  const pg = await browser.newPage({ viewport: { width: W, height: 900 } });
  await pg.emulateMedia({ media: 'screen' });
  for (let i = 0; i < sheets.length; i++) {
    const f = path.join(outDir, `v-${String(i).padStart(2, '0')}.html`);
    fs.writeFileSync(f, sheets[i]);
    await pg.goto('file://' + f, { waitUntil: 'load' });
    await pg.evaluate(async () => { await document.fonts.ready; await Promise.all([...document.querySelectorAll('iframe')].map(fr => fr.contentDocument && fr.contentDocument.fonts ? fr.contentDocument.fonts.ready : null)); });
    await pg.waitForTimeout(500);
    const h = await pg.evaluate(() => Math.ceil(document.documentElement.scrollHeight));
    await pg.pdf({ path: f.replace('.html', '.pdf'), width: W + 'px', height: (h + 40) + 'px', printBackground: true, pageRanges: '1' });
    console.log(path.basename(f), h);
  }
  console.log(V.filter(v => v.id !== 'light').map(v => `${v.id} paper ${cr(v.dark, PAPER)} signal ${cr(v.dark, SIGNAL)}`).join(' | '));
  await browser.close();
})();
