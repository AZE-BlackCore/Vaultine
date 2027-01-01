// 浏览器扩展的双语支持（简体中文 / English）。
//
// 与桌面端同一套做法：中文原文既是文案也是字典键，英文查 EN 表；
// 语言跟随浏览器界面语言（chrome.i18n.getUILanguage()），以 zh 开头用中文，其余用英文。
// 没收录英文的键退回中文原文，不抛错。

const EN = {
  "{0} 位 · 约 {1} bit · {2} 种字符": "{0} chars · about {1} bits · {2} characters",
  "下次打开这个网站就能一键填充。": "Next time you open this site, one click fills it.",
  "主密码只在桌面端输入。点下面的按钮会唤出 Vaultine 窗口，解锁后回来再点一次扩展图标。": "Your master password is only typed in the desktop app. The button below brings Vaultine to the front; unlock it, then click the extension icon again.",
  "你在桌面端选择了不保存。": "You chose not to save in the desktop app.",
  "保存": "Save",
  "保存前会先弹到桌面端让你核对域名。密码只写进本地保险库，不经过网络。": "The desktop app will ask you to confirm the domain first. The password is only written to the local vault and never sent over the network.",
  "保存失败": "Save failed",
  "保存此页面的账号": "Save this site's account",
  "保险库已锁定。": "Vault is locked.",
  "先点开登录框、把账号密码输进去，再点这里。": "Open the login form and type your username and password, then click here.",
  "取消": "Cancel",
  "只有 http / https 页面才有登录表单，浏览器内部页、扩展页、本地文件都取不到凭据匹配。": "Only http / https pages have login forms; browser pages, extension pages and local files cannot be matched.",
  "唤出 Vaultine 解锁": "Bring up Vaultine to unlock",
  "回到桌面端可以看到新版本的历史记录。": "The new version appears in the desktop app's version history.",
  "填充": "Fill",
  "填充失败": "Fill failed",
  "填入中…": "Filling…",
  "填入本页": "Fill this page",
  "复制": "Copy",
  "大写": "Uppercase",
  "子域": "Subdomain",
  "密码": "Password",
  "密码是空的，没有可保存的内容。": "The password is empty; nothing to save.",
  "密码框里已经有内容了，没有覆盖。先清空再试。": "The password field already has content and was not overwritten. Clear it and try again.",
  "密码由桌面端的系统随机源生成，扩展不自己造随机数，也不缓存它。": "Passwords come from the desktop app's OS random source; the extension never makes up random numbers or caches them.",
  "小写": "Lowercase",
  "已保存到保险库。": "Saved to the vault.",
  "已关闭": "Off",
  "已唤起，解锁后回来": "Shown — unlock, then come back",
  "已填充": "Filled",
  "已填入 {0} 个框": "Filled {0} fields",
  "已复制": "Copied",
  "已开启": "On",
  "已更新这条账号的密码。": "Password updated for this account.",
  "打开 Vaultine 桌面端创建主密码后，这里就能用了。": "Open the Vaultine desktop app, set a master password, and you're ready.",
  "打开这个域名时会自动填入，不再询问。填完密码就在页面里了。": "Opening this domain fills it automatically without asking. Once filled, the password is in the page.",
  "扩展出错了。": "Extension error.",
  "换一个": "Regenerate",
  "数字": "Digits",
  "未知错误": "Unknown error",
  "查询失败。": "Lookup failed.",
  "标「子域」的条目不是完全同域名，填充前请确认这确实是你想登录的系统。": "Entries marked Subdomain are not an exact host match; confirm it is the system you mean before filling.",
  "桌面端没有等到确认，请重试。": "The desktop app did not get a confirmation; try again.",
  "桌面端没有返回密码": "The desktop app returned no password",
  "桌面端返回错误。": "The desktop app returned an error.",
  "正在唤起…": "Bringing it up…",
  "此站点自动填充": "Autofill on this site",
  "生成中…": "Generating…",
  "生成失败": "Generation failed",
  "生成密码": "Generate password",
  "登录一次后，点下面的按钮把账号存进保险库。": "Log in once, then use the button below to save the account to your vault.",
  "符号": "Symbols",
  "等待桌面端确认…": "Waiting for confirmation…",
  "读不到页面内容。": "Could not read the page.",
  "读取…": "Load…",
  "读取失败": "Load failed",
  "账号": "Username",
  "返回": "Back",
  "还没有保险库。": "No vault yet.",
  "还没有生成密码。": "No password generated yet.",
  "这个条目属于同一主域下的另一个子域，可能不是同一套系统": "This entry belongs to another subdomain of the same site and may be a different system",
  "这个网站还没有存过账号。": "No saved account for this site yet.",
  "这个页面不允许脚本填充：{0}": "This page does not allow scripted filling: {0}",
  "这个页面不能填充。": "This page cannot be filled.",
  "这个页面是 http，没有加密。域名可能被中间人替换，确认地址栏无误再填充。": "This page is plain http and unencrypted. The domain could be spoofed by a man-in-the-middle; check the address bar before filling.",
  "连不上桌面端。": "Cannot reach the desktop app.",
  "连不上桌面端（{0}）。请确认 Vaultine 桌面端已安装并运行，再在桌面端「安全设置 → 浏览器插件」填入本扩展 ID 并点「注册到浏览器」，然后重启浏览器。": "Cannot reach the desktop app ({0}). Make sure Vaultine is installed and running, then enter this extension's ID in the desktop app under Security settings → Browser extension, click Register with browsers, and restart the browser.",
  "长度": "Length",
  "需要点扩展图标手动填充。": "Click the extension icon to fill manually.",
  "页面上没有找到密码输入框。先点一下「登录」让表单展开，再试。": "No password field found on the page. Click Sign in to open the form, then try again.",
  "页面上没有找到密码输入框。先点开注册 / 改密码表单再试。": "No password field found on the page. Open the sign-up / change-password form and try again.",
  "页面上没有登录表单。": "No login form on this page.",
  "（无账号）": "(no username)",
  "正在连接桌面端…": "Connecting to the desktop app…",
  "消息过长": "Message too long",
}

