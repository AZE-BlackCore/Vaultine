import { useEffect, useState } from 'react'
import { t } from '../i18n'

export interface BridgeSaveRequest {
  rid: string
  host: string
  url: string
  username: string
  title: string
  existing_id?: string | null
  existing_title?: string | null
}

interface Props {
  request: BridgeSaveRequest | null
  onDecide: (accept: boolean) => Promise<void>
}

/**
 * 浏览器插件请求保存新凭据时的确认框。
 *
 * 这个框存在的唯一理由是「让用户核对域名」。密码是用户自己在网页里输的，
 * 但页面也可能是钓鱼站——所以这里把真实域名放大显示，并把「新建 / 更新」说清楚，
 * 用户看一眼就知道这条记录该不该进库。
 */
export default function BridgeSaveModal({ request, onDecide }: Props) {
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (request) setBusy(false)
  }, [request])

  if (!request) return null

  const insecure = request.url.startsWith('http://')
  const isUpdate = Boolean(request.existing_id)

  const decide = async (accept: boolean) => {
    setBusy(true)
    try {
      await onDecide(accept)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="modal show">
      <div className="modal-card" style={{ maxWidth: 460 }}>
        <div className="modal-head">
          <h3>{t("浏览器要保存一条凭据")}</h3>
        </div>

        <div className="set-block">
          <div className="set-label">
            <span>{t("来源网站")}</span>
            <span className="set-rev">{insecure ? t("未加密") : 'HTTPS'}</span>
          </div>
          <div className="bridge-host">{request.host}</div>
          <p className="set-hint" style={{ wordBreak: 'break-all' }}>{request.url}</p>

          <div className="set-row" style={{ marginTop: 12 }}>
            <span className="k">{t("账号")}</span>
            <span className="v" style={{ wordBreak: 'break-all' }}>{request.username || t("（空）")}</span>
          </div>
          <div className="set-row">
            <span className="k">{t("存为")}</span>
            <span className="v">{request.title}</span>
          </div>
          <div className="set-row">
            <span className="k">{t("动作")}</span>
            <span className="v">
              {isUpdate ? t("更新已有条目「{0}」的密码", [request.existing_title ?? '']) : t("新建条目")}
            </span>
          </div>

          {insecure && (
            <p className="set-warn">
              {t("这个页面用的是")}<code>http</code>{t("，没有加密。域名可能被中间人替换， 保存前请确认地址栏里的域名确实是你想登录的那个。")}</p>
          )}

          <p className="set-hint" style={{ marginTop: 12 }}>
            {t("密码以你刚才在网页里输入的为准，只会写入本地保险库，不经过网络。")}</p>

          <div className="set-actions">
            <button className="ghost-btn" style={{ flex: 1 }} disabled={busy} onClick={() => void decide(false)}>
              {t("不保存")}</button>
            <button className="lock-btn" style={{ flex: 1, marginTop: 0 }} disabled={busy} onClick={() => void decide(true)}>
              {busy ? t("正在写入…") : isUpdate ? t("更新密码") : t("保存到保险库")}
            </button>
          </div>
        </div>
      </div>
    </div>
  )
}