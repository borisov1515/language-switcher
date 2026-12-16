// typoglot.com: the program activates and re-checks its licence here (ADR-046).
// Request: POST JSON { action: "activate" | "refresh" | "release", key, install }.
// "key" is a licence key or a promo code; "install" is a random number the program made once.
// Nothing else is sent and nothing else is stored; the IP address is not logged.
const lic = require('./_license');

module.exports = async (req, res) => {
  res.setHeader('Cache-Control', 'no-store');
  if (req.method !== 'POST') { res.setHeader('Allow', 'POST'); return res.status(405).json({ result: 'method' }); }
  let b = req.body || {};
  if (typeof b === 'string') { try { b = JSON.parse(b); } catch (e) { b = {}; } }
  try {
    const out = await lic.programRequest(lic.blobStore(), b);
    const code = out.result === 'ok' ? 200 : out.result === 'busy' ? 503 : out.result === 'bad_request' ? 400 : 200;
    return res.status(code).json(out);
  } catch (e) {
    console.error('license: failed:', e && e.name);   // never log the key or the install number
    return res.status(500).json({ result: 'error' });
  }
};