function detectLang() {
  try {
    const ui =
      (typeof chrome !== 'undefined' && chrome.i18n && chrome.i18n.getUILanguage && chrome.i18n.getUILanguage()) ||
      (typeof navigator !== 'undefined' && navigator.language) ||
      ''
    return ui.toLowerCase().startsWith('zh') ? 'zh' : 'en'
  } catch {
    return 'zh'
  }
}

const LANG = detectLang()

/** 同桌面端 i18n 的 t()：`{0}` / `{1}` 占位由 vars 数组替换。 */
export function t(zh, vars) {
  let s = LANG === 'en' ? EN[zh] ?? zh : zh
  if (vars && vars.length) {
    s = s.replace(/\{(\d+)\}/g, (m, i) => (Number(i) < vars.length ? String(vars[Number(i)]) : m))
  }
  return s
}

// 桌面端 / 桥接层返回的中文错误消息（原样来自 Rust），英文模式下按翻译表转成英文。
const ERR_EN = {
  "凭据不匹配，请重启桌面端后重试": "Credentials do not match; restart the desktop app and try again",
  "状态锁失效": "State lock failed",
  "保险库尚未加载": "Vault is not loaded",
  "保险库已锁定，请在 Vaultine 桌面端解锁": "Vault is locked; unlock it in the Vaultine desktop app",
  "保险库已锁定": "Vault is locked",
  "只支持 http / https 页面": "Only http / https pages are supported",
  "该站点请求过于频繁，请稍后再试": "Too many requests for this site; try again later",
  "条目不存在": "Entry does not exist",
  "该条目不属于当前网站，已拒绝填充": "This entry does not belong to the current site; filling was refused",
  "该条目不属于当前网站": "This entry does not belong to the current site",
  "该条目没有配置验证码": "This entry has no authenticator configured",
  "生成过于频繁，请稍后再试": "Too many generation requests; try again later",
  "密码为空，未提交保存": "Password is empty; nothing was saved",
  "已有一个保存请求正在桌面端等待确认": "A save request is already waiting for confirmation in the desktop app",
  "桌面端窗口不可用，无法确认保存": "Desktop window unavailable; cannot confirm the save",
  "等待确认失败": "Failed to wait for confirmation",
  "用户取消了保存": "You cancelled the save",
  "等待确认超时，请重新在浏览器里点保存": "Timed out waiting for confirmation; click Save in the browser again",
  "桌面端未运行，请先启动 Vaultine": "The desktop app is not running; start Vaultine first",
  "桌面端没有响应": "The desktop app did not respond",
  "连接超时": "Connection timed out",
  "正在连接桌面端…": "Connecting to the desktop app…",
}

const ERR_RULES = [
  [/^请求无法解析：([\s\S]+)$/, (p1) => `Request could not be parsed: ${p1}`],
  [/^请求格式错误：([\s\S]+)$/, (p1) => `Invalid request format: ${p1}`],
  [/^无法连接桌面端（([\s\S]+)）。请确认 Vaultine 已启动。$/, (p1) => `Cannot connect to the desktop app (${p1}). Make sure Vaultine is running.`],
  [/^写入桌面端失败：([\s\S]+)$/, (p1) => `Failed to write to the desktop app: ${p1}`],
  [/^桌面端回包无法解析：([\s\S]+)$/, (p1) => `Cannot parse the desktop app response: ${p1}`],
  [/^读取桌面端响应失败：([\s\S]+)$/, (p1) => `Failed to read the desktop app response: ${p1}`],
  [/^消息长度 (\d+) 超过上限 (\d+)$/, (a, b) => `Message length ${a} exceeds the limit ${b}`],
]

/** 把桌面端返回的中文错误翻译为当前语言；未命中或中文模式原样返回。 */
export function translateBackend(msg) {
  if (!msg || LANG !== "en") return msg
  const exact = ERR_EN[msg]
  if (exact) return exact
  for (const [re, fn] of ERR_RULES) {
    const m = msg.match(re)
    if (m) return fn(...m.slice(1))
  }
  return msg
}
