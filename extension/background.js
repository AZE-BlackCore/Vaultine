// Service worker 只做一件事：替 popup 转发可能超时的请求。
//
// 为什么要绕过 popup 直连：保存请求要等用户去桌面端点确认（最多 60 秒），
// 而 popup 一失焦就被销毁，连接会跟着断。放在这里发，popup 关掉也不影响写入。

import { request } from './bridge.js';

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === 'vaultine.request') {
    request(msg.op).then(sendResponse);
    return true; // 告诉 Chrome 会异步返回，别提前关掉通道
  }
  return false;
});