import { t } from './i18n.js'
// 扩展与桌面端之间唯一的通道。
//
// 这里刻意不做任何凭据缓存：每次请求都现问 bridge，bridge 再问主进程。
// 扩展自己成为「密码副本」是最容易被利用的失陷点——被 XSS 或恶意更新拿到的会是一整库，
// 而现在的模型里，最多只能拿到用户此刻主动要的那一条（还要通过 origin 校验）。

const HOST = 'io.vaultine.bridge';

/**
 * 发一条请求给 native host。
 * 用 sendNativeMessage 而不是 connectNative：service worker 随时会被回收，
 * 长连接反而要自己管重连；这里的量级（一次点击一条消息）付出 ~100ms 启动开销不值得优化。
 */
function callNative(req) {
  return new Promise((resolve) => {
    chrome.runtime.sendNativeMessage(HOST, req, (resp) => {
      const err = chrome.runtime.lastError;
      if (err) {
        resolve({
          ok: false,
          id: req.id,
          error: {
            code: 'host_unavailable',
            message: t("连不上桌面端（{0}）。请确认 Vaultine 桌面端已安装并运行，再在桌面端「安全设置 → 浏览器插件」填入本扩展 ID 并点「注册到浏览器」，然后重启浏览器。", [err.message]),
          },
        });
        return;
      }
      resolve(resp);
    });
  });
}

let seq = 0;
function nextId() {
  seq += 1;
  return `${Date.now()}-${seq}`;
}

/** 补齐请求 id 后转到 host。 */
export function request(op) {
  return callNative({ id: nextId(), ...op });
}

/**
 * 与桌面端一致的 host 规范化：小写、去 www。
 * 自动填充的开关按这个键存——和 bridge 返回的 `host` 保持同一套规则，
 * 否则 `www.example.com` 开的开关在 `example.com` 上不生效。
 */
export function normalizeHost(url) {
  try {
    return new URL(url).host.toLowerCase().replace(/^www\./, '');
  } catch {
    return '';
  }
}