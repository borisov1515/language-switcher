// typoglot.com: launch waitlist. One small JSON file per address in a private Vercel Blob store.
// Stored: address, page language, form place, time. Not stored: IP address, browser, anything else.
const crypto = require('crypto');
const { put } = require('@vercel/blob');

const LANGS = ['en', 'es', 'uk', 'ru', 'fr', 'it', 'pt', 'tr'];
const PLACES = ['hero', 'closing', 'download'];
const EMAIL = /^[^\s@<>"',;]+@[^\s@<>"',;]+\.[^\s@<>"',;]{2,}$/;
const HOSTS = /^https:\/\/((www\.)?typoglot\.com|[a-z0-9-]+\.vercel\.app)$/;

module.exports = async (req, res) => {
  const json = /application\/json/.test(req.headers['content-type'] || '');
  const reply = (code, key) => {
    res.setHeader('Cache-Control', 'no-store');
    if (json) return res.status(code).json({ result: key });
    // Without scripts the form posts here directly: answer with a plain page.
    const text = { ok: "Done. We'll write on launch day.", bad: 'Check the email address.', error: "That didn't go through. Try again a bit later." }[key] || key;
    res.setHeader('Content-Type', 'text/html; charset=utf-8');
    return res.status(code).send(`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Typoglot</title><p style="font:17px/1.5 system-ui;margin:48px 24px">${text} <a href="/">typoglot.com</a></p>`);
  };
  if (req.method !== 'POST') { res.setHeader('Allow', 'POST'); return reply(405, 'method'); }
  const origin = req.headers.origin;
  if (origin && !HOSTS.test(origin)) return reply(403, 'origin');

  let b = req.body || {};
  if (typeof b === 'string') { try { b = JSON.parse(b); } catch (e) { b = {}; } }
  if (b.company) return reply(200, 'ok');             // hidden field: only bots fill it in
  const email = String(b.email || '').trim().toLowerCase();
  if (email.length > 254 || !EMAIL.test(email)) return reply(400, 'bad');

  const record = {
    email,
    lang: LANGS.includes(b.lang) ? b.lang : 'en',
    place: PLACES.includes(b.src) ? b.src : 'hero',
    at: new Date().toISOString(),
    offer: 'one month free at launch',
  };
  const name = crypto.createHash('sha256').update(email).digest('hex').slice(0, 32);
  try {
    await put(`waitlist/${name}.json`, JSON.stringify(record), {
      access: 'private', contentType: 'application/json', addRandomSuffix: false, allowOverwrite: true,
    });
  } catch (e) {
    console.error('waitlist: store failed:', e && e.name);   // never log the address
    return reply(500, 'error');
  }
  return reply(200, 'ok');
};
