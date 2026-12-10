"""PDF бренд-бука и медиакита для папки продвижения.

    python3 brand/tools/render_docs.py BOOK_DIR OUT_DIR [SITE_SCREENSHOT.png]

BOOK_DIR — папка project/ артефакта «Typoglot — бренд-бук» (README.md и book/*.md, скачать через read_file).
Медиакит собирается из brand/kit (fact sheet, тексты) и картинок brand/. Нужны markdown (pip) и Playwright (node).
"""
import base64, glob, json, os, re, subprocess, sys
import markdown

T = os.path.dirname(os.path.abspath(__file__)); B = os.path.dirname(T); R = os.path.dirname(B)
BOOK, OUT = sys.argv[1], sys.argv[2]
SHOT = sys.argv[3] if len(sys.argv) > 3 else None  # снимок сайта 1440x900 для медиакита
os.makedirs(OUT, exist_ok=True)
F = json.load(open(f'{B}/kit/brand-facts.json'))


def font_face():
    return ''.join(f"@font-face{{font-family:'{n}';src:url('file://{B}/fonts/{f}');font-weight:100 900}}"
                   for n, f in [('Manrope', 'Manrope-VF.ttf'), ('Inter', 'Inter-VF.ttf'), ('JetBrains Mono', 'JetBrainsMono-VF.ttf')])


def b64(path):
    ext = path.rsplit('.', 1)[1]
    mime = 'image/svg+xml' if ext == 'svg' else 'image/png'
    return f'data:{mime};base64,' + base64.b64encode(open(path, 'rb').read()).decode()


CSS = font_face() + """
@page{size:A4;margin:18mm 16mm}
:root{--ink:#1C2360;--paper:#F6F4EF;--signal:#FF5B2E;--deep:#C93A12;--muted:#565C7C;--line:#DDD9D0;--sunk:#ECE9E2}
body{font:400 10.5pt/1.55 Inter;color:var(--ink);margin:0}
h1,h2,h3{font-family:Manrope;letter-spacing:-.02em;line-height:1.15}
h1{font-size:26pt;font-weight:800;margin:0 0 10pt;page-break-before:always}
h2{font-size:15pt;font-weight:700;margin:18pt 0 6pt}
h3{font-size:12pt;font-weight:700}
table{border-collapse:collapse;width:100%;margin:8pt 0;font-size:9pt;page-break-inside:auto}
tr{page-break-inside:avoid}
th,td{border-bottom:1px solid var(--line);padding:4pt 6pt;text-align:left;vertical-align:top}
th{font-weight:600;background:var(--sunk)}
code{font:500 9pt 'JetBrains Mono';background:var(--sunk);padding:0 3pt;border-radius:3pt}
pre{background:var(--ink);color:var(--paper);padding:10pt 12pt;border-radius:8pt;font:500 9.5pt/1.5 'JetBrains Mono'}
pre code{background:none;color:inherit}
blockquote{border-left:3px solid var(--signal);margin:8pt 0;padding:2pt 12pt;color:var(--muted)}
img{max-width:100%;display:block;margin:8pt 0;page-break-inside:avoid}
a{color:var(--deep)}
.cover{height:257mm;background:var(--ink);color:var(--paper);margin:-18mm -16mm 0;padding:40mm 22mm;box-sizing:border-box;position:relative}
.cover .wm{width:95mm}
.cover .t{font:800 30pt/1.1 Manrope;letter-spacing:-.025em;margin-top:30mm}
.cover .s{font:500 12pt/1.5 Inter;color:#B4BBE3;position:absolute;left:22mm;bottom:28mm}
"""


def pdf(html_path, out):
    js = ("const {chromium}=require('playwright');(async()=>{const b=await chromium.launch();const p=await b.newPage();"
          f"await p.goto('file://{html_path}');await p.waitForTimeout(600);"
          f"await p.pdf({{path:'{out}',format:'A4',printBackground:true,preferCSSPageSize:true}});await b.close();}})();")
    subprocess.run(['node', '-e', js], check=True)


def brand_book():
    parts = [open(f'{BOOK}/README.md').read()] + [open(f) for f in sorted(glob.glob(f'{BOOK}/book/*.md'))]
    parts = [p if isinstance(p, str) else p.read() for p in parts]
    body = ''.join(markdown.markdown(p, extensions=['tables', 'fenced_code']) for p in parts)
    wm = b64(f'{B}/logo/typoglot-wordmark-inverse.svg')
    cover = (f'<div class="cover"><img class="wm" src="{wm}"><div class="t">Brand book</div>'
             f'<div class="s">Typoglot · typoglot.com<br>Версия от 10 декабря 2026. Ink «синие чернила» #1C2360</div></div>')
    html = f'<html><head><meta charset="utf-8"><style>{CSS}</style></head><body>{cover}{body}</body></html>'
    p = f'{OUT}/_book.html'; open(p, 'w').write(html)
    pdf(p, f'{OUT}/Typoglot-brand-book.pdf'); os.remove(p)


