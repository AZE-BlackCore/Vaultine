/**
 * 前端本地偏好。
 *
 * 只放「界面行为」这类不敏感的东西（关闭按钮怎么处理之类），不放任何保险库数据——
 * localStorage 是明文文件，密码管理器不该把任何秘密写进去。
 */

/** 关闭窗口时收进托盘（'1'）还是直接退出（'0'）。Rust 侧默认收起。 */
const CLOSE_TO_TRAY_KEY = 'vaultine.close-to-tray'

/** 同一页面里改设置不会触发 storage 事件，用自定义事件通知顶栏按钮改提示文案。 */
export const CLOSE_TO_TRAY_EVENT = 'vaultine:close-to-tray'

export function readCloseToTray(): boolean {
  return localStorage.getItem(CLOSE_TO_TRAY_KEY) !== '0'
}

export function writeCloseToTray(enabled: boolean): void {
  try {
    localStorage.setItem(CLOSE_TO_TRAY_KEY, enabled ? '1' : '0')
  } catch {
    /* 隐私模式或配额满时放弃持久化，本次会话仍然生效 */
  }
  window.dispatchEvent(new Event(CLOSE_TO_TRAY_EVENT))
}

/**
 * 全局唤出热键。存字符串而不是键码：用户看到什么、存的就是什么，
 * 换机器/换键位布局时不会出现「存的 0x4B 按下去却是别的字」。
 */
const HOTKEY_KEY = 'vaultine.hotkey'

/** 与 Rust 侧 `system_events::DEFAULT_HOTKEY` 保持一致（Ctrl+Shift+Space 实测在本机已被占用） */
export const DEFAULT_HOTKEY = 'Ctrl+Alt+V'

export function readHotkey(): string {
  const v = localStorage.getItem(HOTKEY_KEY)
  return v && v.trim() ? v.trim() : DEFAULT_HOTKEY
}

export function writeHotkey(spec: string): void {
  try {
    localStorage.setItem(HOTKEY_KEY, spec.trim())
  } catch {
    /* 存不下就只在本次会话生效 */
  }
}

/**
 * 每个浏览器填过的扩展 ID。
 *
 * 扩展 ID 不是秘密（它由路径/公钥算出来，浏览器卡片上就写着），存这里只是免得用户
 * 每次开设置都重抄一遍。真正的放行名单以 manifest 为准，这里只用于回填输入框。
 * 三个浏览器装同一份扩展目录时 ID 相同，所以按浏览器分开记，用户想填不同 ID 也不用改结构。
 */
export type HostIds = { Chrome: string; Edge: string; Chromium: string }

const HOST_IDS_KEY = 'vaultine.native-host-ids'
const EMPTY_IDS: HostIds = { Chrome: '', Edge: '', Chromium: '' }

export function readHostIds(): HostIds {
  try {
    const raw = localStorage.getItem(HOST_IDS_KEY)
    if (!raw) return { ...EMPTY_IDS }
    const parsed = JSON.parse(raw) as Partial<HostIds>
    return {
      Chrome: String(parsed.Chrome ?? ''),
      Edge: String(parsed.Edge ?? ''),
      Chromium: String(parsed.Chromium ?? ''),
    }
  } catch {
    return { ...EMPTY_IDS }
  }
}

export function writeHostIds(ids: HostIds): void {
  try {
    localStorage.setItem(HOST_IDS_KEY, JSON.stringify(ids))
  } catch {
    /* 同上：存不下就只在本次会话里有效 */
  }
}