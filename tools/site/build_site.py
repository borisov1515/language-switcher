#!/usr/bin/env python3
"""Builds the static mock pages of typoglot.com into the folder given as argv[1].
Icons come from lucide-static (ISC), folder given as argv[2]."""
import re, sys, pathlib

OUT = pathlib.Path(sys.argv[1])
LUCIDE = pathlib.Path(sys.argv[2])


def icon(name):
    s = (LUCIDE / f"{name}.svg").read_text()
    s = re.sub(r"<!--.*?-->", "", s, flags=re.S)
    s = re.sub(r'\s+class="[^"]*"', "", s)
    s = s.replace('stroke-width="2"', 'stroke-width="1.75"')
    s = re.sub(r"\s+", " ", s).strip()
    return s.replace("<svg ", '<svg aria-hidden="true" ', 1)


THEME_JS = ("<script>(function(){var q=new URLSearchParams(location.search),d=document.documentElement;"
            "if(q.get('theme')==='dark')d.dataset.theme='dark';if(q.get('v'))d.dataset.variant=q.get('v');"
            "if(q.get('short'))d.dataset.short='1'})()</script>")

BRAND = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else OUT / "assets" / "img"


def svg(name, cls=""):
    """Inline a brand SVG so its dark parts follow the text color."""
    s = (BRAND / name).read_text()
    s = re.sub(r"<title>.*?</title>", "", s)
    s = re.sub(r'\s(width|height|role|aria-label)="[^"]*"', "", s)
    return s.replace("<svg ", f'<svg aria-hidden="true" class="{cls}" ', 1)


WORDMARK = svg("typoglot-wordmark-color.svg").replace('fill="#16181D"', 'fill="currentColor"')
SYMBOL = svg("typoglot-symbol-color.svg").replace('fill="#FF5B2E"', 'class="mark-a"').replace('fill="#16181D"', 'class="mark-b"')
APPICON = svg("typoglot-app-icon-small.svg", "app-icon")
APPICON_BIG = svg("typoglot-app-icon.svg", "app-icon")


def head(title, desc):
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{desc}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{desc}">
<meta property="og:image" content="https://typoglot.com/assets/img/typoglot-og-1200x630.png">
<link rel="icon" href="assets/img/typoglot-app-icon-small.svg" type="image/svg+xml">
<link rel="stylesheet" href="assets/site.css">
{THEME_JS}
</head>
<body>
"""


def logo(inverse_only=False):
    return WORDMARK


def header(current="", bare=False):
    nav = "" if bare else f"""
    <nav class="nav" aria-label="Main">
      <a href="index.html#fix">How it works</a>
      <a href="index.html#privacy">Privacy</a>
      <a href="index.html#questions">Questions</a>
    </nav>
    <a class="btn" href="download.html"{' aria-current="page"' if current == 'download' else ''}>Download</a>"""
    return f"""<header class="site-header">
  <div class="wrap">
    <a class="logo" href="index.html" aria-label="Typoglot, home">{logo()}</a>{nav}
  </div>
</header>
"""


def closing(cta=True, soon=False):
    if soon:
        block = ""
    elif cta:
        block = f"""
  <div class="wrap closing__cta">
    <div class="closing__mark">{SYMBOL}</div>
    <h2 class="h1">Stop retyping. Start typing.</h2>
    <p class="lead">Typoglot sits in the tray and keeps up with you. You won't notice it. That's the point.</p>
    <div class="cta-row">
      <a class="btn btn--primary btn--lg" href="download.html">{icon('download')}Download for Windows</a>
    </div>
    <p class="small hero__meta">For Windows 10 and 11. Works offline, no account.</p>
  </div>"""
    else:
        block = ""
    mark = ""
    links = "" if soon else """
      <nav aria-label="Footer">
        <a href="download.html">Download</a>
        <a href="download.html#releases">Release notes</a>
        <a href="privacy.html">Privacy</a>
        <a href="mailto:hello@typoglot.com">hello@typoglot.com</a>
      </nav>"""
    return f"""<div class="closing">{mark}{block}
  <footer class="site-footer">
    <div class="wrap">
      <span class="logo">{logo(True)}</span>{links}
      <p class="small">© 2026 Typoglot. Type in any language. Never the wrong one.</p>
    </div>
  </footer>
