# Сайт typoglot.com: сборка страниц и листов с макетами

Статус: макеты, версия 3 (5 декабря 2026), цвет «синие чернила» по ADR-030. До согласования владельцем папка `site/` никуда не выкладывается (ADR-031).

- `site/` — готовые статические страницы (HTML, CSS, шрифты, логотипы). Только эта папка пойдёт на Vercel.
- `tools/site/build_site.py` — собирает страницы в `site/`. Значки берутся из набора Lucide (лицензия ISC).
- `tools/site/make_pdf.js` — собирает листы с пояснениями и печатает их в PDF (нужен Playwright для Node).

```
npm i lucide-static@0.460.0
python3 tools/site/build_site.py site node_modules/lucide-static/icons
node tools/site/make_pdf.js site out/sheets     # по одному PDF на лист, склеить pypdf
```

Цвета, шрифты и тексты — по бренд-буку (`brand/tokens.json`, артефакт «Typoglot — бренд-бук»). Значения цветов в `site/assets/site.css` руками не менять.
