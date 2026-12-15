#!/usr/bin/env node
// Пробный сервер обновлений для test-update.ps1 (ADR-045). Слушает только этот компьютер
// (127.0.0.1), отдаёт два файла из папки и записывает каждый запрос программы: метод, адрес и
// заголовки. По этой записи проверка видит, что именно программа отправила в сеть.
//
//   node tools/installer/update-server.mjs <папка> <порт> <файл записи>
import { createServer } from 'node:http';
import { appendFileSync, createReadStream, statSync } from 'node:fs';
import { join } from 'node:path';

const [dir, port, log] = process.argv.slice(2);
if (!dir || !port || !log) {
  console.error('нужны три аргумента: папка, порт, файл записи');
  process.exit(2);
}
const files = {
  '/latest.json': ['latest.json', 'application/json'],
  '/setup.exe': ['setup.exe', 'application/octet-stream'],
};

createServer((req, res) => {
  // Опрос «сервер уже поднялся?» от самой проверки: в запись не идёт.
  if (req.url === '/ping') {
    res.writeHead(204).end();
    return;
  }
  appendFileSync(log, JSON.stringify({ at: new Date().toISOString(), method: req.method, url: req.url, headers: req.headers }) + '\n');
  const known = files[req.url];
  if (!known || req.method !== 'GET') {
    res.writeHead(404).end();
    return;
  }
  const path = join(dir, known[0]);
  let size;
  try {
    size = statSync(path).size;
  } catch {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { 'Content-Type': known[1], 'Content-Length': size });
  createReadStream(path).pipe(res);
}).listen(Number(port), '127.0.0.1');