</div>
</body>
</html>
"""


KEYS = [("G", "п"), ("H", "р"), ("B", "и"), ("D", "в"), ("T", "е"), ("N", "т")]


def hero_demo():
    keys = "".join(f'<span class="key"><i>{a}</i><b>{b}</b></span>' for a, b in KEYS)
    return f"""<div class="demo hero-demo" role="img" aria-label="You pressed G, H, B, D, T, N and space in the English layout and got ghbdtn. Typoglot fixed it to привет and switched the layout to Russian.">
      <p class="demo__label">You pressed</p>
      <div class="keys">{keys}</div>
      <span class="key key--wide key--space">space</span>
      <p class="demo__label">You got</p>
      <p class="hero-demo__line"><span class="wrong">ghbdtn</span></p>
      <p class="demo__label">Typoglot fixed it</p>
      <p class="hero-demo__line">привет<span class="caret"></span><span class="badge">RU</span></p>
    </div>"""


def pair(a, b):
    return f'<span class="wrong">{a}</span><span class="arrow">→</span><span>{b}</span>'


def index():
    pairs = "".join(pair(a, b) for a, b in [
        ("ghbdtn", "привет"), ("руддщ", "hello"), ("lzre.", "дякую"),
        ("cgfcb,j", "спасибо"), ("Ghbdtn", "Привет")])
    chips = "".join(f'<span class="chip">{c}</span>' for c in
                    ["userId", "React", "example.com/docs", "anna@example.com", "snake_case", "#standup", "v2.1"])
    faq = [
        ("Does Typoglot record what I type?",
         "No. It holds the word you're typing in memory just long enough to check it, then lets it go. Nothing you type is written to disk or sent anywhere."),
        ("Does it need the internet?",
         "No. Typoglot has no network code, so it works the same with Wi-Fi off. It can't send your typing anywhere, because it can't send anything."),
        ("How does it know which language a chat is in?",
         "When you open a chat, Typoglot reads the messages visible in that window, right on your computer, and works out the language. The text is never saved."),
        ("What happens in password fields?",
         "Nothing. Typoglot doesn't fix or remember anything typed into a password field."),
        ("What if it fixes a word I typed on purpose?",
         "Press Backspace right after the fix and the word comes back exactly as you typed it. Typoglot leaves that word alone for the rest of the session."),
        ("Do I need an account?",
         "No account, no sign-up, no email. Download it, run it, type."),
        ("Is there a version for Mac?",
         "Windows comes first. The macOS version is next."),
    ]
    faq_html = "".join(
        f'<details{" open" if i == 0 else ""}><summary>{q}{icon("chevron-down")}</summary><p>{a}</p></details>'
        for i, (q, a) in enumerate(faq))
    return head("Typoglot: type in any language, never the wrong one",
                "Typoglot fixes words typed in the wrong keyboard layout and switches to the right language before you start. For Windows. Works offline.") + header() + f"""<main>
<section class="hero">
  <div class="wrap hero__grid">
    <div>
      <p class="hero__wrong" aria-hidden="true">Ензу шт фтн дфтпгфпую</p>
      <h1 class="display"><span>Type in any language.</span> <span>Never the wrong one.</span></h1>
      <p class="lead">Typoglot fixes words typed in the wrong layout and switches to the right language before you start, by reading the chat you're in.</p>
      <div class="cta-row">
        <a class="btn btn--primary btn--lg" href="download.html">{icon('download')}Download for Windows</a>
        <a class="btn btn--quiet" href="#fix">See how it works</a>
      </div>
      <p class="small muted hero__meta">For Windows 10 and 11. Works offline, no account.</p>
    </div>
    {hero_demo()}
  </div>
