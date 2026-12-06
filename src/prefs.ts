/**
 * 前端本地偏好。
 *
 * 只放「界面行为」这类不敏感的东西（关闭按钮怎么处理之类），不放任何保险库数据——
 * localStorage 是明文文件，密码管理器不该把任何秘密写进去。
 */

/** 关闭窗口时收进托盘（'1'）还是直接退出（'0'）。Rust 侧默认收起。 */
const CLOSE_TO_TRAY_KEY = 'vaultine.close-to-tray'

export function readCloseToTray(): boolean {
  return localStorage.getItem(CLOSE_TO_TRAY_KEY) !== '0'
}

export function writeCloseToTray(enabled: boolean): void {
  try {
    localStorage.setItem(CLOSE_TO_TRAY_KEY, enabled ? '1' : '0')
  } catch {
    /* 隐私模式或配额满时放弃持久化，本次会话仍然生效 */
  }
}