def media_kit():
    k = f'{B}/kit'
    desc = open(f'{k}/copy/descriptions.md').read()
    b100 = re.search(r'\*\*100 words\.\*\* (.+)', desc).group(1)
    b50 = re.search(r'\*\*50 words\.\*\* (.+)', desc).group(1)
    fact = markdown.markdown(open(f'{k}/press/fact-sheet.md').read().split('## Assets')[0].replace('# Typoglot fact sheet', ''),
                             extensions=['tables'])
    img = lambda p: b64(f'{B}/{p}')
    shot = f'<img src="{b64(SHOT)}" style="border-radius:8pt;border:1px solid #DDD9D0">' if SHOT else ''
    colors = ''.join(f'<div style="flex:1;background:{c};color:{t};padding:14pt 10pt;border-radius:8pt;font:600 9pt Inter">{n}<br>'
                     f'<span style="font:500 9pt \'JetBrains Mono\'">{c}</span></div>'
                     for n, c, t in [('Ink', '#1C2360', '#F6F4EF'), ('Paper', '#F6F4EF', '#1C2360'), ('Signal', '#FF5B2E', '#1C2360'),
                                     ('Graphite', '#4551A3', '#F6F4EF'), ('Stone', '#B4BBE3', '#1C2360')])
    html = f"""<html><head><meta charset="utf-8"><style>{CSS}
.pg{{page-break-before:always}} .row{{display:flex;gap:10pt;align-items:center}} .lead{{font-size:12pt;color:#565C7C}}
.box{{background:#F6F4EF;border-radius:10pt;padding:14pt}}</style></head><body>
<div class="cover"><img class="wm" src="{img('logo/typoglot-wordmark-inverse.svg')}">
<div class="t">Type in any language.<br>Never the wrong one.</div>
<div class="s">Media kit · December 2026<br>typoglot.com · hello@typoglot.com</div></div>
<h1>About Typoglot</h1><p class="lead">{b50}</p><p>{b100}</p>
<h2>Fact sheet</h2>{fact}
<div class="pg"></div><h2 style="margin-top:0">Logo</h2>
<div class="row"><div class="box" style="flex:1"><img src="{img('logo/typoglot-wordmark-color.svg')}" style="width:60mm"></div>
<div class="box" style="flex:1;background:#1C2360"><img src="{img('logo/typoglot-wordmark-inverse.svg')}" style="width:60mm"></div></div>
<div class="row"><img src="{img('icon/typoglot-app-icon-256.png')}" style="width:26mm"><img src="{img('logo/typoglot-symbol-color.svg')}" style="height:22mm;margin-left:10mm">
<p style="margin-left:10mm;font-size:9pt;color:#565C7C">The split “o” looks the same in Latin, Cyrillic and Greek. Left half always orange, halves always offset. Use the files, never retype or recolour the logo. Name in text: Typoglot.</p></div>
<h2>Colours and type</h2><div class="row">{colors}</div>
<p style="font-size:9pt">Headlines Manrope ExtraBold · Text Inter · Typing demos JetBrains Mono <code>ghbdtn → привет</code></p>
<h2>The website</h2>{shot}
<div class="pg"></div><h2 style="margin-top:0">Social images</h2>
<div class="row"><img src="{img('social/posts/typoglot-post-fix-1080x1080.png')}" style="width:56mm"><img src="{img('social/posts/typoglot-post-match-1080x1080.png')}" style="width:56mm"><img src="{img('social/posts/typoglot-post-private-1080x1080.png')}" style="width:56mm"></div>
<img src="{img('social/typoglot-og-1200x630.png')}" style="width:120mm">
<h2>Downloads</h2><p>Logos (SVG, PNG), app icon, social images and screenshots: shared Google Drive folder “Typoglot”. Product screenshots will be added before release.</p>
<h2>Contact</h2><p><b>Andrii Borysov</b>, maker of Typoglot<br>hello@typoglot.com · https://typoglot.com</p>
</body></html>"""
    p = f'{OUT}/_kit.html'; open(p, 'w').write(html)
    pdf(p, f'{OUT}/Typoglot-media-kit.pdf'); os.remove(p)


brand_book(); media_kit(); print('ok')
