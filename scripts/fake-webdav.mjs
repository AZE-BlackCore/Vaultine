// 本地假 WebDAV，用于同步功能的端到端实测。
//
// 只实现 Vaultine 真正用到的四个方法（PROPFIND / GET / PUT / MKCOL），
// 加一个 Basic 认证，行为对齐坚果云这类真实服务的常见表现：
// - PROPFIND depth 0 返回 207 + etag/content-length/last-modified
// - PUT 返回 201 + etag（不发 etag 的服务器会逼客户端多一次 PROPFIND）
// - 目录不存在的 PUT 返回 409
//
// 用法：node scripts/fake-webdav.mjs [端口] [用户] [密码]
// 另外暴露 GET /__state 便于测试脚本检查远端存了什么（真实服务没有这个）。

import http from 'node:http';
import crypto from 'node:crypto';

const port = Number(process.argv[2] || 8765);
const user = process.argv[3] || 'tester';
const pass = process.argv[4] || 'secret-pass';

/** path -> { body: Buffer, mtime: Date } */
const files = new Map();
/** 已创建的目录集合 */
const dirs = new Set(['/dav']);

const etagOf = (buf) => crypto.createHash('sha1').update(buf).digest('hex').slice(0, 16);

function authorized(req) {
  const h = req.headers.authorization || '';
  if (!h.startsWith('Basic ')) return false;
  const [u, p] = Buffer.from(h.slice(6), 'base64').toString('utf8').split(':');
  return u === user && p === pass;
}

function xmlEscape(s) {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function propfindBody(path, entry) {
  const isDir = !entry;
  return `<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>${xmlEscape(path)}${isDir ? '/' : ''}</D:href>
    <D:propstat>
      <D:prop>
        <D:displayname>${xmlEscape(path.split('/').pop())}</D:displayname>
        ${isDir ? '<D:resourcetype><D:collection/></D:resourcetype>' : '<D:resourcetype/>'}
        ${isDir ? '' : `<D:getcontentlength>${entry.body.length}</D:getcontentlength>`}
        ${isDir ? '' : `<D:getetag>"${etagOf(entry.body)}"</D:getetag>`}
        <D:getlastmodified>${(entry ? entry.mtime : new Date()).toUTCString()}</D:getlastmodified>
      </D:prop>
    </D:propstat>
  </D:response>
</D:multistatus>`;
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, `http://127.0.0.1:${port}`);
  const path = decodeURIComponent(url.pathname);

  // 测试专用：不校验认证，直接看远端状态
  if (path === '/__state') {
    const out = {};
    for (const [p, v] of files) {
      out[p] = { len: v.body.length, etag: etagOf(v.body), mtime: v.mtime.toISOString() };
    }
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ files: out, dirs: [...dirs] }));
    return;
  }

  if (!authorized(req)) {
    res.writeHead(401, { 'www-authenticate': 'Basic realm="fake-dav"' });
    res.end('unauthorized');
    return;
  }

  if (req.method === 'PROPFIND') {
    const entry = files.get(path);
    if (!entry && !dirs.has(path.replace(/\/$/, ''))) {
      res.writeHead(404);
      res.end('not found');
      return;
    }
    res.writeHead(207, { 'content-type': 'application/xml; charset=utf-8' });
    res.end(propfindBody(path, entry));
    return;
  }

  if (req.method === 'GET') {
    const entry = files.get(path);
    if (!entry) {
      res.writeHead(404);
      res.end('not found');
      return;
    }
    res.writeHead(200, {
      'content-type': 'application/octet-stream',
      'content-length': entry.body.length,
      etag: `"${etagOf(entry.body)}"`,
    });
    res.end(entry.body);
    return;
  }

  if (req.method === 'PUT') {
    const parent = path.slice(0, path.lastIndexOf('/')) || '/';
    if (!dirs.has(parent)) {
      res.writeHead(409);
      res.end('parent missing');
      return;
    }
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const body = Buffer.concat(chunks);
      const existed = files.has(path);
      files.set(path, { body, mtime: new Date() });
      res.writeHead(existed ? 204 : 201, { etag: `"${etagOf(body)}"` });
      res.end();
    });
    return;
  }

  if (req.method === 'MKCOL') {
    if (dirs.has(path)) {
      res.writeHead(405);
      res.end('exists');
      return;
    }
    const parent = path.slice(0, path.lastIndexOf('/')) || '/';
    if (!dirs.has(parent)) {
      res.writeHead(409);
      res.end('parent missing');
      return;
    }
    dirs.add(path);
    res.writeHead(201);
    res.end();
    return;
  }

  res.writeHead(405);
  res.end('method not allowed');
});

server.listen(port, '127.0.0.1', () => {
  console.log(`fake-webdav listening on http://127.0.0.1:${port}/dav  (user=${user})`);
});