// 常驻内容脚本：页面加载后，如果这个站点被用户设为「自动填充」，就把账号密码填进去。
//
// 这个文件的存在本身就是一次安全取舍，值得写清楚：
//
//   填充 = 把密码写进页面 DOM。页面自己的脚本立刻就能读到 input.value。
//   手动填充只把这件事限制在「用户刚点了某个条目、且在登录页上」；
//   自动填充把这个窗口扩大到「用户打开了这个站点」。
//
// 所以这里做了五件事来收窄它：
//   1. 默认不开。必须用户在这个站点上显式打开开关（存在 chrome.storage，只存域名不存密码）。
//   2. 只填顶层框架（manifest 里 all_frames=false，这里再校验一次 self === top）。
//   3. 只填 exact 匹配且匹配结果唯一——多条命中说明有歧义，交给用户手选。
//   4. 只填页面加载稳定后出现的那个可见密码框，填一次就标记，SPA 重渲染也不再重填。
//   5. 保险库锁定时什么都不做，也不弹任何提示。

(() => {
  // 已经在顶层跑过一次的页面（SPA 内部跳转）不要重复注入逻辑
  if (window.__vaultineContentLoaded) return;
  window.__vaultineContentLoaded = true;

  if (window.self !== window.top) return;

  const FILLED_FLAG = 'vaultineFilled';
  const WATCH_MS = 12000;

  function visible(node) {
    if (!(node instanceof HTMLInputElement)) return false;
    if (node.disabled || node.readOnly || node.type === 'hidden') return false;
    if (node.offsetParent === null) return false;
    const r = node.getBoundingClientRect();
    return r.width > 8 && r.height > 4;
  }

  function passwordFields() {
    return [...document.querySelectorAll('input[type="password"]')].filter(visible);
  }

  /** 用原生 setter 赋值并补发事件：受控组件（React / Vue）会忽略直接赋 value。 */
  function setValue(node, value) {
    const desc = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
    desc.set.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
    node.dispatchEvent(new Event('change', { bubbles: true }));
  }

  function usernameFieldFor(pass) {
    const scope = pass.form || pass.closest('form') || document;
    const candidates = [
      ...scope.querySelectorAll(
        'input[type="text"],input[type="email"],input[type="tel"],input:not([type])',
      ),
    ].filter((n) => visible(n) && n !== pass);
    return candidates[0] || null;
  }

  function applyCredential(pass, username, password) {
    if (pass.dataset[FILLED_FLAG]) return false;
    const user = usernameFieldFor(pass);
    if (user && username && !user.dataset[FILLED_FLAG]) {
      setValue(user, username);
      user.dataset[FILLED_FLAG] = '1';
    }
    setValue(pass, password);
    pass.dataset[FILLED_FLAG] = '1';
    return true;
  }

  async function tryAutofill() {
    const passes = passwordFields();
    if (passes.length === 0) return false;
    if (passes.some((p) => p.dataset[FILLED_FLAG])) return true; // 已经填过

    let resp;
    try {
      resp = await chrome.runtime.sendMessage({
        type: 'vaultine.autofill',
        url: location.href,
      });
    } catch {
      // service worker 出错或扩展被更新，静默放弃——自动填充不该在页面上制造噪音
      return true;
    }

    if (!resp?.enabled || !resp.ok) return true;
    return applyCredential(passes[0], resp.username, resp.password);
  }

  /** 表单可能是 SPA 后渲染出来的，所以观察一段时间；一旦填成功就停。 */
  function watch() {
    let stopped = false;
    let timer = 0;

    const stop = () => {
      stopped = true;
      window.clearTimeout(timer);
      observer.disconnect();
    };

    const observer = new MutationObserver(() => {
      if (stopped) return;
      void tryAutofill().then((done) => {
        if (done) stop();
      });
    });

    void tryAutofill().then((done) => {
      if (done) {
        stop();
        return;
      }
      observer.observe(document.documentElement, { childList: true, subtree: true });
      timer = window.setTimeout(stop, WATCH_MS);
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', watch, { once: true });
  } else {
    watch();
  }
})();