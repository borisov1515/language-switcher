// typoglot.com: which currency to show, by the visitor's country as worked out from the IP address.
// The site's DNS proxy (Cloudflare) sees the visitor and passes the country in cf-ipcountry; Vercel then
// sees only the proxy, so its own x-vercel-ip-country is the fallback (and the answer on *.vercel.app).
// The reply is only "eur" or "usd". Nothing is stored or logged.
const EURO = new Set([
  // euro area
  'AT', 'BE', 'BG', 'HR', 'CY', 'EE', 'FI', 'FR', 'DE', 'GR', 'IE', 'IT', 'LV', 'LT', 'LU', 'MT', 'NL', 'PT', 'SK', 'SI', 'ES',
  // use the euro by agreement or in practice
  'AD', 'MC', 'SM', 'VA', 'ME', 'XK',
  // territories of euro-area countries with their own country code
  'AX', 'GP', 'MQ', 'GF', 'RE', 'YT', 'PM', 'BL', 'MF',
]);

module.exports = (req, res) => {
  const known = (v) => { v = String(v || '').toUpperCase(); return /^[A-Z]{2}$/.test(v) && v !== 'XX' ? v : ''; };   // XX: unknown
  const country = known(req.headers['cf-ipcountry']) || known(req.headers['x-vercel-ip-country']);
  res.setHeader('Cache-Control', 'private, max-age=3600');
  res.status(200).json({ cur: country ? (EURO.has(country) ? 'eur' : 'usd') : null });
};
