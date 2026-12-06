/* Typoglot site: language menu, currency, keys demo, waitlist form, analytics consent. No dependencies. */
(function () {
  var doc = document, root = doc.documentElement;
  function store(k, v) { try { if (v === undefined) return localStorage.getItem(k); localStorage.setItem(k, v); } catch (e) { return null; } }

  // Language menus close on outside click and on Escape.
  doc.addEventListener('click', function (e) {
    doc.querySelectorAll('details.langmenu[open]').forEach(function (d) { if (!d.contains(e.target)) d.open = false; });
  });
  doc.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') doc.querySelectorAll('details.langmenu[open]').forEach(function (d) { d.open = false; });
  });

  // Currency: the visitor's choice, else euro for euro-area time zones, else the page default.
  var EURO = /^(Europe\/(Paris|Berlin|Busingen|Madrid|Rome|Amsterdam|Brussels|Vienna|Lisbon|Dublin|Helsinki|Mariehamn|Athens|Luxembourg|Malta|Ljubljana|Bratislava|Tallinn|Riga|Vilnius|Zagreb|Sofia|Monaco|Andorra|San_Marino|Vatican|Podgorica)|Asia\/(Nicosia|Famagusta)|Atlantic\/(Canary|Madeira|Azores)|Africa\/Ceuta)$/;
  function setCur(c) {
    root.dataset.cur = c;
    doc.querySelectorAll('.price').forEach(function (p) { p.textContent = p.dataset[c]; });
    doc.querySelectorAll('.cur button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.cur === c)); });
  }
  var cur = store('tg-cur');
  if (cur !== 'usd' && cur !== 'eur') {
    cur = null;
    try { var tz = Intl.DateTimeFormat().resolvedOptions().timeZone; if (tz) cur = EURO.test(tz) ? 'eur' : (root.lang === 'en' ? 'usd' : null); } catch (e) {}
  }
  if (cur && cur !== root.dataset.cur) setCur(cur);
  doc.querySelectorAll('.cur button').forEach(function (b) {
    b.addEventListener('click', function () { setCur(b.dataset.cur); store('tg-cur', b.dataset.cur); });
  });

  // Keys panel: plays the three examples in turn. Still for people who ask for less motion.
  var demo = doc.querySelector('.hero-demo[data-examples]');
  if (demo && !matchMedia('(prefers-reduced-motion: reduce)').matches && !/[?&]still=1/.test(location.search)) {
    var ex = JSON.parse(demo.dataset.examples), i = 0;
    var keys = demo.querySelector('.keys'), got = demo.querySelector('[data-got]'),
        fixed = demo.querySelector('[data-fixed]'), code = demo.querySelector('[data-code]');
    setInterval(function () {
      if (doc.hidden) return;
      demo.classList.add('is-swapping');
      setTimeout(function () {
        i = (i + 1) % ex.length;
        var e = ex[i];
        keys.innerHTML = e.keys.map(function (k) { return '<span class="key"><i>' + k[0] + '</i><b>' + k[1] + '</b></span>'; }).join('');
        got.textContent = e.got; fixed.textContent = e.fixed; code.textContent = e.code;
        demo.classList.remove('is-swapping');
      }, 320);
    }, 4200);
  }

  // Waitlist: sends the address to /api/subscribe and shows the answer in place.
  doc.querySelectorAll('form[data-waitlist]').forEach(function (f) {
    var el = f.elements, msg = f.querySelector('.waitlist__msg'), btn = f.querySelector('button');
    f.noValidate = true;
    function say(kind, key) { msg.hidden = false; msg.className = 'waitlist__msg is-' + kind; msg.textContent = msg.dataset[key]; }
    f.addEventListener('submit', function (e) {
      e.preventDefault();
      var email = el.email.value.trim();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email)) { say('bad', 'bad'); el.email.focus(); return; }
      btn.disabled = true;
      fetch(f.action, { method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email: email, lang: el.lang.value, src: el.src.value, company: el.company.value }) })
        .then(function (r) {
          if (r.ok) { f.classList.add('is-done'); say('ok', 'ok'); }
          else say('bad', r.status === 400 ? 'bad' : 'err');
        })
        .catch(function () { say('bad', 'err'); })
        .then(function () { btn.disabled = false; });
    });
  });

  // Google Analytics loads only after the visitor allows it.
  var ga = doc.body.dataset.ga, box = doc.querySelector('.consent');
  if (ga && box) {
    var loaded = false;
    function load() {
      if (loaded) return; loaded = true;
      window.dataLayer = window.dataLayer || [];
      window.gtag = function () { window.dataLayer.push(arguments); };
      window.gtag('js', new Date()); window.gtag('config', ga);
      var s = doc.createElement('script'); s.async = true;
      s.src = 'https://www.googletagmanager.com/gtag/js?id=' + encodeURIComponent(ga);
      doc.head.appendChild(s);
    }
    var choice = store('tg-consent');
    if (choice === 'yes') load(); else if (choice !== 'no') box.hidden = false;
    box.querySelectorAll('[data-consent]').forEach(function (b) {
      b.addEventListener('click', function () {
        var was = store('tg-consent');
        store('tg-consent', b.dataset.consent); box.hidden = true;
        if (b.dataset.consent === 'yes') load();
        else if (was === 'yes') location.reload();   // stop counting from the next page view
      });
    });
    doc.querySelectorAll('[data-consent-open]').forEach(function (b) {
      b.addEventListener('click', function () { box.hidden = false; });
    });
  }
})();
