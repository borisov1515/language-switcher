// typoglot.com: export of the launch waitlist as CSV, for the owner only.
// Works only when the project has WAITLIST_EXPORT_KEY set; send it as "Authorization: Bearer <key>".
const crypto = require('crypto');
const { list, get } = require('@vercel/blob');

module.exports = async (req, res) => {
  res.setHeader('Cache-Control', 'no-store');
  const key = process.env.WAITLIST_EXPORT_KEY || '';
  const sent = String(req.headers.authorization || '').replace(/^Bearer\s+/i, '');
  const a = crypto.createHash('sha256').update(key).digest(), b = crypto.createHash('sha256').update(sent).digest();
  if (key.length < 24 || !crypto.timingSafeEqual(a, b)) return res.status(404).send('Not found');

  const rows = [];
  let cursor;
  do {
    const page = await list({ prefix: 'waitlist/', cursor, limit: 1000 });
    for (const item of page.blobs) {
      const file = await get(item.pathname, { access: 'private' });
      if (!file || !file.stream) continue;
      try { rows.push(JSON.parse(await new Response(file.stream).text())); } catch (e) { /* skip a broken file */ }
    }
    cursor = page.hasMore ? page.cursor : undefined;
  } while (cursor);
  rows.sort((x, y) => String(x.at).localeCompare(String(y.at)));
  if (req.query && req.query.count !== undefined) return res.status(200).json({ count: rows.length });
  const csv = ['email,lang,place,at'].concat(rows.map(r => [r.email, r.lang, r.place, r.at].map(v => `"${String(v || '').replace(/"/g, '""')}"`).join(','))).join('\n');
  res.setHeader('Content-Type', 'text/csv; charset=utf-8');
  return res.status(200).send(csv + '\n');
};
