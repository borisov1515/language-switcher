#!/usr/bin/env python3
"""Builds the static pages of typoglot.com.

    python3 tools/site/build_site.py <outDir> <lucideIconsDir> [--ga G-XXXXXXX] [--released]

Texts live in tools/site/i18n/<lang>.json (English is the source; a key missing
in another language falls back to English and is reported). Settings live in
tools/site/config.json. Icons come from lucide-static (ISC)."""
import html, json, pathlib, re, sys

HERE = pathlib.Path(__file__).parent
args = [a for a in sys.argv[1:] if not a.startswith("--")]
OUT = pathlib.Path(args[0])
LUCIDE = pathlib.Path(args[1])
CFG = json.loads((HERE / "config.json").read_text(encoding="utf-8"))
if "--released" in sys.argv:
    CFG["released"] = True
if "--ga" in sys.argv:
    CFG["ga_id"] = sys.argv[sys.argv.index("--ga") + 1]
RELEASED = CFG["released"]
GA = CFG["ga_id"]
DOMAIN = CFG["domain"]
LANGS = CFG["languages"]          # order of the language menu, as on buildeya.com
BRAND = OUT / "assets" / "img"

STR = {l: json.loads((HERE / "i18n" / f"{l}.json").read_text(encoding="utf-8")) for l in LANGS}
MISSING = {}


def icon(name):
    s = (LUCIDE / f"{name}.svg").read_text()
    s = re.sub(r"<!--.*?-->", "", s, flags=re.S)
    s = re.sub(r'\s+class="[^"]*"', "", s)
    s = s.replace('stroke-width="2"', 'stroke-width="1.75"')
    s = re.sub(r"\s+", " ", s).strip()
    return s.replace("<svg ", '<svg aria-hidden="true" ', 1)


def svg(name, cls=""):
    """Inline a brand SVG so its dark parts follow the text color."""
    s = (BRAND / name).read_text()
    s = re.sub(r"<title>.*?</title>", "", s)
    s = re.sub(r'\s(width|height|role|aria-label)="[^"]*"', "", s)
    return s.replace("<svg ", f'<svg aria-hidden="true" class="{cls}" ', 1)


WORDMARK = svg("typoglot-wordmark-color.svg").replace('fill="#1C2360"', 'fill="currentColor"')
SYMBOL = svg("typoglot-symbol-color.svg").replace('fill="#FF5B2E"', 'class="mark-a"').replace('fill="#1C2360"', 'class="mark-b"')
APPICON = svg("typoglot-app-icon-small.svg", "app-icon")
APPICON_BIG = svg("typoglot-app-icon.svg", "app-icon")

# The theme is set before first paint: ?theme=dark|light wins, otherwise the system setting (CSS).
THEME_JS = ("<script>(function(){var q=new URLSearchParams(location.search),t=q.get('theme'),"
            "d=document.documentElement;if(t==='dark'||t==='light')d.dataset.theme=t;"
            "if(q.get('still')==='1')d.dataset.still='1'})()</script>")

# Keyboard rows, for the line above the headline: the slogan typed in the wrong layout.
EN_ROWS = "qwertyuiop[]asdfghjkl;'zxcvbnm,./"
RU_ROWS = "йцукенгшщзхъфывапролджэячсмитьбю."
UK_ROWS = "йцукенгшщзхїфівапролджєячсмитьбю."
FOLD = str.maketrans("áàâãäéèêëíìîïóòôõöúùûüçñışğİ", "aaaaaeeeeiiiiooooouuuucnisgi")


def wrong_layout(text, lang):
    src, dst = {"ru": (RU_ROWS, EN_ROWS), "uk": (UK_ROWS, EN_ROWS)}.get(lang, (EN_ROWS, RU_ROWS))
    out = []
    for ch in text:
        low = ch.lower().translate(FOLD) if src is EN_ROWS else ch.lower()
        i = src.find(low)
        m = dst[i] if i >= 0 else ch
        out.append(m.upper() if ch.isupper() else m)
    return "".join(out)


def price(lang, amount, cur):
    if lang == "en":
        return ("$" if cur == "usd" else "€") + amount
    return amount.replace(".", ",") + " " + ("$" if cur == "usd" else "€")


