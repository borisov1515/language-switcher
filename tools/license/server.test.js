// Checks of the licence server (site/api/_license.js, ADR-046) without network or Blob store:
// the store is a map in memory with the same ETag rules. Run: node --test tools/license/server.test.js
const test = require('node:test');
const assert = require('node:assert');
const crypto = require('node:crypto');
const path = require('node:path');
const lic = require(path.join(__dirname, '..', '..', 'site', 'api', '_license.js'));

function memoryStore() {
  const files = new Map();
  let n = 0;
  return {
    files,
    async read(p) { const f = files.get(p); return f ? { data: JSON.parse(f.text), etag: f.etag } : null; },
    async create(p, data) {
      if (files.has(p)) throw new lic.Exists();
      files.set(p, { text: JSON.stringify(data), etag: `e${++n}` });
    },
    async update(p, data, etag) {
      const f = files.get(p);
      if (!f || f.etag !== etag) throw new lic.Conflict();
      files.set(p, { text: JSON.stringify(data), etag: `e${++n}` });
    },
    async list(prefix) { return [...files.keys()].filter((k) => k.startsWith(prefix)); },
  };
}

const { privateKey, publicKey } = crypto.generateKeyPairSync('ed25519');
const install = () => crypto.randomBytes(16).toString('hex');

function verify(tok) {
  const [body, sig] = tok.split('.');
  assert.ok(crypto.verify(null, Buffer.from(body), publicKey, Buffer.from(sig, 'base64url')), 'подпись верна');
  return JSON.parse(Buffer.from(body, 'base64url').toString());
}

test('ключ: вид и разбор', () => {
  const k = lic.newKey();
  assert.match(k, /^TG-[2-9A-HJ-NP-Z]{5}(-[2-9A-HJ-NP-Z]{5}){3}$/);
  assert.strictEqual(lic.compactKey(k.toLowerCase().replace(/-/g, ' ')), k.replace(/-/g, ''));
  assert.strictEqual(lic.compactKey('TG-00000-AAAAA-AAAAA-AAAAA'), null, '0 нет в алфавите');
  assert.strictEqual(lic.compactKey('hello'), null);
  assert.strictEqual(lic.normCode(' friends-2026 '), 'FRIENDS-2026');
  assert.strictEqual(lic.normCode('ab'), null);
});

test('промокод: выдаёт ключ, считает использования, кончается', async () => {
  const s = memoryStore();
  let r = await lic.adminRequest(s, { action: 'promo_create', code: 'friends', uses: 2, days: 0, note: 'тест' });
  assert.strictEqual(r.result, 'ok');
  assert.strictEqual((await lic.adminRequest(s, { action: 'promo_create', code: 'FRIENDS', uses: 5 })).result, 'exists');

  const a = install();
  r = await lic.programRequest(s, { action: 'activate', key: 'Friends', install: a }, privateKey);
  assert.strictEqual(r.result, 'ok');
  assert.strictEqual(r.plan, 'promo');
  assert.strictEqual(r.ends, null, 'days 0 = навсегда');
  const p = verify(r.token);
  assert.strictEqual(p.i, a);
  assert.strictEqual(p.ends, 0);
  assert.ok(p.until - p.at === lic.GRACE_DAYS * 86400);

  const again = await lic.programRequest(s, { action: 'activate', key: 'FRIENDS', install: a }, privateKey);
  assert.strictEqual(again.key, r.key, 'та же копия получает тот же ключ, а не второй');

  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: 'FRIENDS', install: install() }, privateKey)).result, 'ok');
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: 'FRIENDS', install: install() }, privateKey)).result, 'promo_used_up');

  const list = await lic.adminRequest(s, { action: 'promo_list' });
  assert.strictEqual(list.promos[0].used, 2);
  assert.strictEqual((await lic.adminRequest(s, { action: 'key_list' })).keys.length, 2);
});

test('промокод на 30 дней и выключенный промокод', async () => {
  const s = memoryStore();
  await lic.adminRequest(s, { action: 'promo_create', code: 'MONTH', uses: 10, days: 30 });
  const r = await lic.programRequest(s, { action: 'activate', key: 'month', install: install() }, privateKey);
  const left = Date.parse(r.ends) / 1000 - Date.now() / 1000;
  assert.ok(left > 29.9 * 86400 && left <= 30 * 86400, 'ключ на 30 дней');
  assert.ok(verify(r.token).ends > 0);

  await lic.adminRequest(s, { action: 'promo_disable', code: 'month' });
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: 'MONTH', install: install() }, privateKey)).result, 'promo_unknown');
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: 'NOPE', install: install() }, privateKey)).result, 'promo_unknown');

  await lic.adminRequest(s, { action: 'promo_create', code: 'OLD1', uses: 10, ends: '2020-01-01' });
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: 'OLD1', install: install() }, privateKey)).result, 'promo_ended');
});

