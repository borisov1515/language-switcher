// typoglot.com: the owner's page (/admin) creates promo codes and keys here (ADR-046).
// Works only when the project has LICENSE_ADMIN_KEY set (24 signs or more);
// send it as "Authorization: Bearer <key>". Anyone else gets "Not found".
const crypto = require('crypto');
const lic = require('./_license');

module.exports = async (req, res) => {
  res.setHeader('Cache-Control', 'no-store');
  const key = process.env.LICENSE_ADMIN_KEY || '';
  const sent = String(req.headers.authorization || '').replace(/^Bearer\s+/i, '');
  const a = crypto.createHash('sha256').update(key).digest();
  const b = crypto.createHash('sha256').update(sent).digest();
  if (key.length < 24 || !crypto.timingSafeEqual(a, b)) return res.status(404).send('Not found');
  if (req.method !== 'POST') { res.setHeader('Allow', 'POST'); return res.status(405).json({ result: 'method' }); }

  let body = req.body || {};
  if (typeof body === 'string') { try { body = JSON.parse(body); } catch (e) { body = {}; } }
  try {
    return res.status(200).json(await lic.adminRequest(lic.blobStore(), body));
  } catch (e) {
    console.error('license-admin: failed:', e && e.name);
    return res.status(500).json({ result: 'error' });
  }
};
