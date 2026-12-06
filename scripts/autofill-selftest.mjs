// 自动填充决策逻辑的自测。不碰真实浏览器，也不碰桌面端：
// mock 出 chrome.runtime / chrome.storage，让 background.js 的 autofill 分支跑真实代码路径。
//
// 为什么值得写：这段逻辑的失败模式是「本不该填的时候填了」，只能在无浏览器环境下
// 用穷举条件组合来证明它什么时候不填。
//
// 用法：node scripts/autofill-selftest.mjs

import { pathToFileURL } from 'node:url';
import { resolve, dirname } from 'node:path';

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..');

let nativeCalls = [];
let scenario = {};

// ---- chrome mock -----------------------------------------------------------

const store = {};
let listener = null;

globalThis.chrome = {
  runtime: {
    lastError: undefined,
    sendNativeMessage(_host, req, cb) {
      nativeCalls.push(req);
      const handler = scenario[req.op];
      if (!handler) {
        cb({ ok: false, id: req.id, error: { code: 'unexpected_op', message: req.op } });
        return;
      }
      cb({ ok: true, id: req.id, ...handler(req) });
    },
    onMessage: {
      addListener(fn) {
        listener = fn;
      },
    },
  },
  storage: {
    local: {
      async get(key) {
        if (typeof key === 'string') return { [key]: store[key] };
        return { ...store };
      },
      async set(obj) {
        Object.assign(store, obj);
      },
    },
  },
};

await import(pathToFileURL(resolve(root, 'extension/background.js')).href);

// ---- helpers ---------------------------------------------------------------

function ask(url) {
  nativeCalls = [];
  return new Promise((res) => {
    const ret = listener({ type: 'vaultine.autofill', url }, {}, res);
    if (ret !== true) res({ __no_async: true });
  });
}

let fails = 0;
function check(name, got, want) {
  const g = JSON.stringify(got);
  const w = JSON.stringify(want);
  if (g === w) {
    console.log(`  ok   ${name}`);
  } else {
    fails += 1;
    console.log(`  FAIL ${name}\n         want ${w}\n         got  ${g}`);
  }
}

const UNLOCKED = {
  status: () => ({ data: { unlocked: true, exists: true, count: 3 } }),
  match: (req) => ({
    data: {
      host: new URL(req.url).host.toLowerCase().replace(/^www\./, ''),
      matches: [{ id: 'e1', title: 'GitHub', level: 'exact' }],
    },
  }),
  fill: () => ({ data: { username: 'octocat', password: 'hunter2' } }),
};

const LOCKED = { status: () => ({ data: { unlocked: false, exists: true } }) };

// ---- 1. 开关关着：一次 native 调用都不该发生 -------------------------------

scenario = UNLOCKED;
delete store.autofill;
let r = await ask('https://github.com/login');
check('开关未设置 → enabled:false', r, { enabled: false });
check('开关未设置 → 不访问桌面端', nativeCalls.length, 0);

store.autofill = { 'gitlab.com': true };
r = await ask('https://github.com/login');
check('开关在别的域名 → enabled:false', r, { enabled: false });
check('开关在别的域名 → 不访问桌面端', nativeCalls.length, 0);

// ---- 2. 开关开着但库锁定：不填，也不报错给页面 -----------------------------

store.autofill = { 'github.com': true };
scenario = LOCKED;
r = await ask('https://github.com/login');
check('锁定 → 静默不填', r, { enabled: true, ok: false, reason: 'locked' });

// ---- 3. 正常路径 -----------------------------------------------------------

scenario = UNLOCKED;
r = await ask('https://github.com/login');
check('精确唯一 → 填入', r, { enabled: true, ok: true, username: 'octocat', password: 'hunter2' });
check('fill 带的是匹配到的 id', nativeCalls.at(-1).entry_id, 'e1');

// ---- 4. www 与裸域共用同一个开关 -------------------------------------------

store.autofill = { 'github.com': true };
r = await ask('https://www.github.com/login');
check('www.github.com 命中 github.com 的开关', r.ok, true);

store.autofill = { 'github.com': true };
r = await ask('https://GitHub.COM/login');
check('host 大小写不影响命中', r.ok, true);

// ---- 5. 多个精确匹配：不猜 -------------------------------------------------

scenario = {
  ...UNLOCKED,
  match: () => ({
    data: {
      host: 'github.com',
      matches: [
        { id: 'e1', title: 'GitHub 工作', level: 'exact' },
        { id: 'e2', title: 'GitHub 个人', level: 'exact' },
      ],
    },
  }),
};
store.autofill = { 'github.com': true };
r = await ask('https://github.com/login');
check('两条精确 → ambiguous', r, { enabled: true, ok: false, reason: 'ambiguous' });
check('两条精确 → 不调用 fill', nativeCalls.some((c) => c.op === 'fill'), false);

// ---- 6. 只有子域匹配：不填 -------------------------------------------------

scenario = {
  ...UNLOCKED,
  match: () => ({ data: { host: 'github.com', matches: [{ id: 'e1', title: 'GitHub', level: 'sibling' }] } }),
};
r = await ask('https://github.com/login');
check('只有 sibling → none', r, { enabled: true, ok: false, reason: 'none' });

// ---- 7. 桥不可用：不填，理由回传给内容脚本（页面看不到） -------------------

scenario = {};
r = await ask('https://github.com/login');
check('桥不可用 → 带错误码返回', r.reason, 'unexpected_op');

// ---- 8. 非法 url -----------------------------------------------------------

scenario = UNLOCKED;
store.autofill = { 'github.com': true };
r = await ask('not a url');
check('非法 url → enabled:false', r, { enabled: false });

console.log(fails === 0 ? '\n全部通过' : `\n${fails} 项失败`);
process.exit(fails === 0 ? 0 : 1);