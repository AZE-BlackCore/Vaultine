import { request, normalizeHost } from './bridge.js';
import { t, translateBackend } from './i18n.js'

const main = document.getElementById('main');
const footer = document.getElementById('footer');
const hostEl = document.getElementById('host');
const dot = document.querySelector('.dot');

// 静态 HTML 里的占位文案在英文环境下也要跟着换
document.getElementById('state').textContent = t('正在连接桌面端…')

let tab = null;
let pageUrl = '';

/* ---------- 渲染工具 ---------- */

function clear(el) {
  while (el.firstChild) el.removeChild(el.firstChild);
}

function el(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  // 一律用 textContent：条目标题来自用户保险库，可能含 < > 之类的字符，
  // 用 innerHTML 就等于把库里的内容当代码执行
  if (text !== undefined) n.textContent = text;
  return n;
}

function state(text) {
  clear(main);
  const p = el('div', 'state', text);
  main.appendChild(p);
  return p;
}

function stateRich(parts) {
  clear(main);
  const p = el('div', 'state');
  for (const [text, bold] of parts) {
    if (bold) {
      const b = el('strong', null, text);
      p.appendChild(b);
    } else {
      p.appendChild(document.createTextNode(text));
    }
  }
  main.appendChild(p);
  return p;
}

function banner(text, kind = 'warn') {
  const b = el('div', `banner ${kind}`, text);
  main.appendChild(b);
  return b;
}

function setDot(kind) {
  dot.className = 'dot' + (kind ? ` ${kind}` : '');
}

function showHost(text) {
  hostEl.textContent = text;
}

/* ---------- 页面里跑的注入函数 ---------- */
/* executeScript 会把它们序列化后注入目标页，所以函数内不能引用外部变量。 */

function fillFields(username, password) {
  const visible = (node) =>
    node.offsetParent !== null && !node.disabled && !node.readOnly && node.type !== 'hidden';

  const passwords = [...document.querySelectorAll('input[type="password"]')].filter(visible);
  if (passwords.length === 0) {
    return { filled: false, reason: 'no_password_field' };
  }

  const pass = passwords[0];
  const scope = pass.form || pass.closest('form') || document;
  const users = [
    ...scope.querySelectorAll(
      'input[type="text"],input[type="email"],input[type="tel"],input:not([type])',
    ),
  ].filter((n) => visible(n) && n !== pass);

  // 受控组件（React / Vue）会忽略直接赋 value，必须走原生 setter 再补发事件
  const nativeSetter = Object.getOwnPropertyDescriptor(
    window.HTMLInputElement.prototype,
    'value',
  ).set;
  const setValue = (node, value) => {
    nativeSetter.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
    node.dispatchEvent(new Event('change', { bubbles: true }));
  };

  if (users.length > 0 && username) setValue(users[0], username);
  setValue(pass, password);
  pass.focus();

  // 只填不提交：登录动作留给用户自己按，避免把密码送到页面能控制的请求里
  return { filled: true, passwordFields: passwords.length, usernameFields: users.length };
}

function collectFields() {
  const visible = (node) =>
    node.offsetParent !== null && !node.disabled && !node.readOnly && node.type !== 'hidden';

  const passwords = [...document.querySelectorAll('input[type="password"]')].filter(visible);
  if (passwords.length === 0) {
    return { hasForm: false };
  }
  const pass = passwords[0];
  const scope = pass.form || pass.closest('form') || document;
  const users = [
    ...scope.querySelectorAll(
      'input[type="text"],input[type="email"],input[type="tel"],input:not([type])',
    ),
  ].filter((n) => visible(n) && n !== pass);

  return {
    hasForm: true,
    username: users.length > 0 ? users[0].value : '',
    password: pass.value,
    passwordFields: passwords.length,
  };
}

async function runInPage(func, args) {
  // Chromium（MV3）：有 chrome.scripting
  if (chrome.scripting?.executeScript) {
    const [res] = await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func,
      args,
    });
    return res?.result;
  }
  // Firefox（MV2）：没有 scripting API，退到 tabs.executeScript 的代码注入。
  // 把函数序列化成源码再调用，参数走 JSON——这些函数都是纯读 DOM，不带闭包状态。
  const code = `(${func.toString()})(${JSON.stringify(args || [])})`;
  const res = await chrome.tabs.executeScript(tab.id, { code });
  return res?.[0];
}

