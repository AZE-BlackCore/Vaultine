import { useCallback, useEffect, useState } from 'react'
import { api } from '../api'
import { relTime } from '../format'
import type { GitCommitInfo, GitSyncOutcome, GitSyncStatus } from '../types'
import { t } from '../i18n'

interface Props {
  onToast: (msg: string) => void
}

type Busy = null | 'test' | 'save' | 'sync' | 'disconnect' | 'history' | 'restore'

const emptyForm = {
  repo_url: '',
  branch: 'main',
  remote_path: 'vault/personal.vault',
  token: '',
}

function sizeText(n: number): string {
  if (n >= 1024 * 1024) return `${(n / 1024 / 1024).toFixed(2)} MB`
  if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`
  return `${n} B`
}

/**
 * Git 仓库同步面板（GitCode / GitHub 私有仓库）。
 *
 * 把加密 `.vault` 作为一个文件提交进仓库：提交历史就是版本历史，可以列出并恢复到旧版。
 * 手动上传 / 恢复时还会在仓库根目录维护脱敏后的 `README.md` 与 `CHANGELOG.md`（更新记录）。
 * 令牌只保存在 Rust 侧的 DPAPI 里，这里只知道「有没有保存」。
 */
function providerOf(url: string): 'github' | 'gitcode' {
  const host = url
    .trim()
    .replace(/^https?:\/\//i, '')
    .split(/[/:]/)[0]
    .toLowerCase()
  return host === 'github.com' || host.endsWith('.github.com') ? 'github' : 'gitcode'
}

export default function GitSyncView({ onToast }: Props) {
  const [status, setStatus] = useState<GitSyncStatus | null>(null)
  const [editing, setEditing] = useState(false)
  const [form, setForm] = useState(emptyForm)
  const [busy, setBusy] = useState<Busy>(null)
  const [err, setErr] = useState('')
  const [outcome, setOutcome] = useState<GitSyncOutcome | null>(null)
  const [history, setHistory] = useState<GitCommitInfo[]>([])
  const [historyLoaded, setHistoryLoaded] = useState(false)
  const [confirmRestore, setConfirmRestore] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      setStatus(await api.gitSyncStatus())
    } catch (e) {
      setErr(String(e))
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  const startEdit = () => {
    if (!status) return
    setForm({
      repo_url: status.repo_url,
      branch: status.branch || 'main',
      remote_path: status.remote_path || 'vault/personal.vault',
      token: '',
    })
    setEditing(true)
    setErr('')
  }

  const payload = (token: string | null) => ({
    enabled: true,
    repo_url: form.repo_url.trim(),
    branch: form.branch.trim() || 'main',
    remote_path: form.remote_path.trim() || 'vault/personal.vault',
    token,
  })

  const onTest = async () => {
    setBusy('test')
    setErr('')
    try {
      const msg = await api.gitSyncTest(payload(form.token ? form.token : null))
      onToast(msg)
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const onSave = async () => {
    setBusy('save')
    setErr('')
    try {
      const s = await api.gitSyncSaveConfig(payload(form.token ? form.token : null))
      setStatus(s)
      setEditing(false)
      // 换了仓库 / 分支，旧的历史列表不再作数
      setHistory([])
      setHistoryLoaded(false)
      onToast(t("Git 同步配置已保存"))
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const loadHistory = useCallback(async (silent = false) => {
    setBusy('history')
    if (!silent) setErr('')
    try {
      const list = await api.gitSyncHistory(20)
      setHistory(list)
      setHistoryLoaded(true)
    } catch (e) {
      if (!silent) setErr(String(e))
    } finally {
      setBusy(null)
    }
  }, [])

  const runSync = async (direction: 'auto' | 'upload' | 'download') => {
    setBusy('sync')
    setErr('')
    try {
      const o = await api.gitSyncNow(direction)
      setOutcome(o)
      await load()
      if (o.action === 'uploaded') onToast(t("已上传到仓库，生成新版本"))
      else if (o.action === 'downloaded') onToast(t("已从仓库下载，旧库留在历史版本"))
      else if (o.action === 'up_to_date') onToast(t("两边一致，无需同步"))
      if (o.action !== 'conflict') {
        void loadHistory(true)
      }
    } catch (e) {
      setErr(String(e))
      await load()
    } finally {
      setBusy(null)
    }
  }

  const onDisconnect = async () => {
    setBusy('disconnect')
    setErr('')
    try {
      const s = await api.gitSyncDisconnect()
      setStatus(s)
      setEditing(false)
      setOutcome(null)
      setHistory([])
      setHistoryLoaded(false)
      setConfirmRestore(null)
      setForm(emptyForm)
      onToast(t("已断开 Git 同步，本机配置与镜像已清除，远端仓库保持原样"))
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const onRestore = async (commit: string) => {
    setBusy('restore')
    setErr('')
    try {
      const o = await api.gitSyncRestore(commit)
      setOutcome(o)
      setConfirmRestore(null)
      onToast(o.reason)
      await load()
      void loadHistory(true)
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const configured = status?.configured && !editing
  const conflict = outcome?.action === 'conflict'

  return (
    <>
      {status && !status.git_available && (
        <div className="sync-warn" style={{ marginTop: 0, marginBottom: 16 }}>
          {t("没有找到")}<code>git</code> {t("命令：请先安装 Git for Windows 并确保加入 PATH，否则无法同步。本地使用不受影响。")}</div>
      )}

      {conflict && outcome && (
        <div className="card sync-conflict">
          <div className="sync-conflict-title">{t("需要你决定方向")}</div>
          <p>{outcome.reason}</p>
          <div className="sync-actions">
            <button className="btn-primary" disabled={busy !== null} onClick={() => void runSync('upload')}>
              {t("以本地为准，覆盖仓库")}</button>
            <button className="ghost-btn" disabled={busy !== null} onClick={() => void runSync('download')}>
              {t("以仓库为准，覆盖本地")}</button>
          </div>
          <p className="sync-note">
            {t("覆盖本地前会自动留一份历史版本；覆盖仓库时旧内容仍保留在 Git 提交历史里，可以随时恢复。")}</p>
        </div>
      )}

      {configured && status ? (
        <>
          <div className="card" style={{ marginBottom: 16 }}>
            <div className="sec-label" style={{ marginBottom: 12 }}>
              {t("Git 仓库")}<span className="sync-badge ok">{status.provider === 'github' ? 'GitHub' : 'GitCode'}</span>
            </div>
            <div className="sync-row">
              <span className="k">{t("仓库")}</span>
              <span className="v mono">{status.repo_url}</span>
            </div>
            <div className="sync-row">
              <span className="k">{t("分支")}</span>
              <span className="v mono">{status.branch}</span>
            </div>
            <div className="sync-row">
              <span className="k">{t("文件路径")}</span>
              <span className="v mono">{status.remote_path}</span>
            </div>
            <div className="sync-row">
              <span className="k">{t("访问令牌")}</span>
              <span className="v">
                {status.has_token ? t("已保存") : t("未保存")}
                <span className="sync-dim"> {t("· Windows DPAPI 加密，不写入仓库配置")}</span>
              </span>
            </div>
            <div className="sync-row">
              <span className="k">{t("上次同步")}</span>
              <span className="v">
                {status.last_synced_at ? relTime(status.last_synced_at) : <span className="sync-dim">{t("从未同步")}</span>}
                {status.local_revision !== null && (
                  <span className="sync-dim"> {t("· 本地第")}{status.local_revision} {t("版")}</span>
                )}
              </span>
            </div>
            {status.last_commit && (
              <div className="sync-row">
                <span className="k">{t("最近提交")}</span>
                <span className="v mono">{status.last_commit.slice(0, 7)}</span>
              </div>
            )}

            <div className="sync-actions">
              <button className="btn-primary" disabled={busy !== null} onClick={() => void runSync('auto')}>
                {busy === 'sync' ? t("同步中…") : t("立即同步")}
              </button>
              <button className="ghost-btn" disabled={busy !== null} onClick={startEdit}>
                {t("修改配置")}</button>
              <button className="ghost-btn" disabled={busy !== null} onClick={() => void onDisconnect()}>
                {t("断开")}</button>
            </div>
          </div>

          <div className="card" style={{ marginBottom: 16 }}>
            <div className="sec-label" style={{ marginBottom: 10 }}>
              {t("版本历史")}</div>
            <p className="sync-note" style={{ marginTop: 0 }}>
              {t("仓库里每次改动")}<code>.vault</code> {t("的提交都是一个可恢复的版本，点「恢复」会把那一版内容取回本地， 同时在仓库里生成一个新提交（不改写历史）。恢复前会先把当前本地库备份到历史版本。")}</p>

            {!historyLoaded ? (
              <div className="sync-actions">
                <button className="ghost-btn" disabled={busy !== null} onClick={() => void loadHistory()}>
                  {busy === 'history' ? t("读取中…") : t("加载版本历史")}
                </button>
              </div>
            ) : history.length === 0 ? (
              <p className="sync-note">{t("仓库里还没有可以显示的版本记录。")}</p>
            ) : (
              <>
                <div className="sync-actions" style={{ marginTop: 10 }}>
                  <button className="ghost-btn" disabled={busy !== null} onClick={() => void loadHistory()}>
                    {busy === 'history' ? t("读取中…") : t("刷新")}
                  </button>
                </div>
                <div className="git-log">
                  {history.map((c) => (
                    <div className="git-log-item" key={c.hash}>
                      <div className="git-log-main">
                        <span className="mono git-log-hash">{c.short}</span>
                        <span className="git-log-subject">{c.subject}</span>
                        <span className="git-log-meta">
                          {relTime(c.time)} · {sizeText(c.size)}
                        </span>
                      </div>
                      {confirmRestore === c.hash ? (
                        <div className="git-log-confirm">
                          <span>{t("确定恢复到这一版？本地库会被替换并重新解锁。")}</span>
                          <button
                            className="btn-primary"
                            disabled={busy !== null}
                            onClick={() => void onRestore(c.hash)}
                          >
                            {busy === 'restore' ? t("恢复中…") : t("确认恢复")}
                          </button>
                          <button
                            className="ghost-btn"
                            disabled={busy !== null}
                            onClick={() => setConfirmRestore(null)}
                          >
                            {t("取消")}</button>
                        </div>
                      ) : (
                        <button
                          className="ghost-btn"
                          disabled={busy !== null}
                          onClick={() => setConfirmRestore(c.hash)}
                        >
                          {t("恢复")}</button>
                      )}
                    </div>
                  ))}
                </div>
              </>
            )}
          </div>

          <div className="card">
            <div className="sec-label" style={{ marginBottom: 10 }}>{t("怎么同步的")}</div>
            <p className="sync-note">
              {t("仓库里只会出现加密后的")}<code>.vault</code> {t("文件：没有主密码，提交历史里的任何一版都只是随机数据。 同步时先比较本地与仓库里文件的 Git 指纹，只有一边变就推或拉那一边；两边都变就停下来让你选方向，不会自动覆盖。")}</p>
            <p className="sync-note">
              {t("每次手动上传（或恢复旧版）时，仓库根目录的")}<code>README.md</code> {t("与")}<code>CHANGELOG.md</code>{t("（更新记录） 会和")}<code>.vault</code> {t("放在同一个提交里更新。两份文件已脱敏：设备标识只显示前 4 位掩码（其余为 ****）， 内容只有版本号、UTC 时间、文件大小、动作与短提交哈希，不包含本机路径、用户名、主机名、邮箱或访问令牌。")}</p>
            <p className="sync-note">
              {t("访问令牌由 Windows DPAPI 加密后存在本机，只在调用 git 联网时临时注入请求头， 不会写进本地镜像仓库的")}<code>.git/config</code>{t("，也不会回传给界面显示。 平台按仓库地址自动识别：")}<code>github.com</code> {t("走 GitHub（Personal Access Token，用户名")}<code>x-access-token</code>{t("）， 其余（如")}<code>gitcode.com</code>{t("）走 GitCode / GitLab 系（用户名")}<code>oauth2</code>{t("）。")}
            </p>
            <p className="sync-note">
              {t("Git 同步目前只有手动触发（点「立即同步」），没有自动同步；程序与仓库之间需要 HTTPS 连接， 且本机需安装 Git for Windows。「断开」只清除本机配置、令牌与本地镜像，不会动远端仓库。")}</p>
          </div>
        </>
      ) : (
        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>
            {status?.configured ? t("修改 Git 同步配置") : t("配置 Git 仓库同步")}
          </div>

          <div className="sync-form">
            <label>
              <span>{t("仓库地址（HTTPS）")}</span>
              <input
                value={form.repo_url}
                placeholder={t("https://github.com/你的用户名/仓库名.git 或 https://gitcode.com/你的用户名/仓库名.git")}
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, repo_url: e.target.value })}
              />
            </label>
            <label>
              <span>{t("分支")}</span>
              <input
                value={form.branch}
                placeholder="main"
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, branch: e.target.value })}
              />
            </label>
            <label>
              <span>{t("仓库内文件路径")}</span>
              <input
                value={form.remote_path}
                placeholder="vault/personal.vault"
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, remote_path: e.target.value })}
              />
            </label>
            <label>
              <span>{t("访问令牌")}</span>
              <input
                type="password"
                value={form.token}
                placeholder={
                  status?.has_token
                    ? t("已保存，留空表示不修改")
                    : providerOf(form.repo_url) === 'github'
                      ? t("GitHub Personal Access Token（需仓库读写权限）")
                      : t("在 GitCode「设置 → 访问令牌」创建，需要仓库读写权限")
                }
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, token: e.target.value })}
              />
            </label>
          </div>

          <div className="sync-actions">
            <button className="btn-primary" disabled={busy !== null} onClick={() => void onSave()}>
              {busy === 'save' ? t("保存中…") : t("保存并启用")}
            </button>
            <button className="ghost-btn" disabled={busy !== null} onClick={() => void onTest()}>
              {busy === 'test' ? t("测试中…") : t("测试连接")}
            </button>
            {status?.configured && (
              <button className="ghost-btn" disabled={busy !== null} onClick={() => setEditing(false)}>
                {t("取消")}</button>
            )}
          </div>

          <p className="sync-note">
            {t("仓库地址只填不带用户名和令牌的 HTTPS 地址（GitCode：")}<code>{t("https://gitcode.com/<用户名>/<仓库>.git")}</code>{t("； GitHub：")}<code>{t("https://github.com/<用户名>/<仓库>.git")}</code>{t("）。令牌用 Windows DPAPI 加密后单独存在本机，绑定当前 Windows 用户： GitHub 填 Personal Access Token（经典或细粒度，需仓库读写权限），GitCode 填访问令牌。需要本机已安装 Git for Windows。")}</p>
        </div>
      )}

      {err && <div className="sync-error">{err}</div>}
      {!err && status?.last_error && !conflict && <div className="sync-warn">{status.last_error}</div>}
    </>
  )
}
