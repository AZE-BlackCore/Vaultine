/** 版本号构建时从 package.json 注入，保证界面数字与打包产物同源 */
export const APP_VERSION: string = __APP_VERSION__

/** 构建日期（YYYY-MM-DD），由 vite.config.ts 在打包那一刻写入 */
export const APP_BUILD: string = __APP_BUILD__

export const APP_NAME = 'Vaultine'

export function appTagline(): string {
  return t('本地优先的密码管理器')
}

import { t } from './i18n'

/** 界面上重复出现的一句话定位，改这里一处即可 */
export function appBlurb(): string {
  return t(
    '整个保险库就是磁盘上的一个加密文件：主密码在本机经 Argon2id 派生解锁密钥，条目用 ChaCha20-Poly1305 加密。没有账号体系，也没有云端数据库，同步只是整份密文在设备之间对传。',
  )
}