class Page:
    def __init__(self, lang):
        self.lang = lang
        self.pre = "" if lang == "en" else f"/{lang}"
        self.cur = CFG["default_currency"].get(lang, "usd")

    def t(self, key, **kw):
        s = STR[self.lang].get(key)
        if s is None:
            MISSING.setdefault(self.lang, []).append(key)
            s = STR["en"][key]
        return s.format(**kw) if kw else s

    def url(self, page=""):
        return (self.pre + "/" + page) if page else (self.pre or "/")

    def money(self, amount):
        return (f'<span class="price" data-usd="{price(self.lang, amount, "usd")}" '
                f'data-eur="{price(self.lang, amount, "eur")}">{price(self.lang, amount, self.cur)}</span>')

    def head(self, title, desc, page=""):
        alts = "".join(
            f'<link rel="alternate" hreflang="{l}" href="{DOMAIN}{Page(l).url(page)}">\n' for l in LANGS)
        return f"""<!doctype html>
<html lang="{self.lang}" data-cur="{self.cur}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{html.escape(desc, quote=True)}">
<link rel="canonical" href="{DOMAIN}{self.url(page)}">
{alts}<link rel="alternate" hreflang="x-default" href="{DOMAIN}{Page('en').url(page)}">
<meta property="og:type" content="website">
<meta property="og:title" content="{html.escape(title, quote=True)}">
<meta property="og:description" content="{html.escape(desc, quote=True)}">
<meta property="og:url" content="{DOMAIN}{self.url(page)}">
<meta property="og:image" content="{DOMAIN}/assets/img/typoglot-og-1200x630.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/assets/img/typoglot-app-icon-small.svg" type="image/svg+xml">
<link rel="preload" href="/assets/fonts/Manrope-VF.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/assets/fonts/Inter-VF.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/site.css">
{THEME_JS}
<script src="/assets/site.js" defer></script>
</head>
<body{f' data-ga="{GA}"' if GA else ''}>
"""

    def langmenu(self, page, where):
        here = ' aria-current="true"'
        items = "".join(
            f'<li><a href="{Page(l).url(page)}" lang="{l}" hreflang="{l}"'
            f'{here if l == self.lang else ""}>{STR[l]["lang_name"]}</a></li>' for l in LANGS)
        return (f'<details class="langmenu langmenu--{where}"><summary aria-label="{self.t("lang_label")}">'
                f'{icon("globe")}<span class="langmenu__name">{self.t("lang_name")}</span>'
                f'<span class="langmenu__code">{self.lang.upper()}</span>{icon("chevron-down")}</summary>'
                f'<ul>{items}</ul></details>')

    def header(self, page=""):
        home = self.url()
        cur = ' aria-current="page"' if page == "download" else ""
        return f"""<header class="site-header">
  <div class="wrap">
    <a class="logo" href="{home}" aria-label="{self.t('home_aria')}">{WORDMARK}</a>
    <nav class="nav" aria-label="{self.t('nav_main')}">
      <a href="{home}#fix">{self.t('nav_how')}</a>
      <a href="{home}#pricing">{self.t('nav_pricing')}</a>
      <a href="{home}#privacy">{self.t('nav_privacy')}</a>
      <a href="{home}#questions">{self.t('nav_questions')}</a>
    </nav>
    {self.langmenu(page, 'top')}
    <a class="btn" href="{self.url('download')}"{cur}>{self.t('nav_download')}</a>
  </div>
</header>
"""

    def cta(self, large=True):
        if RELEASED:
            return (f'<a class="btn btn--primary btn--lg" href="{self.url("download")}">'
                    f'{icon("download")}{self.t("cta_download")}</a>')
        return f'<span class="soon-tag"><i></i>{self.t("cta_soon")}</span>'

    def waitlist(self, where):
        """Email form shown until release. Posts to /api/subscribe (site/api/subscribe.js)."""
        if RELEASED:
            return ""
        t, q = self.t, lambda k: html.escape(self.t(k), quote=True)
        return f"""<form class="waitlist" id="waitlist-{where}" action="/api/subscribe" method="post" data-waitlist>
      <p class="waitlist__h">{t('wl_h')}</p>
      <div class="waitlist__row">
        <label class="sr-only" for="wl-{where}">{t('wl_label')}</label>
        <input class="waitlist__input" id="wl-{where}" type="email" name="email" required maxlength="254" autocomplete="email" inputmode="email" placeholder="{q('wl_ph')}">
        <input class="waitlist__hp" type="text" name="company" tabindex="-1" autocomplete="off" aria-hidden="true">
        <input type="hidden" name="lang" value="{self.lang}"><input type="hidden" name="src" value="{where}">
        <button class="btn btn--primary btn--lg" type="submit">{t('wl_btn')}</button>
      </div>
      <p class="small waitlist__note">{t('wl_note')} <a href="{self.url('privacy')}">{t('nav_privacy')}</a></p>
      <p class="waitlist__msg" role="status" aria-live="polite" hidden data-ok="{q('wl_ok')}" data-bad="{q('wl_bad')}" data-err="{q('wl_err')}"></p>
    </form>"""

    def closing(self, page="", cta=True):
        block = ""
        if cta:
            block = f"""
  <div class="wrap closing__cta">
    <div class="closing__mark">{SYMBOL}</div>
    <h2 class="h1">{self.t('close_h')}</h2>
    <p class="lead">{self.t('close_lead')}</p>
    <div class="cta-row">{self.cta()}</div>
    {self.waitlist('closing')}
    <p class="small hero__meta">{self.t('hero_meta')}</p>
  </div>"""
        notes = f'\n        <a href="{self.url("download")}#releases">{self.t("foot_notes")}</a>' if RELEASED else ""
        cookies = f'\n        <button type="button" class="linklike" data-consent-open>{self.t("foot_cookies")}</button>' if GA else ""
        consent = ""
        if GA:
            consent = f"""
<div class="consent" role="dialog" aria-label="{self.t('foot_cookies')}" hidden>
  <p>{self.t('consent_text')} <a href="{self.url('privacy')}">{self.t('nav_privacy')}</a></p>
  <div class="consent__actions">
    <button type="button" class="btn" data-consent="no">{self.t('consent_no')}</button>
    <button type="button" class="btn btn--primary" data-consent="yes">{self.t('consent_yes')}</button>
  </div>
</div>"""
        return f"""<div class="closing">{block}
  <footer class="site-footer">
    <div class="wrap">
      <span class="logo">{WORDMARK}</span>
      <nav aria-label="{self.t('nav_footer')}">
        <a href="{self.url('download')}">{self.t('nav_download')}</a>{notes}
        <a href="{self.url('privacy')}">{self.t('nav_privacy')}</a>{cookies}
        <a href="mailto:{CFG['email']}">{CFG['email']}</a>
      </nav>
      {self.langmenu(page, 'foot')}
      <p class="small">© {CFG['year']} {CFG['publisher']}. {self.t('foot_slogan')}</p>
    </div>
  </footer>
</div>{consent}
</body>
</html>
"""

    def hero_demo(self):
        ex = CFG["demo_examples"]
        first = ex[0]
        keys = "".join(f'<span class="key"><i>{a}</i><b>{b}</b></span>' for a, b in first["keys"])
        data = html.escape(json.dumps(ex, ensure_ascii=False), quote=True)
        return f"""<div class="demo hero-demo" role="img" aria-label="{html.escape(self.t('demo_aria'), quote=True)}" data-examples="{data}">
      <p class="demo__label">{self.t('demo_pressed')}</p>
      <div class="keys">{keys}</div>
      <span class="key key--wide key--space">{self.t('key_space')}</span>
      <p class="demo__label">{self.t('demo_got')}</p>
      <p class="hero-demo__line"><span class="wrong" data-got>{first['got']}</span></p>
      <p class="demo__label">{self.t('demo_fixed')}</p>
      <p class="hero-demo__line"><span data-fixed>{first['fixed']}</span><span class="caret"></span><span class="badge" data-code>{first['code']}</span></p>
    </div>"""

    def hero(self):
        # The headline is sized per language so that each half stays on one line
        # in the 744 px text column; --h1k keeps that ratio on narrower screens.
        size = CFG.get("hero_size", {}).get(self.lang, 72)
        wrong = CFG.get("hero_wrong_size", {}).get(self.lang)
        wrong_style = f' style="--wr:{wrong}px"' if wrong else ""
        return f"""<section class="hero">
  <div class="wrap hero__grid">
    <div>
      <p class="hero__wrong"{wrong_style} aria-hidden="true">{html.escape(wrong_layout(self.t('hero_h1a'), self.lang))}</p>
      <h1 class="display" style="--h1:{size}px;--h1k:{size / 744:.4f}"><span>{self.t('hero_h1a')}</span> <span>{self.t('hero_h1b')}</span></h1>
      <p class="lead">{self.t('hero_lead')}</p>
      <div class="cta-row">
        {self.cta()}
        <a class="btn btn--quiet" href="#fix">{self.t('cta_how')}</a>
      </div>
      {self.waitlist('hero')}
      <p class="small muted hero__meta">{self.t('hero_meta')}</p>
    </div>
    {self.hero_demo()}
  </div>
</section>"""

    def pricing(self):
        once, month = CFG["prices"]["once"], CFG["prices"]["month"]
        if RELEASED:
            b1 = f'<a class="btn btn--primary" href="{CFG["buy_url_once"]}">{self.t("price_buy")}</a>'
            b2 = f'<a class="btn" href="{CFG["buy_url_month"]}">{self.t("price_subscribe")}</a>'
            soon = ""
        else:
            b1 = b2 = ""
            soon = f'<p class="muted pricing__soon">{self.t("price_soon")}</p>'
        return f"""<section class="section section--rule" id="pricing">
  <div class="wrap pricing">
    <div class="pricing__text">
      <h2 class="h2">{self.t('price_h')}</h2>
      <p>{self.t('price_lead')}</p>
      <div class="cur" role="group" aria-label="{self.t('cur_label')}">
        <button type="button" data-cur="usd" aria-pressed="{'true' if self.cur == 'usd' else 'false'}">USD</button>
        <button type="button" data-cur="eur" aria-pressed="{'true' if self.cur == 'eur' else 'false'}">EUR</button>
      </div>
    </div>
    <div class="pricing__plans">
      <div class="plan">
        <h3 class="h4">{self.t('plan1_name')}</h3>
        <p class="plan__price">{self.money(once)}</p>
        <p class="muted">{self.t('plan1_note')}</p>{b1}
      </div>
      <div class="plan">
        <h3 class="h4">{self.t('plan2_name')}</h3>
        <p class="plan__price">{self.money(month)} <span class="plan__per">{self.t('plan2_per')}</span></p>
        <p class="muted">{self.t('plan2_note')}</p>{b2}
      </div>
      {soon}
    </div>
  </div>
</section>"""

    def index(self):
        t = self.t
        pairs = "".join(
            f'<span class="wrong">{a}</span><span class="arrow">→</span><span>{b}</span>' for a, b in [
                ("ghbdtn", "привет"), ("руддщ", "hello"), ("lzre.", "дякую"),
                ("cgfcb,j", "спасибо"), ("Ghbdtn", "Привет")])
        chips = "".join(f'<span class="chip">{c}</span>' for c in
                        ["userId", "React", "example.com/docs", "anna@example.com", "snake_case", "#standup", "v2.1"])
        money = dict(once=self.money(CFG["prices"]["once"]), month=self.money(CFG["prices"]["month"]))
        faq_html = "".join(
            f'<details{" open" if i == 1 else ""}><summary>{t(f"faq{i}_q")}{icon("chevron-down")}</summary>'
            f'<p>{t(f"faq{i}_a").format(**money)}</p></details>' for i in [1, 2, 9, 3, 4, 5, 6, 7, 8])
        return self.head(t("title_home"), t("desc_home")) + self.header() + f"""<main>
{self.hero()}

<section class="section section--rule" id="fix">
  <div class="wrap feature">
    <div class="feature__text">
      <h2 class="h1">{t('fix_h')}</h2>
      <p class="lead">{t('fix_lead')}</p>
      <div class="points">
        <div><h3 class="h4">{t('fix_p1_h')}</h3><p>{t('fix_p1')}</p></div>
        <div><h3 class="h4">{t('fix_p2_h')}</h3><p>{t('fix_p2')}</p></div>
        <div><h3 class="h4">{t('fix_p3_h')}</h3><p>{t('fix_p3')}</p></div>
      </div>
    </div>
    <div class="feature__visual demo pairs">
      <p class="demo__label">{t('pairs_label')}</p>
      <div class="pairs__grid" style="margin-top:16px">{pairs}</div>
      <div class="pairs__rest">
        <p class="demo__label">{t('rest_label')}</p>
        <div class="chips">{chips}</div>
      </div>
    </div>
  </div>
</section>

<section class="section section--rule" id="match">
  <div class="wrap feature feature--flip">
    <div class="feature__text">
      <h2 class="h1">{t('match_h')}</h2>
      <p class="lead">{t('match_lead')}</p>
      <div class="points">
        <div><h3 class="h4">{t('match_p1_h')}</h3><p>{t('match_p1')}</p></div>
        <div><h3 class="h4">{t('match_p2_h')}</h3><p>{t('match_p2')}</p></div>
      </div>
    </div>
    <div class="feature__visual">
      <div class="chat" role="img" aria-label="{html.escape(t('chat_aria'), quote=True)}">
        <div class="chat__list">
          <div class="chat__item chat__item--on"><span class="chat__avatar">М</span><div class="chat__meta"><div class="chat__name">Мама</div><div class="chat__preview">Купи, будь ласка, хліба</div></div></div>
          <div class="chat__item"><span class="chat__avatar">D</span><div class="chat__meta"><div class="chat__name">Design team</div><div class="chat__preview">Shipping on Friday?</div></div></div>
          <div class="chat__item"><span class="chat__avatar">К</span><div class="chat__meta"><div class="chat__name">Катя</div><div class="chat__preview">Во сколько завтра?</div></div></div>
        </div>
        <div class="chat__thread">
          <div class="chat__title">Мама</div>
          <div class="bubble">Привіт! Ти вже вдома?</div>
          <div class="bubble bubble--me">Майже, буду за 10 хвилин</div>
          <div class="bubble">Купи, будь ласка, хліба</div>
          <div class="chat__input"><span class="caret"></span>{t('chat_input')}
            <span class="pointer">{icon('mouse-pointer-2')}<span class="badge">UA</span></span>
          </div>
        </div>
      </div>
    </div>
  </div>
</section>

<section class="section band" id="privacy">
  <div class="wrap">
    <h2 class="h1">{t('band_h')}</h2>
    <div class="facts">
      <div class="fact">{icon('book-open-text')}<h3 class="h4">{t('fact5_h')}</h3><p>{t('fact5')}</p></div>
      <div class="fact">{icon('wifi-off')}<h3 class="h4">{t('fact1_h')}</h3><p>{t('fact1')}</p></div>
      <div class="fact">{icon('user-round-x')}<h3 class="h4">{t('fact2_h')}</h3><p>{t('fact2')}</p></div>
      <div class="fact">{icon('hard-drive')}<h3 class="h4">{t('fact3_h')}</h3><p>{t('fact3')}</p></div>
      <div class="fact">{icon('key-round')}<h3 class="h4">{t('fact4_h')}</h3><p>{t('fact4')}</p></div>
    </div>
  </div>
</section>

<section class="section" id="control">
  <div class="wrap duo">
    <div>
      <h2 class="h2">{t('undo_h')}</h2>
      <div class="demo undo" role="img" aria-label="{html.escape(t('undo_aria'), quote=True)}">
        <span>привет</span><span class="key key--wide">{icon('delete')}Backspace</span><span class="nowrap"><span class="arrow">→</span><span>ghbdtn</span></span>
      </div>
      <ul class="list">
        <li>{t('undo_l1')}</li>
        <li>{t('undo_l2')}</li>
        <li>{t('undo_l3')}</li>
      </ul>
    </div>
    <div>
      <h2 class="h2">{t('why_h')}</h2>
      <div class="why" role="img" aria-label="{html.escape(t('why_aria'), quote=True)}">
        <div class="why__bar">{APPICON}{t('why_bar')}</div>
        <div class="why__row"><span class="why__tag why__tag--fixed">{t('why_t1')}</span><span>{t('why_r1')}</span></div>
        <div class="why__row"><span class="why__tag">{t('why_t2')}</span><span>{t('why_r2')}</span></div>
        <div class="why__row"><span class="why__tag">{t('why_t3')}</span><span>{t('why_r3')}</span></div>
        <div class="why__row"><span class="why__tag why__tag--fixed">{t('why_t4')}</span><span>{t('why_r4')}</span></div>
        <div class="why__row"><span class="why__tag">{t('why_t5')}</span><span>{t('why_r5')}</span></div>
      </div>
      <p class="muted" style="margin-top:20px">{t('why_note')}</p>
    </div>
  </div>
</section>

<section class="section section--rule" id="languages">
  <div class="wrap langs">
    <div class="langs__text">
      <h2 class="h2">{t('langs_h')}</h2>
      <p>{t('langs_p')}</p>
    </div>
    <div class="langs__list">
      <div class="lang"><div class="lang__code">EN</div><div class="lang__name" lang="en">English</div></div>
      <div class="lang"><div class="lang__code">RU</div><div class="lang__name" lang="ru">Русский</div></div>
      <div class="lang"><div class="lang__code">UA</div><div class="lang__name" lang="uk">Українська</div></div>
    </div>
  </div>
</section>

{self.pricing()}

<section class="section section--rule" id="questions">
  <div class="wrap faq">
    <div class="faq__head">
      <h2 class="h2">{t('faq_h')}</h2>
      <p>{t('faq_p')}</p>
    </div>
    <div class="faq__list">{faq_html}</div>
  </div>
</section>
</main>
""" + self.closing()

    def download(self):
        t = self.t
        rel = CFG["release"]
        if RELEASED:
            sub = t("dl_version", v=rel["version"], date=rel["date"])
            actions = (f'<a class="btn btn--primary btn--lg" href="{rel["url"]}">{icon("download")}{t("cta_download")}</a>'
                       f'<span class="small muted">{rel["file"]}, {rel["size"]}</span>')
            sha = f'<div><dt>SHA-256</dt><dd><code>{rel["sha256"]}</code></dd></div>'
            releases = f"""
    <div class="releases" id="releases">
      <h2 class="h2">{t('foot_notes')}</h2>
      <div class="release"><div><div class="h4">{rel['version']}</div><div class="small muted">{rel['date']}</div></div><p>{t('rel_first')}</p></div>
    </div>"""
        else:
            sub = t("dl_soon_p")
            actions = self.cta() + self.waitlist('download')
            sha = releases = ""
        return self.head(t("dl_title"), t("dl_desc"), "download") + self.header("download") + f"""<main>
<div class="wrap page-head">
  <h1 class="display">{t('dl_h1')}</h1>
  <p class="lead">{t('dl_lead')}</p>
</div>
<div class="wrap dl">
  <section class="dl__card" aria-labelledby="win">
    <div class="dl__top">
      {APPICON_BIG}
      <div>
        <h2 class="h2" id="win">{t('dl_card_h')}</h2>
        <p class="muted">{sub}</p>
      </div>
    </div>
    <div class="dl__actions">{actions}</div>
    <dl class="specs">
      <div><dt>{t('spec1_k')}</dt><dd>{t('spec1_v')}</dd></div>
      <div><dt>{t('spec2_k')}</dt><dd>{t('spec2_v')}</dd></div>
      <div><dt>{t('spec3_k')}</dt><dd>{t('spec3_v')}</dd></div>
      {sha}
    </dl>
  </section>
  <section class="dl__steps" aria-labelledby="after">
    <h2 class="h3" id="after">{t('steps_h')}</h2>
    <ol class="steps">
      <li><h3 class="h4">{t('step1_h')}</h3><p>{t('step1')}</p></li>
      <li><h3 class="h4">{t('step2_h')}</h3><p>{t('step2')}</p><span class="tray">{APPICON}{t('tray_on')}</span></li>
      <li><h3 class="h4">{t('step3_h')}</h3><p>{t('step3')}</p><span class="demo mini"><span class="wrong">ghbdtn</span><span class="arrow">→</span><span>привет</span></span></li>
    </ol>
  </section>
</div>
<section class="section section--rule">
  <div class="wrap">
    <div class="notes">
      <div class="note"><h2 class="h4">{t('note1_h')}</h2><p>{t('note1')}</p></div>
      <div class="note"><h2 class="h4">{t('note2_h')}</h2><p>{t('note2')}</p></div>
      <div class="note"><h2 class="h4">{t('note3_h')}</h2><p>{t('note3')}</p></div>
    </div>{releases}
  </div>
</section>
</main>
""" + self.closing("download", cta=False)

    def privacy(self):
        t = self.t
        site = t("priv5_ga") if GA else t("priv5_none")
        body = "".join(f'\n  <h2 class="h3">{t(f"priv{i}_h")}</h2>\n  <p>{t(f"priv{i}")}</p>' for i in range(1, 5))
        launch = "" if RELEASED else f'\n  <h2 class="h3">{t("priv7_h")}</h2>\n  <p>{t("priv7")}</p>'
        return self.head(t("priv_title"), t("priv_desc"), "privacy") + self.header("privacy") + f"""<main>
<div class="wrap page-head">
  <h1 class="display">{t('priv_h1')}</h1>
  <p class="lead">{t('priv_lead')}</p>
</div>
<div class="wrap prose">{body}
  <h2 class="h3">{t('priv5_h')}</h2>
  <p>{site}</p>{launch}
  <h2 class="h3">{t('priv6_h')}</h2>
  <p>{t('priv6')}</p>
</div>
</main>
""" + self.closing("privacy", cta=False)

    def notfound(self):
        """One 404 page for every address: the host serves /404.html whatever the path,
        so its three texts are swapped in the browser by the language prefix of the address."""
        t = self.t
        table = {l: {"h": STR[l].get("nf_h1", STR["en"]["nf_h1"]), "p": STR[l].get("nf_p", STR["en"]["nf_p"]),
                     "a": STR[l].get("nf_home", STR["en"]["nf_home"]),
                     "w": wrong_layout(STR[l].get("nf_h1", STR["en"]["nf_h1"]), l), "u": Page(l).url()} for l in LANGS}
        js = ("<script>(function(){var T=" + json.dumps(table, ensure_ascii=False) +
              ",m=location.pathname.match(/^\\/([a-z]{2})(\\/|$)/),l=m&&T[m[1]]?m[1]:null;if(!l)return;"
              "var s=T[l],q=function(k){return document.querySelector('[data-nf='+k+']')};"
              "document.documentElement.lang=l;q('h').textContent=s.h;q('p').textContent=s.p;"
              "q('w').textContent=s.w;q('a').textContent=s.a;q('a').href=s.u})()</script>")
        return self.head(t("nf_title"), t("nf_p")).replace('<meta name="description"', '<meta name="robots" content="noindex">\n<meta name="description"', 1) + self.header() + f"""<main>
<div class="wrap center-page">
  <p class="hero__wrong" aria-hidden="true" data-nf="w">{wrong_layout(t('nf_h1'), self.lang)}</p>
  <h1 class="display" data-nf="h">{t('nf_h1')}</h1>
  <p class="lead muted" style="margin-top:20px;max-width:520px" data-nf="p">{t('nf_p')}</p>
  <div class="cta-row"><a class="btn" href="{self.url()}" data-nf="a">{t('nf_home')}</a></div>
</div>
{js}
</main>
""" + self.closing(cta=False)


