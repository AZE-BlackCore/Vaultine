// Service worker：替 popup 转发可能超时的请求，并为内容脚本处理自动填充。
//
// 这里不发凭据给页面，只发给扩展自己的内容脚本；密码从 native host 出来到进 DOM 之间
// 只经过两次扩展内部消息，不写 storage、不落日志。

import { request, normalizeHost } from './bridge.js';

async function readAutofillMap() {
  const got = await chrome.storage.local.get('autofill');
  return got.autofill || {};
}

/**
 * 自动填充：只有「用户在这个站点开了开关 + 保险库已解锁 + 精确匹配且唯一」三件事同时成立才给凭据。
 *
 * 返回 `{enabled:false}` 时内容脚本什么都不会做——这是绝大多数页面上的情况。
 */
async function autofill(url) {
  const host = normalizeHost(url);
  if (!host) return { enabled: false };

  const map = await readAutofillMap();
  if (!map[host]) return { enabled: false };

  const st = await request({ op: 'status' });
  if (!st.ok) return { enabled: true, ok: false, reason: st.error?.code || 'host_unavailable' };
  if (!st.data.unlocked) return { enabled: true, ok: false, reason: 'locked' };

  const m = await request({ op: 'match', url });
  if (!m.ok) return { enabled: true, ok: false, reason: m.error?.code || 'match_failed' };

  const exact = (m.data.matches || []).filter((x) => x.level === 'exact');
  // 多条精确命中说明同一个 host 存了两个账号，自动选哪个都是猜——交给用户点
  if (exact.length !== 1) {
    return { enabled: true, ok: false, reason: exact.length === 0 ? 'none' : 'ambiguous' };
  }

  const f = await request({ op: 'fill', url, entry_id: exact[0].id });
  if (!f.ok) return { enabled: true, ok: false, reason: f.error?.code || 'fill_failed' };

  return { enabled: true, ok: true, username: f.data.username, password: f.data.password };
}

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === 'vaultine.request') {
    request(msg.op).then(sendResponse);
    return true;
  }
  if (msg?.type === 'vaultine.autofill') {
    autofill(msg.url).then(sendResponse, () => sendResponse({ enabled: false }));
    return true;
  }
  return false;
});