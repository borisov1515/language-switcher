// typoglot.com: licence keys, promo codes and activation (ADR-046). Shared code of
// api/license.js (the program asks here) and api/license-admin.js (the owner's page asks here).
// A file whose name starts with "_" is not a function on Vercel.
//
// Stored for a key: plan, end date, device limit, random install numbers of activated copies with
// first and last check time, where the key came from, the owner's note.
// Never stored or logged: IP address, computer or user name, anything typed in the program.
const crypto = require('crypto');

const DAY = 24 * 60 * 60;
const GRACE_DAYS = 30;           // the program works this long without reaching the server
const REFRESH_WRITE_DAYS = 7;    // a daily check rewrites "last seen" at most this often
const DEFAULT_DEVICES = 3;
const ALPHABET = '23456789ABCDEFGHJKLMNPQRSTUVWXYZ'; // 32 signs, no 0/O and 1/I/L
const KEY_BODY = 20;             // 20 signs of 5 bits = 100 random bits
const KEY_RE = new RegExp(`^TG[${ALPHABET}]{${KEY_BODY}}$`);
const CODE_RE = /^[A-Z0-9][A-Z0-9-]{3,31}$/;
const INSTALL_RE = /^[0-9a-f]{32}$/;

const now = () => Math.floor(Date.now() / 1000);
const iso = (t) => new Date(t * 1000).toISOString();
const unix = (s) => (s ? Math.floor(Date.parse(s) / 1000) : 0);

// ---- keys and codes -------------------------------------------------------------------------

function newKey() {
  const bytes = crypto.randomBytes(KEY_BODY);
  let body = '';
  for (const b of bytes) body += ALPHABET[b & 31];
  return formatKey('TG' + body);
}

// "tg-abcde fghij…" → "TGABCDEFGHIJ…" or null. Case, spaces and dashes do not matter.
function compactKey(s) {
  const c = String(s || '').toUpperCase().replace(/[^0-9A-Z]/g, '');
  return KEY_RE.test(c) ? c : null;
}

function formatKey(compact) {
  const body = compact.slice(2);
  return 'TG-' + body.match(/.{5}/g).join('-');
}

function normCode(s) {
  const c = String(s || '').trim().toUpperCase();
  return CODE_RE.test(c) ? c : null;
}

const keyPath = (compact) => `licenses/keys/${compact}.json`;
const promoPath = (code) => `licenses/promo/${code}.json`;
const redeemedPath = (code, install) => `licenses/redeemed/${code}/${install}.json`;

// ---- signed licence token -------------------------------------------------------------------
// token = base64url(JSON payload) + "." + base64url(Ed25519 signature of the first part).
// The program checks it with the public key built into it, so it works offline until "until".

function signingKey() {
  const raw = process.env.LICENSE_SIGNING_KEY || '';
  if (!raw) throw new Error('LICENSE_SIGNING_KEY is not set');
  return crypto.createPrivateKey({ key: Buffer.from(raw, 'base64'), format: 'der', type: 'pkcs8' });
}

function publicKeyHex(privateKey) {
  const der = crypto.createPublicKey(privateKey).export({ format: 'der', type: 'spki' });
  return der.subarray(der.length - 32).toString('hex');
}

function token(rec, install, key) {
  const t = now();
  const payload = {
    v: 1,
    k: crypto.createHash('sha256').update(rec.key).digest('hex').slice(0, 16),
    i: install,
    plan: rec.plan,
    ends: unix(rec.ends),           // 0 = never ends
    until: t + GRACE_DAYS * DAY,    // check again before this moment
    at: t,
  };
  const body = Buffer.from(JSON.stringify(payload)).toString('base64url');
  const sig = crypto.sign(null, Buffer.from(body), key || signingKey()).toString('base64url');
  return body + '.' + sig;
}

// ---- store ----------------------------------------------------------------------------------
// Small JSON files in the private Blob store. Writes that change a counter or a device list use
// the file's ETag, so two requests at once cannot both take the last device or the last use.

class Conflict extends Error {}
class Exists extends Error {}

function blobStore() {
  const blob = require('@vercel/blob');
  return {
    async read(path) {
      let file;
      try { file = await blob.get(path, { access: 'private', useCache: false }); } catch (e) {
        if (e instanceof blob.BlobNotFoundError) return null;
        throw e;
      }
      if (!file || !file.stream) return null;
      return { data: JSON.parse(await new Response(file.stream).text()), etag: file.blob.etag };
    },
    async create(path, data) {
      try {
        await blob.put(path, JSON.stringify(data), {
          access: 'private', contentType: 'application/json', addRandomSuffix: false,
          allowOverwrite: false, cacheControlMaxAge: 60,
        });
      } catch (e) {
        if (/already exists/i.test(String(e && e.message))) throw new Exists();
        throw e;
      }
    },
    async update(path, data, etag) {
      try {
        await blob.put(path, JSON.stringify(data), {
          access: 'private', contentType: 'application/json', addRandomSuffix: false,
          ifMatch: etag, cacheControlMaxAge: 60,
        });
      } catch (e) {
        if (e instanceof blob.BlobPreconditionFailedError) throw new Conflict();
        throw e;
      }
    },
    async list(prefix) {
      const out = [];
      let cursor;
      do {
        const page = await blob.list({ prefix, cursor, limit: 1000 });
        out.push(...page.blobs.map((b) => b.pathname));
        cursor = page.hasMore ? page.cursor : undefined;
      } while (cursor);
      return out;
    },
  };
}