</section>

<section class="section section--rule" id="fix">
  <div class="wrap feature">
    <div class="feature__text">
      <h2 class="h1">Fix as you type</h2>
      <p class="lead">Type a word in the wrong layout and press space. Typoglot retypes it in the right one and switches the layout, so the next word comes out right too.</p>
      <div class="points">
        <div><h3 class="h4">Keeps capitals and punctuation</h3><p>Ghbdtn becomes Привет. The comma key becomes б when that's what you meant.</p></div>
        <div><h3 class="h4">Leaves what you meant</h3><p>Links, emails, code and names stay as they are. When Typoglot isn't sure, it does nothing.</p></div>
        <div><h3 class="h4">Works in any app</h3><p>Messengers, browsers, editors, mail. No plug-ins, no extensions.</p></div>
      </div>
    </div>
    <div class="feature__visual demo pairs">
      <p class="demo__label">Fixed when you press space</p>
      <div class="pairs__grid" style="margin-top:16px">{pairs}</div>
      <div class="pairs__rest">
        <p class="demo__label">Left as is</p>
        <div class="chips">{chips}</div>
      </div>
    </div>
  </div>
</section>

<section class="section section--rule" id="match">
  <div class="wrap feature feature--flip">
    <div class="feature__text">
      <h2 class="h1">Match the chat</h2>
      <p class="lead">Your family chat, your work chat. Typoglot knows which is which. Open a conversation in Ukrainian and your keyboard is already in Ukrainian, before the first letter.</p>
      <div class="points">
        <div><h3 class="h4">Reads the conversation, not the menus</h3><p>An app with English menus and a Ukrainian chat still gets Ukrainian.</p></div>
        <div><h3 class="h4">Never switches mid-word</h3><p>Already typing? Typoglot stays out of the way.</p></div>
      </div>
    </div>
    <div class="feature__visual">
      <div class="chat" role="img" aria-label="A messenger with three chats in Ukrainian, English and Russian. The Ukrainian chat is open and the layout badge next to the pointer shows UA.">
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
          <div class="chat__input"><span class="caret"></span>Message
            <span class="pointer">{icon('mouse-pointer-2')}<span class="badge">UA</span></span>
          </div>
        </div>
      </div>
    </div>
  </div>
</section>

<section class="section band" id="privacy">
  <div class="wrap">
    <h2 class="h1">Nothing you type leaves your computer.<br>Not even to us.</h2>
    <div class="facts">
      <div class="fact">{icon('wifi-off')}<h3 class="h4">Works offline</h3><p>Typoglot has no network code. Turn off Wi-Fi and nothing changes.</p></div>
      <div class="fact">{icon('user-round-x')}<h3 class="h4">No account</h3><p>No sign-up, no email, nothing to log in to.</p></div>
      <div class="fact">{icon('hard-drive')}<h3 class="h4">Nothing stored</h3><p>What you type and what's on your screen are never saved or logged.</p></div>
      <div class="fact">{icon('key-round')}<h3 class="h4">Passwords stay yours</h3><p>In password fields Typoglot does nothing and remembers nothing.</p></div>
    </div>
  </div>
</section>