test('ключ: три компьютера, перенос, отзыв', async () => {
  const s = memoryStore();
  const made = await lic.adminRequest(s, { action: 'key_create', count: 1, devices: 3, note: 'Андрей' });
  const key = made.keys[0].key;
  const ids = [install(), install(), install(), install()];
  for (const i of ids.slice(0, 3)) {
    assert.strictEqual((await lic.programRequest(s, { action: 'activate', key, install: i }, privateKey)).result, 'ok');
  }
  const over = await lic.programRequest(s, { action: 'activate', key, install: ids[3] }, privateKey);
  assert.deepStrictEqual(over, { result: 'limit', devices: 3 });

  // Повторная активация той же копии не занимает место.
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key, install: ids[0] }, privateKey)).used, 3);

  // Перенос: освободить место на одном компьютере и занять на другом.
  assert.strictEqual((await lic.programRequest(s, { action: 'release', key, install: ids[0] }, privateKey)).result, 'ok');
  assert.strictEqual((await lic.programRequest(s, { action: 'refresh', key, install: ids[0] }, privateKey)).result, 'released');
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key, install: ids[3] }, privateKey)).result, 'ok');

  // Ежедневная проверка не переписывает файл каждый раз.
  const before = s.files.get([...s.files.keys()].find((k) => k.startsWith('licenses/keys/'))).etag;
  assert.strictEqual((await lic.programRequest(s, { action: 'refresh', key, install: ids[1] }, privateKey)).result, 'ok');
  const after = s.files.get([...s.files.keys()].find((k) => k.startsWith('licenses/keys/'))).etag;
  assert.strictEqual(before, after);

  await lic.adminRequest(s, { action: 'key_revoke', key });
  assert.strictEqual((await lic.programRequest(s, { action: 'refresh', key, install: ids[1] }, privateKey)).result, 'revoked');
  await lic.adminRequest(s, { action: 'key_restore', key });
  await lic.adminRequest(s, { action: 'key_reset', key });
  assert.strictEqual((await lic.programRequest(s, { action: 'refresh', key, install: ids[1] }, privateKey)).result, 'released');
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key, install: ids[1] }, privateKey)).used, 1);
});

test('два запроса одновременно не занимают одно последнее место дважды', async () => {
  const s = memoryStore();
  const key = (await lic.adminRequest(s, { action: 'key_create', devices: 1 })).keys[0].key;
  const out = await Promise.all([install(), install(), install()].map((i) =>
    lic.programRequest(s, { action: 'activate', key, install: i }, privateKey)));
  assert.strictEqual(out.filter((o) => o.result === 'ok').length, 1);
  assert.strictEqual(out.filter((o) => o.result === 'limit').length, 2);

  await lic.adminRequest(s, { action: 'promo_create', code: 'ONE1', uses: 1 });
  const got = await Promise.all([install(), install(), install()].map((i) =>
    lic.programRequest(s, { action: 'activate', key: 'ONE1', install: i }, privateKey)));
  assert.strictEqual(got.filter((o) => o.result === 'ok').length, 1);
});

test('плохие запросы', async () => {
  const s = memoryStore();
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: 'X', install: 'zz' })).result, 'bad_request');
  assert.strictEqual((await lic.programRequest(s, { action: 'activate', key: '!!', install: install() })).result, 'bad_key');
  assert.strictEqual((await lic.programRequest(s, { action: 'refresh', key: lic.newKey(), install: install() })).result, 'unknown');
  assert.strictEqual((await lic.programRequest(s, { action: 'drop', install: install() })).result, 'bad_request');
  assert.strictEqual((await lic.adminRequest(s, { action: 'promo_create', code: 'OK-CODE', uses: 0 })).result, 'bad_uses');
  assert.strictEqual((await lic.adminRequest(s, { action: 'promo_create', code: 'OK-CODE', uses: 1, days: -3 })).result, 'bad_days');
});

test('открытый ключ для программы: 32 байта', () => {
  assert.match(lic.publicKeyHex(privateKey), /^[0-9a-f]{64}$/);
});