// Read, change, write back with the ETag; on a clash read again. `change` returns
// { save: bool, result } and must not have side effects.
async function modify(store, path, change) {
  for (let attempt = 0; attempt < 5; attempt++) {
    const cur = await store.read(path);
    if (!cur) return change(null).result;
    const data = JSON.parse(JSON.stringify(cur.data));
    const out = change(data);
    if (!out.save) return out.result;
    try { await store.update(path, data, cur.etag); return out.result; } catch (e) {
      if (!(e instanceof Conflict)) throw e;
    }
  }
  return { result: 'busy' };
}

// ---- records --------------------------------------------------------------------------------

function keyRecord({ plan, days, ends, devices, source, note }) {
  const t = now();
  let end = null;
  if (ends) end = new Date(unix(ends) * 1000).toISOString();
  else if (days) end = iso(t + days * DAY);
  return {
    key: newKey(), plan: plan || 'full', created: iso(t), ends: end,
    devices: devices || DEFAULT_DEVICES, installs: [], source: source || {}, note: note || '',
    revoked: false,
  };
}

async function createKey(store, opts) {
  for (let attempt = 0; attempt < 5; attempt++) {
    const rec = keyRecord(opts);
    try { await store.create(keyPath(compactKey(rec.key)), rec); return rec; } catch (e) {
      if (!(e instanceof Exists)) throw e;
    }
  }
  throw new Error('could not make a unique key');
}

function keyState(rec, t) {
  if (rec.revoked) return 'revoked';
  if (rec.ends && unix(rec.ends) <= t) return 'expired';
  return 'ok';
}

// Activate (or re-check) a key on one install. `mayAdd`: a new install may take a free place.
async function useKey(store, compact, install, mayAdd, signer) {
  const t = now();
  const res = await modify(store, keyPath(compact), (rec) => {
    if (!rec) return { result: { result: 'unknown' } };
    const state = keyState(rec, t);
    if (state !== 'ok') return { result: { result: state } };
    const inst = rec.installs.find((x) => x.id === install);
    if (inst) {
      const stale = unix(inst.last) < t - REFRESH_WRITE_DAYS * DAY;
      if (stale) inst.last = iso(t);
      return { save: stale, result: { result: 'ok', rec } };
    }
    if (!mayAdd) return { result: { result: 'released' } };
    if (rec.installs.length >= rec.devices) {
      return { result: { result: 'limit', devices: rec.devices } };
    }
    rec.installs.push({ id: install, first: iso(t), last: iso(t) });
    return { save: true, result: { result: 'ok', rec } };
  });
  if (res.result !== 'ok') return res;
  return answer(res.rec, install, signer);
}

function answer(rec, install, signer) {
  return {
    result: 'ok',
    key: rec.key,
    plan: rec.plan,
    ends: rec.ends,
    devices: rec.devices,
    used: rec.installs.length,
    token: token(rec, install, signer),
  };
}

async function redeem(store, code, install, signer) {
  const t = now();
  // The same copy entering the same code again gets its key back, not a second key.
  const prev = await store.read(redeemedPath(code, install));
  if (prev) return useKey(store, compactKey(prev.data.key), install, true, signer);

  const taken = await modify(store, promoPath(code), (p) => {
    if (!p || p.disabled) return { result: { result: 'promo_unknown' } };
    if (p.ends && unix(p.ends) <= t) return { result: { result: 'promo_ended' } };
    if (p.used >= p.uses) return { result: { result: 'promo_used_up' } };
    p.used += 1;
    return { save: true, result: { result: 'ok', promo: p } };
  });
  if (taken.result !== 'ok') return taken;
  const p = taken.promo;
  const rec = await createKey(store, {
    plan: 'promo', days: p.days, devices: p.devices, source: { promo: code }, note: p.note,
  });
  try { await store.create(redeemedPath(code, install), { key: rec.key, at: iso(t) }); } catch (e) {
    if (!(e instanceof Exists)) throw e;
  }
  return useKey(store, compactKey(rec.key), install, true, signer);
}

// ---- the program's requests -----------------------------------------------------------------