<section class="section" id="control">
  <div class="wrap duo">
    <div>
      <h2 class="h2">Backspace undoes it. Your choice always wins.</h2>
      <div class="demo undo" role="img" aria-label="Press Backspace right after a fix and привет turns back into ghbdtn.">
        <span>привет</span><span class="key key--wide">{icon('delete')}Backspace</span><span class="nowrap"><span class="arrow">→</span><span>ghbdtn</span></span>
      </div>
      <ul class="list">
        <li>Press Backspace right after a fix to get your word back.</li>
        <li>Pick a layout by hand and Typoglot respects it until you move to another chat.</li>
        <li>Pause for an hour, or for one app, from the tray.</li>
      </ul>
    </div>
    <div>
      <h2 class="h2">Wondering why? Typoglot will tell you.</h2>
      <div class="why" role="img" aria-label="The Why panel lists recent decisions, each with its reason.">
        <div class="why__bar">{APPICON}Why panel</div>
        <div class="why__row"><span class="why__tag why__tag--fixed">Fixed</span><span><code>ghbdtn</code> → <code>привет</code>: Russian dictionary match.</span></div>
        <div class="why__row"><span class="why__tag">Left</span><span><code>userId</code> as is: looks like code.</span></div>
        <div class="why__row"><span class="why__tag">Skipped</span><span><code>React</code>: looks like a name in English text.</span></div>
        <div class="why__row"><span class="why__tag why__tag--fixed">Switched</span><span>to Ukrainian: the open chat is in Ukrainian.</span></div>
        <div class="why__row"><span class="why__tag">Paused</span><span>for Visual Studio Code.</span></div>
      </div>
      <p class="muted" style="margin-top:20px">Every fix and every skip comes with its reason, in plain words.</p>
    </div>
  </div>
</section>

<section class="section section--rule" id="languages">
  <div class="wrap langs">
    <div class="langs__text">
      <h2 class="h2">English, Russian and Ukrainian to start</h2>
      <p>Typoglot works with the keyboard layouts installed in Windows. More languages are on the way.</p>
    </div>
    <div class="langs__list">
      <div class="lang"><div class="lang__code">EN</div><div class="lang__name">English</div></div>
      <div class="lang"><div class="lang__code">RU</div><div class="lang__name">Русский</div></div>
      <div class="lang"><div class="lang__code">UA</div><div class="lang__name">Українська</div></div>
    </div>
  </div>
</section>

<section class="section section--rule" id="questions">
  <div class="wrap faq">
    <div class="faq__head">
      <h2 class="h2">Fair questions, plain answers</h2>
      <p>Mostly about privacy, because that's what people ask first.</p>
    </div>
    <div class="faq__list">{faq_html}</div>
  </div>
</section>
</main>
""" + closing()


def download():
    return head("Download Typoglot for Windows",
                "Download Typoglot for Windows 10 and 11. One small installer, no account, works offline.") + header("download") + f"""<main>
<div class="wrap page-head">
  <h1 class="display">Download Typoglot</h1>
  <p class="lead">One small installer. No account, and no internet needed once it's on your computer.</p>
</div>
<div class="wrap dl">
  <section class="dl__card" aria-labelledby="win">
    <div class="dl__top">
      {APPICON_BIG}
      <div>
        <h2 class="h2" id="win">Typoglot for Windows</h2>
        <p class="muted">Version 1.0.0, released March 2, 2027</p>
      </div>
    </div>
    <div class="dl__actions">
      <a class="btn btn--primary btn--lg" href="#">{icon('download')}Download for Windows</a>
      <span class="small muted">TypoglotSetup-1.0.0.exe, 8.4 MB</span>
    </div>
    <dl class="specs">
      <div><dt>Works on</dt><dd>Windows 10 (22H2) and Windows 11</dd></div>
      <div><dt>Install rights</dt><dd>No administrator rights needed</dd></div>
      <div><dt>Internet</dt><dd>Not needed. Typoglot works offline.</dd></div>
      <div><dt>SHA-256</dt><dd><code>9f2c41d07a6be35518c0e4a2b7d93f6e0a18c5d4427be9a03c6f1d58e7b2a490</code></dd></div>
    </dl>
  </section>
  <section class="dl__steps" aria-labelledby="after">
    <h2 class="h3" id="after">After the download</h2>
    <ol class="steps">
      <li><h3 class="h4">Run the installer</h3><p>It takes a few seconds and doesn't ask for administrator rights.</p></li>
      <li><h3 class="h4">Find Typoglot in the tray</h3><p>The split “o” next to the clock means it's on.</p><span class="tray">{APPICON}Typoglot — on</span></li>
      <li><h3 class="h4">Just type</h3><p>Press space after a word. Backspace right after undoes a fix.</p><span class="demo mini"><span class="wrong">ghbdtn</span><span class="arrow">→</span><span>привет</span></span></li>
    </ol>
  </section>
