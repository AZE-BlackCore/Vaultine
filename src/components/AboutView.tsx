import { copyToClipboard } from '../format'
import { APP_BUILD, APP_NAME, APP_VERSION, appBlurb, appTagline } from '../version'
import type { VaultMeta, VaultStatus } from '../types'
import { t } from '../i18n'

interface Props {
  status: VaultStatus | null
  meta: VaultMeta | null
  desktop: boolean
  onToast: (msg: string) => void
}

/** 保险库格式版本：头部里的 version 字段，跟 App 版本不是一回事 */
function vaultFormat(meta: VaultMeta | null): string {
  return meta ? `v${meta.version}` : t("解锁后显示")
}

function kdfLine(meta: VaultMeta | null): string {
  if (!meta) return t("解锁后显示")
  const memory = Math.round(meta.kdf.m_cost / 1024)
  return t("Argon2id · {0} MiB · {1} 轮 · {2}p", [memory, meta.kdf.t_cost, meta.kdf.p])
}

export default function AboutView({ status, meta, desktop, onToast }: Props) {
  const path = meta?.path ?? status?.path ?? t("演示模式 · 未连接桌面端")
  const kdf = kdfLine(meta)

  const copyVersion = async () => {
    const lines = [
      `${APP_NAME} ${APP_VERSION}`,
      t("构建日期：{0}", [APP_BUILD]),
      t("运行形态：{0}", [desktop ? t("Windows 桌面端（Tauri + WebView2）") : t("浏览器演示模式")]),
      t("保险库格式：{0}", [vaultFormat(meta)]),
      t("KDF：") + kdf,
    ]
    const ok = await copyToClipboard(lines.join('\n'))
    onToast(ok ? t("版本信息已复制") : t("复制失败，请手动选择文本"))
  }

  return (
    <div className="view show about-page">
      <div className="about-hero">
        <div className="about-hero-logo">
          <svg width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M12 2 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6l-8-4z" />
            <circle cx="12" cy="11" r="2.2" />
            <path d="M12 13.2V16" />
          </svg>
        </div>

        <div className="about-hero-main">
          <span className="about-kicker">{t("关于客户端")}</span>
          <h1>{APP_NAME}</h1>
          <p className="about-sub">{appTagline()} · Windows 10 / 11 x64</p>
        </div>

        <div className="about-version-pill">
          <b>v{APP_VERSION}</b>
          <span>{t("构建于")}{APP_BUILD}</span>
        </div>
      </div>

      <p className="about-lead">{appBlurb()}</p>

      <div className="about-grid">
        <section className="about-card">
          <div className="about-card-ico">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
              <path d="M14 3v6h6M9 13h6M9 17h4" />
            </svg>
          </div>
          <h3>{t("一个文件，就是全部")}</h3>
          <p>{t("保险库本体是磁盘上的")}<code>personal.vault</code>{t("，头部带着 KDF 参数与 salt。备份就是复制这一个文件，换机器只要记得主密码。")}</p>
        </section>

        <section className="about-card">
          <div className="about-card-ico">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <rect x="4" y="10" width="16" height="10" rx="2.5" />
              <path d="M8 10V7a4 4 0 0 1 8 0v3" />
            </svg>
          </div>
          <h3>{t("密钥只在端侧")}</h3>
          <p>{t("主密码经 Argon2id 在本机派生解锁密钥，条目用 ChaCha20-Poly1305 加密。没有账号体系，也没有云端数据库。")}</p>
        </section>

        <section className="about-card">
          <div className="about-card-ico">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 12a9 9 0 0 1-15.4 6.3M3 12a9 9 0 0 1 15.4-6.3" />
              <path d="M21 4v5h-5M3 20v-5h5" />
            </svg>
          </div>
          <h3>{t("插件只做搬运")}</h3>
          <p>{t("浏览器扩展自己不存凭据：只有你点了填充、域名匹配、保险库已解锁三个条件同时成立，密码才从桌面端出来。")}</p>
        </section>

        <section className="about-card">
          <div className="about-card-ico">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M3 12h4l2 6 4-14 2 8h6" />
            </svg>
          </div>
          <h3>{t("日常功能都在本地")}</h3>
          <p>{t("条目管理、密码生成、TOTP 两步验证、密码健康检测、改密历史与 WebDAV 加密文件同步，构成一套完整的日常使用闭环。")}</p>
        </section>
      </div>

      <section className="about-panel">
        <div className="about-panel-head">
          <div>
            <h2>{t("版本与运行信息")}</h2>
            <p>{t("界面里的版本号在构建时从 package.json 注入，与发行包同源。")}</p>
          </div>
          <button className="about-copy" type="button" onClick={() => void copyVersion()}>
            {t("复制版本信息")}</button>
        </div>

        <dl className="about-rows">
          <div className="about-row">
            <dt>{t("客户端版本")}</dt>
            <dd>v{APP_VERSION}</dd>
          </div>
          <div className="about-row">
            <dt>{t("构建日期")}</dt>
            <dd>{APP_BUILD}</dd>
          </div>
          <div className="about-row">
            <dt>{t("运行形态")}</dt>
            <dd>{desktop ? t("Windows 桌面端 · Tauri + WebView2") : t("浏览器演示模式 · 内存 mock")}</dd>
          </div>
          <div className="about-row">
            <dt>{t("保险库格式")}</dt>
            <dd>{vaultFormat(meta)}</dd>
          </div>
          <div className="about-row">
            <dt>{t("密钥派生")}</dt>
            <dd>{kdf}</dd>
          </div>
          <div className="about-row">
            <dt>{t("数据文件")}</dt>
            <dd className="about-path">{path}</dd>
          </div>
        </dl>
      </section>

      <p className="about-foot">
        {t("主密码忘记无法恢复，也没有后门；请把")}<code>personal.vault</code> {t("和主密码分开备份。 当前安装包与 exe 没有数字签名，下载后请核对发行页的 SHA-256。")}</p>
    </div>
  )
}
