# Бренд Typoglot

Файлы бренда программы. Правила их применения — в бренд-буке (артефакт «Typoglot — бренд-бук») и кратко на странице портала `portal/brand.html`. Имя Typoglot принято владельцем 5 декабря (ADR-029). Тёмный цвет ink — «синие чернила» `#1C2360` (ADR-030); значения цветов меняются только в `tokens.json` и константах скриптов `tools/`, после чего всё пересобирается.

| Папка | Что внутри |
|---|---|
| `logo/` | Wordmark и символ: `color`, `inverse`, `mono-ink`, `mono-white`, SVG и PNG |
| `icon/` | Значок приложения: SVG (обычный и для 16–32 px), PNG 16–1024, `typoglot.ico` для Windows |
| `social/` | Картинка ссылки 1200×630, обложка GitHub 1280×640, аватар 400×400 |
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

После пересборки значок программы копируется в `app/icons/icon.ico` и `icon.png`, а логотипы и значок сайта — в `site/assets/img/`.

Параметры (сдвиг половинок «o», зазор, трекинг) — в `tools/build.py`, функции `wordmark` и `symbol`.