</div>
<section class="section section--rule">
  <div class="wrap">
    <div class="notes">
      <div class="note"><h2 class="h4">Updates</h2><p>Typoglot never goes online, so it can't update itself. New versions appear on this page.</p></div>
      <div class="note"><h2 class="h4">Removing it</h2><p>Uninstall from Windows Settings, under Apps. Nothing is left behind.</p></div>
      <div class="note"><h2 class="h4">On a Mac?</h2><p>Windows comes first. The macOS version is next.</p></div>
    </div>
    <div class="releases" id="releases">
      <h2 class="h2">Release notes</h2>
      <div class="release"><div><div class="h4">1.0.0</div><div class="small muted">March 2, 2027</div></div><p>First release. Fix as you type and Match the chat for English, Russian and Ukrainian. Layout badge, tray menu, settings and the Why panel.</p></div>
    </div>
  </div>
</section>
</main>
""" + closing(cta=False)


def privacy():
    return head("Privacy. Typoglot", "What Typoglot reads, what it keeps and what it sends: nothing.") + header() + """<main>
<div class="wrap page-head">
  <h1 class="display">Privacy</h1>
  <p class="lead">The short version: Typoglot doesn't collect anything, because it has no way to send it.</p>
</div>
<div class="wrap prose">
  <h2 class="h3">What Typoglot reads</h2>
  <p>The keys you press, to check the word you're typing. The text visible in the chat you just opened, to work out its language. Both happen on your computer.</p>
  <h2 class="h3">What it keeps</h2>
  <p>Your settings: which languages to use, which apps to skip, your shortcuts. Nothing you type and nothing from your screen is written to disk.</p>
  <h2 class="h3">What it sends</h2>
  <p>Nothing. Typoglot has no network code.</p>
  <h2 class="h3">Problem reports</h2>
  <p>If you choose to report a problem, Typoglot saves a report file for you to send. It contains nothing you typed. Open it to check before you share it.</p>
  <h2 class="h3">This website</h2>
  <p>typoglot.com uses no cookies and no trackers.</p>
</div>
</main>
""" + closing(cta=False)


def notfound():
    return head("Page not found. Typoglot", "This page doesn't exist.") + header() + """<main>
<div class="wrap center-page">
  <p class="hero__wrong" aria-hidden="true">Зфпу тще ащгтв</p>
  <h1 class="display">Page not found</h1>
  <p class="lead muted" style="margin-top:20px;max-width:520px">This address doesn't lead anywhere. We checked both layouts.</p>
  <div class="cta-row"><a class="btn" href="index.html">Go to the home page</a></div>
</div>
</main>
""" + closing(cta=False)


def soon():
    return head("Typoglot: type in any language, never the wrong one",
                "Typoglot fixes words typed in the wrong keyboard layout. Coming soon for Windows.") + header(bare=True) + f"""<main>
<section class="hero">
  <div class="wrap hero__grid">
    <div>
      <p class="hero__wrong" aria-hidden="true">Ензу шт фтн дфтпгфпую</p>
      <h1 class="display"><span>Type in any language.</span> <span>Never the wrong one.</span></h1>
      <p class="lead">Typoglot fixes words typed in the wrong layout and switches to the right language before you start, by reading the chat you're in.</p>
      <div class="cta-row"><span class="soon-tag"><i></i>Coming soon for Windows</span></div>
      <p class="small muted hero__meta">Works offline. No account. Nothing you type is stored or sent anywhere.</p>
    </div>
    {hero_demo()}
  </div>
</section>
</main>
""" + closing(soon=True)


for name, fn in [("index.html", index), ("download.html", download), ("privacy.html", privacy),
                 ("404.html", notfound), ("soon.html", soon)]:
    (OUT / name).write_text(fn(), encoding="utf-8")
    print("wrote", name)