def write(rel, text):
    p = OUT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


for lang in LANGS:
    pg = Page(lang)
    d = "" if lang == "en" else f"{lang}/"
    write(f"{d}index.html", pg.index())
    write(f"{d}download.html", pg.download())
    write(f"{d}privacy.html", pg.privacy())
write("404.html", Page("en").notfound())

urls = "".join(
    f"<url><loc>{DOMAIN}{Page(l).url(p)}</loc>" + "".join(
        f'<xhtml:link rel="alternate" hreflang="{a}" href="{DOMAIN}{Page(a).url(p)}"/>' for a in LANGS) + "</url>\n"
    for p in ["", "download", "privacy"] for l in LANGS)
write("sitemap.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" '
      'xmlns:xhtml="http://www.w3.org/1999/xhtml">\n' + urls + "</urlset>\n")
write("robots.txt", f"User-agent: *\nAllow: /\nSitemap: {DOMAIN}/sitemap.xml\n")
(OUT / "soon.html").unlink(missing_ok=True)

print(f"built {len(LANGS)} languages, released={RELEASED}, analytics={'on' if GA else 'off'}")
for lang, keys in MISSING.items():
    print(f"  {lang}: {len(set(keys))} texts fall back to English: {', '.join(sorted(set(keys))[:8])}…")
