"""Набор для соцсетей и магазинов: аватары, обложки, шаблоны постов, галерея Product Hunt, плитки MSIX.

    python3 brand/tools/render_kit.py [--released] [--only часть-имени]

Берёт логотипы и значок из brand/logo и brand/icon (сначала build.py и render_png.py),
пишет PNG в brand/social/{avatars,covers,posts,product-hunt} и brand/icon/store.
--released меняет подпись «Coming soon for Windows» на «Download for Windows».
Размеры площадок сверены по Sprout Social (3 декабря 2026) и Buffer (май 2026).
"""
import json, os, re, subprocess, sys

T = os.path.dirname(os.path.abspath(__file__)); B = os.path.dirname(T); N = 'typoglot'
CTA = 'Download for Windows' if '--released' in sys.argv else 'Coming soon for Windows'
FOOT = f'{CTA} · typoglot.com'


def svg(path, w='100%', h=None):
    s = open(path).read()
    size = f'width="{w}"' + (f' height="{h}"' if h else '')
    return re.sub(r'width="[\d.]+" height="[\d.]+"', size, s, count=1)


WM_INV = svg(f'{B}/logo/{N}-wordmark-inverse.svg')
WM_COL = svg(f'{B}/logo/{N}-wordmark-color.svg')
SYM_INV = svg(f'{B}/logo/{N}-symbol-inverse.svg', '100%', '100%')
SYM_COL = svg(f'{B}/logo/{N}-symbol-color.svg', '100%', '100%')
ICON = svg(f'{B}/icon/{N}-app-icon.svg', '100%', '100%')

CSS = """
:root{--text-wrong:#666C8E;--mist:#E4E1DA}
body{position:relative;overflow:hidden}
.ink{background:var(--ink);color:var(--paper)}
.paper{background:var(--paper);color:var(--ink)}
.box{position:absolute;display:flex}
.col{display:flex;flex-direction:column}
.wm svg,.sym svg{display:block}
.h{font-family:Manrope;font-weight:800;letter-spacing:-.025em;line-height:1.08}
.t{font-family:Inter;font-weight:500;line-height:1.4}
.ov{font-family:Inter;font-weight:600;letter-spacing:.08em;text-transform:uppercase;color:var(--signal)}
.paper .ov{color:#C93A12}
.muted{color:var(--stone)} .paper .muted{color:#565C7C}
.d{background:var(--ink-2);display:inline-grid;grid-template-columns:auto auto auto;align-items:center;font-family:'JetBrains Mono';font-weight:600}
.paper .d{background:var(--ink)}
.chips{display:flex}
.chip{font-family:'JetBrains Mono';font-weight:700;letter-spacing:.04em;background:var(--ink);color:var(--paper);border:1px solid var(--graphite)}
.chip.off{color:var(--stone)}
.ink .chip{background:var(--ink-2)}
"""

EX = [('ghbdtn', 'привет'), ('руддщ', 'hello'), ('lzre.', 'дякую')]


def demo(u, lines=EX, k=1.0):
    fs = u * 3.0 * k
    cells = ''.join(f'<span class="wrong">{a}</span><span class="arrow">→</span><span class="right">{b}</span>' for a, b in lines)
    return (f'<div class="d" style="font-size:{fs:.1f}px;gap:{fs*.45:.1f}px {fs*.6:.1f}px;'
            f'padding:{fs*1.15:.1f}px {fs*1.4:.1f}px;border-radius:{fs*.72:.1f}px">{cells}</div>')


def chips(u, codes, k=1.0):
    fs = u * 2.2 * k
    c = ''.join(f'<span class="chip{" off" if off else ""}" style="font-size:{fs:.1f}px;padding:{fs*.3:.1f}px {fs*.5:.1f}px;'
                f'border-radius:{fs*.45:.1f}px;margin-right:{fs*.5:.1f}px">{code}</span>' for code, off in codes)
    return f'<div class="chips">{c}</div>'


def page(w, h, bg, body):
    return (f'<html><head><meta charset="utf-8"><link rel="stylesheet" href="base.css"><style>{CSS}'
            f'body{{width:{w}px;height:{h}px}}</style></head><body class="{bg}">{body}</body></html>')


# ---------- аватары ----------
def avatar(w, bg):
    if bg == 'ink':  # тот же рисунок, что typoglot-avatar-400: значок на ink, круг вписывается
        return page(w, w, 'ink', f'<div style="width:{w}px;height:{w}px">{ICON}</div>')
    s = w * 0.56  # высота символа ~ как в значке
    return page(w, w, 'paper', f'<div class="box sym" style="left:{(w-s*54.7/74.9)/2:.1f}px;top:{(w-s)/2:.1f}px;'
                               f'width:{s*54.7/74.9:.1f}px;height:{s:.1f}px">{SYM_COL}</div>')


