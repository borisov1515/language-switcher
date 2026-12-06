# Бренд Typoglot

Файлы бренда программы. Правила их применения — в бренд-буке (артефакт «Typoglot — бренд-бук») и кратко на странице портала `portal/brand.html`. Имя Typoglot принято владельцем 5 декабря (ADR-029). Тёмный цвет ink — «синие чернила» `#1C2360` (ADR-030); значения цветов меняются только в `tokens.json` и константах скриптов `tools/`, после чего всё пересобирается.

| Папка | Что внутри |
|---|---|
| `logo/` | Wordmark и символ: `color`, `inverse`, `mono-ink`, `mono-white`, SVG и PNG |
| `icon/` | Значок приложения: SVG (обычный и для 16–32 px), PNG 16–1024, `typoglot.ico` для Windows |
| `social/` | Картинка ссылки 1200×630, обложка GitHub 1280×640, аватар 400×400; `avatars/`, `covers/` (обложки площадок), `posts/` (посты и сторис), `product-hunt/` (галерея) |
| `icon/store/` | Плитки Microsoft Store (MSIX) |
| `kit/` | Материалы продвижения для папки Google Drive «Typoglot»: `AI_BRIEF.md` (правила для ботов), `brand-facts.json` (факты), тексты `copy/`, пресс-материалы `press/`, README пустых папок `folders/` |
| `fonts/` | Manrope, Inter, JetBrains Mono (переменные TTF) и их лицензии OFL 1.1 |
| `tokens.json` | Цвета, шрифты, отступы, скругления — источник для окон программы и сайта |
| `tools/` | Скрипты, которые строят всё это из шрифта |

## Как пересобрать

Логотип — кривые из шрифта Manrope ExtraBold; руками SVG не правим.

```
pip install fonttools skia-pathops pillow
python3 brand/tools/build.py typoglot       # SVG логотипа и значка
python3 brand/tools/render_png.py typoglot  # PNG, ICO, соцкартинки (нужен Playwright для Node)
```

```
python3 brand/tools/render_kit.py [--released]   # аватары, обложки, посты, сторис, галерея PH, плитки магазина
python3 brand/tools/render_docs.py BOOK_DIR OUT_DIR [SITE_SHOT.png]   # PDF бренд-бука и медиакита
```

`--released` меняет нижнюю строку картинок с «Coming soon for Windows» на «Download for Windows» — запускать в день выхода. Размеры площадок сверены с Sprout Social (3 декабря 2026) и Buffer (май 2026).

## Папка продвижения в Google Drive

Копия всего для продвижения лежит у владельца в Google Drive, папка «Typoglot» (01_Brand-book … 12_Campaigns, `_Inbox`, `_Archive`). Боту начинать с `AI_BRIEF.md` в корне папки, файлы искать по `INDEX.md` / `index.json`. Источник правды — этот репозиторий и бренд-бук; в Drive кладём пересобранные копии.

После пересборки значок программы копируется в `app/icons/icon.ico` и `icon.png`, а логотипы и значок сайта — в `site/assets/img/`.

Параметры (сдвиг половинок «o», зазор, трекинг) — в `tools/build.py`, функции `wordmark` и `symbol`.