async function programRequest(store, body, signer) {
  const action = String(body.action || '');
  const install = String(body.install || '');
  if (!INSTALL_RE.test(install)) return { result: 'bad_request' };

  if (action === 'activate') {
    const compact = compactKey(body.key);
    if (compact) return useKey(store, compact, install, true, signer);
    const code = normCode(body.key);
    if (code) return redeem(store, code, install, signer);
    return { result: 'bad_key' };
  }
  if (action === 'refresh') {
    const compact = compactKey(body.key);
    if (!compact) return { result: 'bad_key' };
    return useKey(store, compact, install, false, signer);
  }
  if (action === 'release') {
    const compact = compactKey(body.key);
    if (!compact) return { result: 'bad_key' };
    return modify(store, keyPath(compact), (rec) => {
      if (!rec) return { result: { result: 'unknown' } };
      const before = rec.installs.length;
      rec.installs = rec.installs.filter((x) => x.id !== install);
      return { save: rec.installs.length !== before, result: { result: 'ok' } };
    });
  }
  return { result: 'bad_request' };
}

// ---- the owner's requests -------------------------------------------------------------------

const int = (v, lo, hi) => {
  const n = Number(v);
  return Number.isInteger(n) && n >= lo && n <= hi ? n : null;
};
const days = (v) => (v === null || v === undefined || v === '' || Number(v) === 0 ? null : int(v, 1, 3650));
const text = (v) => String(v || '').slice(0, 200);

async function readAll(store, prefix) {
  const paths = await store.list(prefix);
  const out = [];
  for (const p of paths) {
    const r = await store.read(p);
    if (r) out.push(r.data);
  }
  return out;
}

async function adminRequest(store, body) {
  const a = String(body.action || '');
  const t = now();

  if (a === 'promo_list') {
    const list = await readAll(store, 'licenses/promo/');
    list.sort((x, y) => String(y.created).localeCompare(String(x.created)));
    return { result: 'ok', promos: list };
  }
  if (a === 'promo_create') {
    const code = normCode(body.code);
    if (!code) return { result: 'bad_code' };
    const uses = int(body.uses, 1, 100000);
    if (!uses) return { result: 'bad_uses' };
    const d = days(body.days);
    if (d === null && body.days && Number(body.days) !== 0) return { result: 'bad_days' };
    const promo = {
      code, uses, used: 0, days: d, devices: int(body.devices, 1, 20) || DEFAULT_DEVICES,
      ends: body.ends ? new Date(unix(body.ends) * 1000).toISOString() : null,
      note: text(body.note), created: iso(t), disabled: false,
    };
    try { await store.create(promoPath(code), promo); } catch (e) {
      if (e instanceof Exists) return { result: 'exists' };
      throw e;
    }
    return { result: 'ok', promo };
  }
  if (a === 'promo_disable' || a === 'promo_enable') {
    const code = normCode(body.code);
    if (!code) return { result: 'bad_code' };
    return modify(store, promoPath(code), (p) => {
      if (!p) return { result: { result: 'unknown' } };
      p.disabled = a === 'promo_disable';
      return { save: true, result: { result: 'ok', promo: p } };
    });
  }
  if (a === 'key_list') {
    const list = await readAll(store, 'licenses/keys/');
    list.sort((x, y) => String(y.created).localeCompare(String(x.created)));
    return { result: 'ok', keys: list };
  }
  if (a === 'key_create') {
    const count = int(body.count || 1, 1, 100);
    if (!count) return { result: 'bad_count' };
    const d = days(body.days);
    if (d === null && body.days && Number(body.days) !== 0) return { result: 'bad_days' };
    const plan = ['full', 'promo', 'test'].includes(body.plan) ? body.plan : 'full';
    const keys = [];
    for (let i = 0; i < count; i++) {
      keys.push(await createKey(store, {
        plan, days: d, devices: int(body.devices, 1, 20) || DEFAULT_DEVICES,
        source: { owner: true }, note: text(body.note),
      }));
    }
    return { result: 'ok', keys };
  }
  if (['key_revoke', 'key_restore', 'key_reset'].includes(a)) {
    const compact = compactKey(body.key);
    if (!compact) return { result: 'bad_key' };
    return modify(store, keyPath(compact), (rec) => {
      if (!rec) return { result: { result: 'unknown' } };
      if (a === 'key_revoke') rec.revoked = true;
      if (a === 'key_restore') rec.revoked = false;
      if (a === 'key_reset') rec.installs = [];
      return { save: true, result: { result: 'ok', key: rec } };
    });
  }
  return { result: 'bad_request' };
}

module.exports = {
  GRACE_DAYS, DEFAULT_DEVICES, newKey, compactKey, formatKey, normCode, token, publicKeyHex,
  signingKey, blobStore, programRequest, adminRequest, Conflict, Exists,
};