# ---------- обложки: всё важное внутри безопасной зоны sx,sy,sw,sh ----------
def cover(w, h, safe, bg='ink', lines=EX, foot=True):
    """Эталон: безопасная зона 1120x330 (шапка X); остальное масштабируется через zoom."""
    sx, sy, sw, sh = safe
    k = min(sh / 330, sw / 1120)
    rw, rh = sw / k, sh / k
    wm = WM_INV if bg == 'ink' else WM_COL
    left = (f'<div class="wm" style="width:300px">{wm}</div>'
            f'<div class="h" style="font-size:36px;margin-top:22px">Type in any language.<br>Never the wrong one.</div>')
    if foot:
        left += f'<div class="t muted" style="font-size:18px;margin-top:18px">{FOOT}</div>'
    body = (f'<div class="box" style="zoom:{k:.4f};left:{sx/k:.1f}px;top:{sy/k:.1f}px;width:{rw:.1f}px;height:{rh:.1f}px;'
            f'align-items:center;justify-content:space-between">'
            f'<div class="col">{left}</div>{demo(11.5, lines)}</div>')
    return page(w, h, bg, body)


def strip(w, h, safe, bg='ink'):
    """Узкие обложки (LinkedIn, Reddit), эталонная высота зоны 130 px: в одну строку."""
    sx, sy, sw, sh = safe
    k = sh / 130
    wm = WM_INV if bg == 'ink' else WM_COL
    body = (f'<div class="box" style="zoom:{k:.4f};left:{sx/k:.1f}px;top:{sy/k:.1f}px;width:{sw/k:.1f}px;height:130px;align-items:center">'
            f'<div class="wm" style="width:170px;flex:none">{wm}</div>'
            f'<div class="h" style="font-size:24px;margin-left:44px;line-height:1.15">Type in any language.<br>Never the wrong one.</div>'
            f'<div style="margin-left:auto">{demo(6.5, [EX[0]])}</div></div>')
    return page(w, h, bg, body)


# ---------- посты ----------
POSTS = {
    'intro': dict(bg='ink', ov='Meet Typoglot', h='Type in any language.<br>Never the wrong one.',
                  t='Fixes words typed in the wrong layout and switches to the right language before you start.', demo=EX),
    'fix': dict(bg='paper', ov='Fix as you type', h='Wrong layout?<br>Just press space.',
                t='Typoglot retypes the word in the right layout and switches it, so the next word comes out right too.', demo=[EX[0]]),
    'match': dict(bg='ink', ov='Match the chat', h='Your family chat, your work chat. Typoglot knows which is which.',
                  t='Open a chat in Ukrainian and your keyboard is already in Ukrainian, before the first letter.',
                  chips=[('UA', 0), ('EN', 1), ('RU', 1)]),
    'private': dict(bg='paper', ov='Private by design', h='Nothing you type leaves your computer. Not even to us.',
                    t='Words are checked on your PC. What you type is never saved, logged or sent.'),
    'undo': dict(bg='ink', ov="You're in charge", h='One key undoes it.<br>Your choice always wins.',
                 t='Press the Pause key right after a fix to get your word back exactly as you typed it.', demo=[('привет', 'ghbdtn')]),
}


def _art(p, big):
    if p.get('demo') and big is None:  # горизонтальный формат: правая колонка уже
        return demo(13 if len(p['demo']) > 1 else 15, p['demo'])
    if p.get('demo'):
        return demo(16 if len(p['demo']) > 1 else 20, p['demo']) if big else demo(14 if len(p['demo']) > 1 else 18, p['demo'])
    if p.get('chips'):
        return chips(10, p['chips'], 2.8 if big else 2.5)
    return ''


def post(w, h, key, safe_top=0, safe_bottom=0):
    """Эталоны: вертикальный 1080 по ширине, горизонтальный 900 по высоте; масштаб через zoom."""
    p = POSTS[key]; bg = p['bg']
    wm = WM_INV if bg == 'ink' else WM_COL
    long = len(p['h']) > 50
    if w > h:  # горизонтальный: текст слева, картинка справа
        k = h / 900; rw = w / k
        txt = (f'<div class="ov" style="font-size:24px;margin-bottom:24px">{p["ov"]}</div>'
               f'<div class="h" style="font-size:{58 if long else 64}px">{p["h"]}</div>'
               f'<div class="t muted" style="font-size:28px;margin-top:30px">{p["t"]}</div>')
        body = (f'<div style="zoom:{k:.4f};position:absolute;left:0;top:0;width:{rw:.1f}px;height:900px">'
                f'<div class="box col" style="left:96px;top:96px;bottom:96px;width:{rw*.55-96:.1f}px;justify-content:space-between">'
                f'<div class="wm" style="width:220px">{wm}</div><div>{txt}</div>'
                f'<div class="t muted" style="font-size:22px">{FOOT}</div></div>'
                f'<div class="box" style="left:{rw*.55+40:.1f}px;right:96px;top:0;bottom:0;align-items:center;justify-content:center">{_art(p, None)}</div></div>')
        return page(w, h, bg, body)
    k = w / 1080; rh = h / k
    tall = rh >= 1300
    txt = (f'<div class="ov" style="font-size:28px;margin-bottom:26px">{p["ov"]}</div>'
           f'<div class="h" style="font-size:{(72 if long else 86) + (6 if tall else 0)}px">{p["h"]}</div>'
           f'<div class="t muted" style="font-size:{36 if tall else 33}px;margin-top:30px;max-width:880px">{p["t"]}</div>')
    body = (f'<div style="zoom:{k:.4f};position:absolute;left:0;top:0;width:1080px;height:{rh:.1f}px">'
            f'<div class="box col" style="left:88px;right:88px;top:{88+safe_top/k:.1f}px;bottom:{88+safe_bottom/k:.1f}px;justify-content:space-between">'
            f'<div class="wm" style="width:{240 if tall else 220}px">{wm}</div><div>{txt}</div><div>{_art(p, tall)}</div>'
            f'<div class="t muted" style="font-size:28px">{FOOT}</div></div></div>')
    return page(w, h, bg, body)