/* ---------- 主流程 ---------- */

function hostOf(url) {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
}

function isWeb(url) {
  return /^https?:\/\//i.test(url || '');
}

async function bootstrap() {
  [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  pageUrl = tab?.url || '';
  showHost(hostOf(pageUrl) || '—');

  if (!isWeb(pageUrl)) {
    setDot('down');
    stateRich([
      [t("这个页面不能填充。"), true],
      [t("只有 http / https 页面才有登录表单，浏览器内部页、扩展页、本地文件都取不到凭据匹配。"), false],
    ]);
    return;
  }

  const st = await request({ op: 'status' });

  if (!st.ok) {
    setDot('down');
    if (st.error?.code === 'host_unavailable') {
      stateRich([[t("连不上桌面端。"), true], [translateBackend(st.error.message), false]]);
    } else {
      stateRich([[t("桌面端返回错误。"), true], [translateBackend(st.error?.message) || t("未知错误"), false]]);
    }
    return;
  }

  if (!st.data.exists) {
    setDot('down');
    stateRich([[t("还没有保险库。"), true], [t("打开 Vaultine 桌面端创建主密码后，这里就能用了。"), false]]);
    return;
  }

  if (!st.data.unlocked) {
    setDot('locked');
    stateRich([
      [t("保险库已锁定。"), true],
      [t("主密码只在桌面端输入。点下面的按钮会唤出 Vaultine 窗口，解锁后回来再点一次扩展图标。"), false],
    ]);
    const btn = el('button', 'primary', t("唤出 Vaultine 解锁"));
    btn.style.marginTop = '10px';
    btn.onclick = async () => {
      btn.disabled = true;
      btn.textContent = t("正在唤起…");
      // 这条请求本身就会让 bridge 尝试拉起桌面端
      await request({ op: 'status' });
      btn.textContent = t("已唤起，解锁后回来");
    };
    main.appendChild(btn);
    renderFooter({ save: false });
    return;
  }

  await showMatches();
}

async function showMatches() {
  const r = await request({ op: 'match', url: pageUrl });

  if (!r.ok) {
    setDot('down');
    stateRich([[t("查询失败。"), true], [translateBackend(r.error?.message) || t("未知错误"), false]]);
    return;
  }

  const { host, insecure, matches } = r.data;
  setDot('');
  showHost(host);

  if (insecure) {
    banner(t("这个页面是 http，没有加密。域名可能被中间人替换，确认地址栏无误再填充。"));
  }

  if (!matches.length) {
    stateRich([
      [t("这个网站还没有存过账号。"), true],
      [t("登录一次后，点下面的按钮把账号存进保险库。"), false],
    ]);
  } else {
    clear(main);
    const list = el('ul');
    for (const m of matches) {
      const li = el('li');

      const info = el('div', 'info');
      info.appendChild(el('div', 'title', m.title));
      info.appendChild(el('div', 'sub', m.username || t("（无账号）")));
      li.appendChild(info);

      if (m.level === 'sibling') {
        const tagEl = el('span', 'tag sibling', t("子域"));
        tagEl.title = t("这个条目属于同一主域下的另一个子域，可能不是同一套系统");
        li.appendChild(tagEl);
      }

      const btn = el('button', 'primary small', t("填充"));
      btn.onclick = () => void doFill(m, btn);
      li.appendChild(btn);

      list.appendChild(li);
    }
    main.appendChild(list);

    const sibling = matches.some((m) => m.level === 'sibling');
    if (sibling) {
      main.appendChild(
        el(
          'div',
          'note',
          t("标「子域」的条目不是完全同域名，填充前请确认这确实是你想登录的系统。"),
        ),
      );
    }
  }

  renderFooter();
  await renderAutofillToggle(host);
}

/**
 * 「此站点自动填充」开关。
 *
 * 默认关，而且是按站点开——这是让自动填充能用又不把默认安全性搞坏的唯一折中：
 * 用户在自己天天用的站上少点两下，在陌生站点上仍然只有手动这条路。
 */
async function renderAutofillToggle(host) {
  const key = normalizeHost(host) || host;
  if (!key) return;

  const map = (await chrome.storage.local.get('autofill')).autofill || {};
  let on = Boolean(map[key]);

  const row = el('div', 'toggle-row');
  const label = el('div', 'toggle-label');
  label.appendChild(el('div', 'toggle-title', t("此站点自动填充")));
  const hint = el('div', 'toggle-hint');
  label.appendChild(hint);
  row.appendChild(label);

  const btn = el('button', 'toggle');
  row.appendChild(btn);

  const paint = () => {
    btn.textContent = on ? t("已开启") : t("已关闭");
    btn.className = on ? 'toggle on' : 'toggle';
    hint.textContent = on
      ? t("打开这个域名时会自动填入，不再询问。填完密码就在页面里了。")
      : t("需要点扩展图标手动填充。");
  };
  paint();

  btn.onclick = async () => {
    on = !on;
    const cur = (await chrome.storage.local.get('autofill')).autofill || {};
    if (on) cur[key] = true;
    else delete cur[key];
    await chrome.storage.local.set({ autofill: cur });
    paint();
  };

  main.appendChild(row);
}

async function doFill(hit, btn) {
  btn.disabled = true;
  btn.textContent = t("读取…");

  const r = await request({ op: 'fill', url: pageUrl, entry_id: hit.id });
  if (!r.ok) {
    btn.disabled = false;
    btn.textContent = t("填充");
    flash(translateBackend(r.error?.message) || t("读取失败"));
    return;
  }

  let result;
  try {
    result = await runInPage(fillFields, [r.data.username, r.data.password]);
  } catch (e) {
    btn.disabled = false;
    btn.textContent = t("填充");
    flash(t("这个页面不允许脚本填充：{0}", [e.message]));
    return;
  }

  if (!result?.filled) {
    btn.disabled = false;
    btn.textContent = t("填充");
    flash(
      result?.reason === 'no_password_field'
        ? t("页面上没有找到密码输入框。先点一下「登录」让表单展开，再试。")
        : t("填充失败"),
    );
    return;
  }

  btn.textContent = t("已填充");
  // 填充完关掉 popup，让用户直接看到表单；焦点已落在密码框上
  setTimeout(() => window.close(), 350);
}

/* ---------- 保存新凭据 ---------- */

/**
 * 底部按钮。
 * 锁定时仍然保留「生成密码」：生成不读保险库，也不需要解锁，
 * 而用户最需要它的时刻（在注册页设新密码）恰好可能是离家前锁定之后。
 */
function renderFooter({ save = true } = {}) {
  clear(footer);
  const gen = el('button', null, t("生成密码"));
  gen.onclick = () => void showGenerator();
  footer.appendChild(gen);

  if (!save) return;

  const saveBtn = el('button', null, t("保存此页面的账号"));
  saveBtn.onclick = () => void startSave();
  footer.appendChild(saveBtn);
}

async function startSave() {
  let got;
  try {
    got = await runInPage(collectFields, []);
  } catch (e) {
    stateRich([[t("读不到页面内容。"), true], [e.message, false]]);
    return;
  }

  if (!got?.hasForm) {
    stateRich([
      [t("页面上没有登录表单。"), true],
      [t("先点开登录框、把账号密码输进去，再点这里。"), false],
    ]);
    renderFooter();
    return;
  }

  clear(main);
  const hint = el(
    'div',
    'note',
    t("保存前会先弹到桌面端让你核对域名。密码只写进本地保险库，不经过网络。"),
  );

  const mkField = (labelText, value, type) => {
    const wrap = document.createElement('div');
    wrap.appendChild(el('label', null, labelText));
    const input = document.createElement('input');
    input.type = type;
    input.value = value;
    wrap.appendChild(input);
    return { wrap, input };
  };

  const u = mkField(t("账号"), got.username || '', 'text');
  const p = mkField(t("密码"), got.password || '', 'password');
  main.appendChild(u.wrap);
  main.appendChild(p.wrap);
  main.appendChild(hint);

  const actions = el('div');
  actions.style.display = 'flex';
  actions.style.gap = '8px';
  actions.style.marginTop = '4px';

  const cancel = el('button', 'small', t("取消"));
  cancel.onclick = () => void showMatches();
  const ok = el('button', 'primary small', t("保存"));
  ok.onclick = () => void submitSave(u.input.value.trim(), p.input.value, ok, cancel);
  actions.appendChild(cancel);
  actions.appendChild(ok);
  main.appendChild(actions);
}

async function submitSave(username, password, okBtn, cancelBtn) {
  if (!password) {
    flash(t("密码是空的，没有可保存的内容。"));
    return;
  }
  okBtn.disabled = true;
  cancelBtn.disabled = true;
  okBtn.textContent = t("等待桌面端确认…");

  // 走 background：popup 一关就会被销毁，而这个请求要等用户去桌面端点确认
  const resp = await chrome.runtime.sendMessage({
    type: 'vaultine.request',
    op: { op: 'save', url: pageUrl, username, password },
  });

  okBtn.disabled = false;
  cancelBtn.disabled = false;
  okBtn.textContent = t("保存");

  if (!resp?.ok) {
    const code = resp?.error?.code;
    const msg =
      code === 'cancelled'
        ? t("你在桌面端选择了不保存。")
        : code === 'timeout'
          ? t("桌面端没有等到确认，请重试。")
          : translateBackend(resp?.error?.message) || t("保存失败");
    flash(msg);
    return;
  }

  if (resp.data.updated) {
    stateRich([[t("已更新这条账号的密码。"), true], [t("回到桌面端可以看到新版本的历史记录。"), false]]);
  } else {
    stateRich([[t("已保存到保险库。"), true], [t("下次打开这个网站就能一键填充。"), false]]);
  }
  setTimeout(() => void showMatches(), 1200);
}

function flash(msg) {
  const b = banner(msg);
  setTimeout(() => b.remove(), 3200);
}

/* ---------- 生成密码 ---------- */
/*
 * 随机数在桌面端生成，扩展只负责显示与填入。这不是为了省事：
 * 扩展里跑的是网页同环境能碰到的 JS，自己造随机数既不该相信、也没法和桌面端的生成口径对齐。
 */

const GEN_DEFAULT = { length: 20, upper: true, lower: true, digits: true, symbols: true };

async function loadGenSpec() {
  const got = await chrome.storage.local.get('gen');
  return { ...GEN_DEFAULT, ...(got.gen || {}) };
}

async function saveGenSpec(spec) {
  await chrome.storage.local.set({ gen: spec });
}

/** 填入「新密码」框：优先写空的密码框（注册页通常是「密码 + 确认密码」两个）。 */
function fillGenerated(password) {
  const visible = (node) =>
    node.offsetParent !== null && !node.disabled && !node.readOnly && node.type !== 'hidden';

  const passes = [...document.querySelectorAll('input[type="password"]')].filter(visible);
  if (passes.length === 0) {
    return { filled: 0, reason: 'no_password_field' };
  }

  const nativeSetter = Object.getOwnPropertyDescriptor(
    window.HTMLInputElement.prototype,
    'value',
  ).set;
  const setValue = (node, value) => {
    nativeSetter.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
    node.dispatchEvent(new Event('change', { bubbles: true }));
  };

  // 只写空框：页面上已经有内容的密码框可能是用户正在输入的登录密码，
  // 覆盖掉会让人莫名其妙地登录失败，而这个操作没有撤销。
  const empty = passes.filter((p) => !p.value);
  if (empty.length === 0) {
    return { filled: 0, reason: 'already_filled' };
  }
  for (const p of empty) setValue(p, password);
  empty[0].focus();
  return { filled: empty.length, total: passes.length };
}

async function showGenerator() {
  clear(footer);
  const back = el('button', null, t("返回"));
  // 回到 bootstrap 而不是 showMatches：用户可能是从锁定态点进来的，那时没有匹配结果可回
  back.onclick = () => void bootstrap();
  footer.appendChild(back);

  clear(main);
  const spec = await loadGenSpec();
  let current = '';

  const box = el('div', 'gen');
  const value = el('code', 'gen-value', t("生成中…"));
  box.appendChild(value);

  const meta = el('div', 'gen-meta');
  box.appendChild(meta);

  // 长度与字符集：改完立刻重新生成，少一次点击
  const opts = el('div', 'gen-opts');

  const lenWrap = el('label', 'gen-len');
  lenWrap.appendChild(document.createTextNode(t("长度")));
  const lenInput = document.createElement('input');
  lenInput.type = 'number';
  lenInput.min = '8';
  lenInput.max = '128';
  lenInput.value = String(spec.length);
  lenWrap.appendChild(lenInput);
  opts.appendChild(lenWrap);

  const classes = [
    ['upper', t("大写")],
    ['lower', t("小写")],
    ['digits', t("数字")],
    ['symbols', t("符号")],
  ];
  const boxes = {};
  for (const [key, text] of classes) {
    const lab = el('label', 'gen-check');
    const cb = document.createElement('input');
    cb.type = 'checkbox';
    cb.checked = Boolean(spec[key]);
    lab.appendChild(cb);
    lab.appendChild(document.createTextNode(text));
    opts.appendChild(lab);
    boxes[key] = cb;
  }
  box.appendChild(opts);

  const actions = el('div', 'gen-actions');
  const fillBtn = el('button', 'primary small', t("填入本页"));
  const copyBtn = el('button', 'small', t("复制"));
  const againBtn = el('button', 'small', t("换一个"));
  actions.append(fillBtn, copyBtn, againBtn);
  box.appendChild(actions);

  box.appendChild(
    el('div', 'note', t("密码由桌面端的系统随机源生成，扩展不自己造随机数，也不缓存它。")),
  );
  main.appendChild(box);

  function readSpec() {
    const n = Number.parseInt(lenInput.value, 10);
    return {
      length: Number.isFinite(n) ? n : GEN_DEFAULT.length,
      upper: boxes.upper.checked,
      lower: boxes.lower.checked,
      digits: boxes.digits.checked,
      symbols: boxes.symbols.checked,
    };
  }

  async function regenerate() {
    const s = readSpec();
    value.textContent = t("生成中…");
    meta.textContent = '';
    const r = await request({
      op: 'generate',
      url: pageUrl,
      length: s.length,
      upper: s.upper,
      lower: s.lower,
      digits: s.digits,
      symbols: s.symbols,
    });
    if (!r.ok) {
      value.textContent = t("生成失败");
      meta.textContent = translateBackend(r.error?.message) || t("桌面端没有返回密码");
      current = '';
      return;
    }
    current = r.data.password;
    value.textContent = current;
    // 长度被夹紧时界面要跟着说实话，否则用户看到 200 却只拿到 128 位
    meta.textContent = t("{0} 位 · 约 {1} bit · {2} 种字符", [r.data.length, r.data.bits, r.data.pool]);
    await saveGenSpec(s);
  }

  lenInput.onchange = () => void regenerate();
  for (const cb of Object.values(boxes)) cb.onchange = () => void regenerate();
  againBtn.onclick = () => void regenerate();

  copyBtn.onclick = async () => {
    if (!current) return;
    await navigator.clipboard.writeText(current);
    copyBtn.textContent = t("已复制");
    setTimeout(() => (copyBtn.textContent = t("复制")), 1500);
  };

  fillBtn.onclick = async () => {
    if (!current) {
      flash(t("还没有生成密码。"));
      return;
    }
    fillBtn.disabled = true;
    fillBtn.textContent = t("填入中…");
    let result;
    try {
      result = await runInPage(fillGenerated, [current]);
    } catch (e) {
      fillBtn.disabled = false;
      fillBtn.textContent = t("填入本页");
      flash(t("这个页面不允许脚本填充：{0}", [e.message]));
      return;
    }
    if (!result?.filled) {
      fillBtn.disabled = false;
      fillBtn.textContent = t("填入本页");
      flash(
        result?.reason === 'no_password_field'
          ? t("页面上没有找到密码输入框。先点开注册 / 改密码表单再试。")
          : t("密码框里已经有内容了，没有覆盖。先清空再试。"),
      );
      return;
    }
    fillBtn.textContent = t("已填入 {0} 个框", [result.filled]);
    setTimeout(() => window.close(), 400);
  };

  await regenerate();
}

bootstrap().catch((e) => {
  setDot('down');
  stateRich([[t("扩展出错了。"), true], [String(e?.message || e), false]]);
});