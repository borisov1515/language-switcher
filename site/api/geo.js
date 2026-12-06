// typoglot.com: which currency to show. Vercel puts the visitor's country (from the IP address)
// in the x-vercel-ip-country header; the answer is only "eur" or "usd". Nothing is stored or logged.
const EURO = new Set([
  // euro area
  'AT', 'BE', 'BG', 'HR', 'CY', 'EE', 'FI', 'FR', 'DE', 'GR', 'IE', 'IT', 'LV', 'LT', 'LU', 'MT', 'NL', 'PT', 'SK', 'SI', 'ES',
  // use the euro by agreement or in practice
  'AD', 'MC', 'SM', 'VA', 'ME', 'XK',
  // territories of euro-area countries with their own country code
  'AX', 'GP', 'MQ', 'GF', 'RE', 'YT', 'PM', 'BL', 'MF',
]);

module.exports = (req, res) => {
  const country = String(req.headers['x-vercel-ip-country'] || '').toUpperCase();
  res.setHeader('Cache-Control', 'private, max-age=3600');
  res.status(200).json({ cur: /^[A-Z]{2}$/.test(country) ? (EURO.has(country) ? 'eur' : 'usd') : null });
};