def tile(w, h):
    """Плитки MSIX: символ на ink."""
    s = min(w, h) * .56
    sw = s * 54.7 / 74.9
    return page(w, h, 'ink', f'<div class="box sym" style="left:{(w-sw)/2:.1f}px;top:{(h-s)/2:.1f}px;width:{sw:.1f}px;height:{s:.1f}px">{SYM_INV}</div>')


S = f'{B}/social'
JOBS = []


def add(out, w, h, html):
    JOBS.append((out, w, h, html))


for z in [1080, 800, 512, 400, 320, 256, 240]:
    add(f'{S}/avatars/{N}-avatar-ink-{z}.png', z, z, avatar(z, 'ink'))
for z in [1080, 400]:
    add(f'{S}/avatars/{N}-avatar-paper-{z}.png', z, z, avatar(z, 'paper'))

add(f'{S}/covers/{N}-x-header-1500x500.png', 1500, 500, cover(1500, 500, (300, 70, 1120, 330)))
add(f'{S}/covers/{N}-bluesky-banner-3000x1000.png', 3000, 1000, cover(3000, 1000, (600, 140, 2240, 660)))
add(f'{S}/covers/{N}-facebook-cover-1702x630.png', 1702, 630, cover(1702, 630, (290, 90, 1122, 450)))
add(f'{S}/covers/{N}-youtube-banner-2560x1440.png', 2560, 1440, cover(2560, 1440, (507, 509, 1546, 423)))
add(f'{S}/covers/{N}-linkedin-company-1128x191.png', 1128, 191, strip(1128, 191, (60, 30, 1008, 131)))
add(f'{S}/covers/{N}-linkedin-company-1512x256.png', 1512, 256, strip(1512, 256, (80, 40, 1352, 176)))
add(f'{S}/covers/{N}-linkedin-personal-1584x396.png', 1584, 396, cover(1584, 396, (480, 50, 1044, 296), foot=False))
add(f'{S}/covers/{N}-reddit-banner-1920x384.png', 1920, 384, strip(1920, 384, (160, 92, 1600, 200)))
add(f'{S}/covers/{N}-pinterest-cover-800x450.png', 800, 450, cover(800, 450, (50, 60, 700, 330)))

for key in POSTS:
    add(f'{S}/posts/{N}-post-{key}-1080x1080.png', 1080, 1080, post(1080, 1080, key))
    add(f'{S}/posts/{N}-post-{key}-1080x1350.png', 1080, 1350, post(1080, 1350, key))
    add(f'{S}/posts/{N}-post-{key}-1600x900.png', 1600, 900, post(1600, 900, key))
for key in ['intro', 'match', 'private']:
    add(f'{S}/posts/{N}-story-{key}-1080x1920.png', 1080, 1920, post(1080, 1920, key, 250, 340))
for i, key in enumerate(['intro', 'fix', 'match', 'private', 'undo'], 1):
    add(f'{S}/product-hunt/{N}-ph-gallery-{i}-{key}-1270x760.png', 1270, 760, post(1270, 760, key))

for name, w, h in [('Square44x44Logo', 44, 44), ('StoreLogo', 50, 50), ('Square150x150Logo', 150, 150),
                   ('Square310x310Logo', 310, 310), ('Wide310x150Logo', 310, 150), ('SplashScreen', 620, 300)]:
    add(f'{B}/icon/store/{name}.png', w, h, tile(w, h))


def main():
    jobs = []
    only = sys.argv[sys.argv.index('--only') + 1] if '--only' in sys.argv else ''   # часть имени файла
    for i, (out, w, h, html) in enumerate(JOBS):
        if only not in out:
            continue
        os.makedirs(os.path.dirname(out), exist_ok=True)
        p = f'{T}/social/_kit{i}.html'
        open(p, 'w').write(html)
        jobs.append({'html': p, 'out': out, 'w': w, 'h': h})
    json.dump(jobs, open(T + '/_jobs.json', 'w'))
    try:
        subprocess.run(['node', T + '/render.js', T + '/_jobs.json'], check=True)
    finally:
        for f in os.listdir(T + '/social'):
            if f.startswith('_kit'):
                os.remove(f'{T}/social/{f}')
        os.remove(T + '/_jobs.json')
    print(len(jobs), 'ok')


if __name__ == '__main__':
    main()
