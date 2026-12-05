# Сайт typoglot.com: сборка страниц и листов с макетами

Статус: макеты, версия 2 (5 декабря 2026). Владелец выбирает цвет вместо чёрного; до согласования папка `site/` никуда не выкладывается.

- `site/` — готовые статические страницы (HTML, CSS, шрифты, логотипы). Только эта папка пойдёт на Vercel.
- `tools/site/build_site.py` — собирает страницы в `site/`. Значки берутся из набора Lucide (лицензия ISC).
- `tools/site/make_pdf.js` — собирает листы с пояснениями и печатает их в PDF (нужен Playwright для Node).
- `tools/site/make_variants_pdf.js` — листы сравнения цветовых вариантов. Варианты включаются параметром адреса `?v=coal|navy|indigo|pine|plum|light` и описаны в конце `site/assets/site.css`; после выбора останется один, остальные удаляются.

```
npm i lucide-static@0.460.0
python3 tools/site/build_site.py site node_modules/lucide-static/icons
node tools/site/make_pdf.js site out/sheets     # по одному PDF на лист, склеить pypdf
```

Цвета, шрифты и тексты — по бренд-буку (`brand/tokens.json`, артефакт «Typoglot — бренд-бук»). Значения цветов в `site/assets/site.css` руками не менять.
