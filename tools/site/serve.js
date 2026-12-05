// Local preview of site/ with the same address rules as the host (no .html in addresses, /404.html for misses).
// Usage: node tools/site/serve.js site [port]
const http = require('http'), fs = require('fs'), path = require('path');
const root = path.resolve(process.argv[2] || 'site'), port = +(process.argv[3] || 4173);
const types = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript', '.svg': 'image/svg+xml',
  '.png': 'image/png', '.woff2': 'font/woff2', '.xml': 'application/xml', '.txt': 'text/plain', '.json': 'application/json' };
function resolve(urlPath) {
  const clean = path.normalize(decodeURIComponent(urlPath.split('?')[0])).replace(/^(\.\.[/\\])+/, '');
  const base = path.join(root, clean);
  for (const f of [base, base + '.html', path.join(base, 'index.html')])
    if (f.startsWith(root) && fs.existsSync(f) && fs.statSync(f).isFile()) return f;
  return null;
}
module.exports = { resolve, types, root };
if (require.main === module) {
  http.createServer((req, res) => {
    let f = resolve(req.url), code = 200;
    if (!f) { f = path.join(root, '404.html'); code = 404; }
    res.writeHead(code, { 'Content-Type': types[path.extname(f)] || 'application/octet-stream' });
    fs.createReadStream(f).pipe(res);
  }).listen(port, () => console.log('http://localhost:' + port));
}
