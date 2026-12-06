import { request, normalizeHost } from './bridge.js';

const main = document.getElementById('main');
const footer = document.getElementById('footer');
const hostEl = document.getElementById('host');
const dot = document.querySelector('.dot');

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
  const [res] = await chrome.scripting.executeScript({
    target: { tabId: tab.id },
    func,
    args,
  });
  return res?.result;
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
      ['这个页面不能填充。', true],
      ['只有 http / https 页面才有登录表单，浏览器内部页、扩展页、本地文件都取不到凭据匹配。', false],
    ]);
    return;
  }

  const st = await request({ op: 'status' });

  if (!st.ok) {
    setDot('down');
    if (st.error?.code === 'host_unavailable') {
      stateRich([['连不上桌面端。', true], [st.error.message, false]]);
    } else {
      stateRich([['桌面端返回错误。', true], [st.error?.message || '未知错误', false]]);
    }
    return;
  }

  if (!st.data.exists) {
    setDot('down');
    stateRich([['还没有保险库。', true], ['打开 Vaultine 桌面端创建主密码后，这里就能用了。', false]]);
    return;
  }

  if (!st.data.unlocked) {
    setDot('locked');
    stateRich([
      ['保险库已锁定。', true],
      ['主密码只在桌面端输入。点下面的按钮会唤出 Vaultine 窗口，解锁后回来再点一次扩展图标。', false],
    ]);
    const btn = el('button', 'primary', '唤出 Vaultine 解锁');
    btn.style.marginTop = '10px';
    btn.onclick = async () => {
      btn.disabled = true;
      btn.textContent = '正在唤起…';
      // 这条请求本身就会让 bridge 尝试拉起桌面端
      await request({ op: 'status' });
      btn.textContent = '已唤起，解锁后回来';
    };
    main.appendChild(btn);
    return;
  }

  await showMatches();
}

async function showMatches() {
  const r = await request({ op: 'match', url: pageUrl });

  if (!r.ok) {
    setDot('down');
    stateRich([['查询失败。', true], [r.error?.message || '未知错误', false]]);
    return;
  }

  const { host, insecure, matches } = r.data;
  setDot('');
  showHost(host);

  if (insecure) {
    banner('这个页面是 http，没有加密。域名可能被中间人替换，确认地址栏无误再填充。');
  }

  if (!matches.length) {
    stateRich([
      ['这个网站还没有存过账号。', true],
      ['登录一次后，点下面的按钮把账号存进保险库。', false],
    ]);
  } else {
    clear(main);
    const list = el('ul');
    for (const m of matches) {
      const li = el('li');

      const info = el('div', 'info');
      info.appendChild(el('div', 'title', m.title));
      info.appendChild(el('div', 'sub', m.username || '（无账号）'));
      li.appendChild(info);

      if (m.level === 'sibling') {
        const t = el('span', 'tag sibling', '子域');
        t.title = '这个条目属于同一主域下的另一个子域，可能不是同一套系统';
        li.appendChild(t);
      }

      const btn = el('button', 'primary small', '填充');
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
          '标「子域」的条目不是完全同域名，填充前请确认这确实是你想登录的系统。',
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
  label.appendChild(el('div', 'toggle-title', '此站点自动填充'));
  const hint = el('div', 'toggle-hint');
  label.appendChild(hint);
  row.appendChild(label);

  const btn = el('button', 'toggle');
  row.appendChild(btn);

  const paint = () => {
    btn.textContent = on ? '已开启' : '已关闭';
    btn.className = on ? 'toggle on' : 'toggle';
    hint.textContent = on
      ? '打开这个域名时会自动填入，不再询问。填完密码就在页面里了。'
      : '需要点扩展图标手动填充。';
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
  btn.textContent = '读取…';

  const r = await request({ op: 'fill', url: pageUrl, entry_id: hit.id });
  if (!r.ok) {
    btn.disabled = false;
    btn.textContent = '填充';
    flash(r.error?.message || '读取失败');
    return;
  }

  let result;
  try {
    result = await runInPage(fillFields, [r.data.username, r.data.password]);
  } catch (e) {
    btn.disabled = false;
    btn.textContent = '填充';
    flash(`这个页面不允许脚本填充：${e.message}`);
    return;
  }

  if (!result?.filled) {
    btn.disabled = false;
    btn.textContent = '填充';
    flash(
      result?.reason === 'no_password_field'
        ? '页面上没有找到密码输入框。先点一下「登录」让表单展开，再试。'
        : '填充失败',
    );
    return;
  }

  btn.textContent = '已填充';
  // 填充完关掉 popup，让用户直接看到表单；焦点已落在密码框上
  setTimeout(() => window.close(), 350);
}

/* ---------- 保存新凭据 ---------- */

function renderFooter() {
  clear(footer);
  const save = el('button', null, '保存此页面的账号');
  save.onclick = () => void startSave();
  footer.appendChild(save);
}

async function startSave() {
  let got;
  try {
    got = await runInPage(collectFields, []);
  } catch (e) {
    stateRich([['读不到页面内容。', true], [e.message, false]]);
    return;
  }

  if (!got?.hasForm) {
    stateRich([
      ['页面上没有登录表单。', true],
      ['先点开登录框、把账号密码输进去，再点这里。', false],
    ]);
    renderFooter();
    return;
  }

  clear(main);
  const hint = el(
    'div',
    'note',
    '保存前会先弹到桌面端让你核对域名。密码只写进本地保险库，不经过网络。',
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

  const u = mkField('账号', got.username || '', 'text');
  const p = mkField('密码', got.password || '', 'password');
  main.appendChild(u.wrap);
  main.appendChild(p.wrap);
  main.appendChild(hint);

  const actions = el('div');
  actions.style.display = 'flex';
  actions.style.gap = '8px';
  actions.style.marginTop = '4px';

  const cancel = el('button', 'small', '取消');
  cancel.onclick = () => void showMatches();
  const ok = el('button', 'primary small', '保存');
  ok.onclick = () => void submitSave(u.input.value.trim(), p.input.value, ok, cancel);
  actions.appendChild(cancel);
  actions.appendChild(ok);
  main.appendChild(actions);
}

async function submitSave(username, password, okBtn, cancelBtn) {
  if (!password) {
    flash('密码是空的，没有可保存的内容。');
    return;
  }
  okBtn.disabled = true;
  cancelBtn.disabled = true;
  okBtn.textContent = '等待桌面端确认…';

  // 走 background：popup 一关就会被销毁，而这个请求要等用户去桌面端点确认
  const resp = await chrome.runtime.sendMessage({
    type: 'vaultine.request',
    op: { op: 'save', url: pageUrl, username, password },
  });

  okBtn.disabled = false;
  cancelBtn.disabled = false;
  okBtn.textContent = '保存';

  if (!resp?.ok) {
    const code = resp?.error?.code;
    const msg =
      code === 'cancelled'
        ? '你在桌面端选择了不保存。'
        : code === 'timeout'
          ? '桌面端没有等到确认，请重试。'
          : resp?.error?.message || '保存失败';
    flash(msg);
    return;
  }

  if (resp.data.updated) {
    stateRich([['已更新这条账号的密码。', true], ['回到桌面端可以看到新版本的历史记录。', false]]);
  } else {
    stateRich([['已保存到保险库。', true], ['下次打开这个网站就能一键填充。', false]]);
  }
  setTimeout(() => void showMatches(), 1200);
}

function flash(msg) {
  const b = banner(msg);
  setTimeout(() => b.remove(), 3200);
}

bootstrap().catch((e) => {
  setDot('down');
  stateRich([['扩展出错了。', true], [String(e?.message || e), false]]);
});