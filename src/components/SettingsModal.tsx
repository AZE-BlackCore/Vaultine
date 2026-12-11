import { Fragment, useEffect, useState } from 'react'
import { api, strengthOf } from '../api'
import { relTime } from '../format'
import { readCloseToTray, readHostIds, writeCloseToTray, writeHostIds } from '../prefs'
import type { HostIds } from '../prefs'
import { APP_BUILD, APP_BLURB, APP_NAME, APP_TAGLINE, APP_VERSION } from '../version'
import type { BackupInfo, EntryPreview, HelloStatus, HotkeyStatus, NativeHostStatus } from '../types'

interface Props {
  open: boolean
  desktop: boolean
  revision: number | null
  hello: HelloStatus | null
  /** 关于区块里要显示库文件位置，空串表示还没拿到 */
  vaultPath: string
  /** 当前生效的唤出热键（字符串，如 Ctrl+Shift+Space） */
  hotkey: string
  onClose: () => void
  onSubmit: (oldPassword: string, newPassword: string) => Promise<void>
  listBackups: () => Promise<BackupInfo[]>
  onRestore: (name: string) => Promise<void>
  onHelloEnable: (password: string) => Promise<void>
  onHelloDisable: () => Promise<void>
  onApplyHotkey: (spec: string) => Promise<HotkeyStatus>
}

const STRENGTH_TEXT = ['', '偏弱', '一般', '较强', '很强']

export default function SettingsModal({
  open,
  desktop,
  revision,
  hello,
  vaultPath,
  hotkey,
  onClose,
  onSubmit,
  listBackups,
  onRestore,
  onHelloEnable,
  onHelloDisable,
  onApplyHotkey,
}: Props) {
  const [oldPwd, setOldPwd] = useState('')
  const [newPwd, setNewPwd] = useState('')
  const [confirm, setConfirm] = useState('')
  const [show, setShow] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const [backups, setBackups] = useState<BackupInfo[]>([])
  const [loadingBackups, setLoadingBackups] = useState(false)
  const [confirmRestore, setConfirmRestore] = useState<string | null>(null)
  const [restoring, setRestoring] = useState(false)
  /* 历史版本预览：只读，用当前会话的密钥解一份备份，不碰磁盘上的现行文件 */
  const [previewName, setPreviewName] = useState<string | null>(null)
  const [previewRows, setPreviewRows] = useState<EntryPreview[] | null>(null)
  const [previewErr, setPreviewErr] = useState<string | null>(null)
  const [previewBusy, setPreviewBusy] = useState(false)
  const [closeToTray, setCloseToTray] = useState(readCloseToTray())

  const doPreview = async (name: string) => {
    // 再点一次同一行就是收起：不重复解密
    if (previewName === name) {
      setPreviewName(null)
      setPreviewRows(null)
      setPreviewErr(null)
      return
    }
    setPreviewName(name)
    setPreviewRows(null)
    setPreviewErr(null)
    setPreviewBusy(true)
    try {
      setPreviewRows(await api.previewBackup(name))
    } catch (e) {
      setPreviewErr((e as { message?: string })?.message ?? String(e))
    } finally {
      setPreviewBusy(false)
    }
  }

  /* Hello 开启需要验一次主密码：密钥要重新交给系统保管，不能凭「已经解锁」就同意 */
  const [helloPwd, setHelloPwd] = useState('')
  const [helloBusy, setHelloBusy] = useState(false)
  const [helloErr, setHelloErr] = useState<string | null>(null)

  const doHelloEnable = async () => {
    if (helloPwd.length === 0 || helloBusy) return
    setHelloBusy(true)
    setHelloErr(null)
    try {
      await onHelloEnable(helloPwd)
      setHelloPwd('')
    } catch (e) {
      const msg = (e as { message?: string })?.message ?? String(e)
      setHelloErr(msg)
    } finally {
      setHelloBusy(false)
    }
  }

  const doHelloDisable = async () => {
    if (helloBusy) return
    setHelloBusy(true)
    setHelloErr(null)
    try {
      await onHelloDisable()
    } catch (e) {
      setHelloErr(String(e))
    } finally {
      setHelloBusy(false)
    }
  }

  /* 浏览器插件的 native host：状态在打开弹窗时取一次，注册/撤销后直接用回执刷新 */
  const [host, setHost] = useState<NativeHostStatus | null>(null)
  const [hostIds, setHostIds] = useState<HostIds>(readHostIds)
  const [hostBusy, setHostBusy] = useState(false)
  const [hostErr, setHostErr] = useState<string | null>(null)

  const filledIds = [hostIds.Chrome, hostIds.Edge, hostIds.Chromium]
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean)

  const doHostRegister = async () => {
    if (hostBusy || filledIds.length === 0) return
    setHostBusy(true)
    setHostErr(null)
    try {
      const next = await api.nativeHostRegister(filledIds)
      setHost(next)
      // 只把服务端真正确认下来的 ID 留在输入框里：填错的那些不留在界面上冒充「已生效」
      writeHostIds(hostIds)
    } catch (e) {
      setHostErr((e as { message?: string })?.message ?? String(e))
    } finally {
      setHostBusy(false)
    }
  }

  const doHostUnregister = async () => {
    if (hostBusy) return
    setHostBusy(true)
    setHostErr(null)
    try {
      const next = await api.nativeHostUnregister()
      setHost(next)
      const cleared: HostIds = { Chrome: '', Edge: '', Chromium: '' }
      setHostIds(cleared)
      writeHostIds(cleared)
    } catch (e) {
      setHostErr((e as { message?: string })?.message ?? String(e))
    } finally {
      setHostBusy(false)
    }
  }

  /* 立刻存偏好并推给 Rust：点关闭按钮的是系统，等下次启动才生效就太晚了 */
  const toggleCloseToTray = () => {
    const next = !closeToTray
    setCloseToTray(next)
    writeCloseToTray(next)
    void api.setCloseToTray(next)
  }

  /* 打开弹窗时把当前热键填进输入框；注册失败的那条原因要留在界面上，不能一闪而过 */
  const [hotkeyDraft, setHotkeyDraft] = useState(hotkey)
  const [hotkeyBusy, setHotkeyBusy] = useState(false)
  const [hotkeyMsg, setHotkeyMsg] = useState<string | null>(null)
  const [hotkeyOk, setHotkeyOk] = useState<boolean | null>(null)

  const applyHotkey = async () => {
    if (hotkeyBusy || hotkeyDraft.trim() === '') return
    setHotkeyBusy(true)
    setHotkeyMsg(null)
    try {
      const st = await onApplyHotkey(hotkeyDraft)
      setHotkeyOk(st.registered)
      setHotkeyMsg(st.message)
      // 只有真的切成功才把输入框改成规范写法；失败时保留用户刚输的那个，
      // 免得看起来「输了新键、框里却变成旧键」像是成功了
      if (st.registered && !st.message.includes('失败') && st.spec) setHotkeyDraft(st.spec)
    } catch (e) {
      setHotkeyOk(false)
      setHotkeyMsg((e as { message?: string })?.message ?? String(e))
    } finally {
      setHotkeyBusy(false)
    }
  }

  /* 每次打开都从空表单开始，别把上次输的半截密码留在内存里 */
  useEffect(() => {
    if (!open) return
    setOldPwd('')
    setNewPwd('')
    setConfirm('')
    setShow(false)
    setBusy(false)
    setError(null)
    setConfirmRestore(null)
    setHelloPwd('')
    setHelloErr(null)
    setHotkeyDraft(hotkey)
    setHotkeyMsg(null)
    setHotkeyOk(null)
    setLoadingBackups(true)
    listBackups()
      .then(setBackups)
      .catch(() => setBackups([]))
      .finally(() => setLoadingBackups(false))
    setHostErr(null)
    api
      .nativeHostStatus()
      .then((s) => {
        setHost(s)
        // 把 manifest 里已放行、但输入框还没出现的 ID 补进空位：
        // 三个浏览器可能是同一个 ID，也可能各一个，按顺序填空位最简单也不会覆盖用户手填的值
        if (s.extension_ids.length > 0) {
          const slots: (keyof HostIds)[] = ['Chrome', 'Edge', 'Chromium']
          const merged = readHostIds()
          for (const id of s.extension_ids) {
            if (slots.some((k) => merged[k].trim().toLowerCase() === id)) continue
            const empty = slots.find((k) => merged[k].trim() === '')
            if (empty) merged[empty] = id
          }
          setHostIds(merged)
          writeHostIds(merged)
        }
      })
      .catch(() => setHost(null))
  }, [open, listBackups])

  if (!open) return null

  const strength = strengthOf(newPwd)
  const tooShort = newPwd.length > 0 && newPwd.length < 8
  const mismatch = confirm.length > 0 && confirm !== newPwd
  const unchanged = newPwd.length > 0 && newPwd === oldPwd
  const ready = oldPwd.length > 0 && newPwd.length >= 8 && confirm === newPwd && !unchanged && !busy

  const submit = async () => {
    if (!ready) return
    setBusy(true)
    setError(null)
    try {
      await onSubmit(oldPwd, newPwd)
      onClose()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const doRestore = async (name: string) => {
    setRestoring(true)
    setError(null)
    try {
      await onRestore(name)
      onClose()
    } catch (e) {
      setError(String(e))
    } finally {
      setRestoring(false)
      setConfirmRestore(null)
    }
  }

  return (
    <div className="modal show" onClick={(e) => { if (e.target === e.currentTarget && !busy && !restoring) onClose() }}>
      <div className="modal-card" style={{ width: 440, maxHeight: '84vh', overflowY: 'auto' }}>
        <div className="modal-head">
          <h3>安全设置</h3>
          <div className="close-x" onClick={() => !busy && !restoring && onClose()}>✕</div>
        </div>

        <div className="set-block">
          <div className="set-label">
            <span>更换主密码</span>
            <span className="set-rev">{revision != null ? `当前第 ${revision} 版` : '—'}</span>
          </div>
          <p className="set-hint">
            主密码用于派生解锁密钥（Argon2id），它本身不会存进保险库文件。
            更换后旧密码立即失效，文件会以新密钥整体重新加密并覆盖落盘。
          </p>

          <div className="set-row">
            <span className="k">当前密码</span>
            <div className="pw-wrap">
              <input
                type={show ? 'text' : 'password'}
                placeholder="输入现有主密码"
                autoComplete="off"
                value={oldPwd}
                disabled={busy}
                onChange={(e) => setOldPwd(e.target.value)}
              />
              <div className="eye" style={{ color: show ? 'var(--accent)' : undefined }} onClick={() => setShow((v) => !v)}>
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
                  <path d="M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6z" />
                  <circle cx="12" cy="12" r="2.6" />
                </svg>
              </div>
            </div>
          </div>

          <div className="set-row">
            <span className="k">新密码</span>
            <div className="pw-wrap">
              <input
                type={show ? 'text' : 'password'}
                placeholder="至少 8 位"
                autoComplete="off"
                value={newPwd}
                disabled={busy}
                onChange={(e) => setNewPwd(e.target.value)}
              />
              <div className={`strength s${strength}`}>
                <i /><i /><i /><i />
              </div>
            </div>
          </div>

          <div className="set-row">
            <span className="k">确认新密码</span>
            <div className="pw-wrap">
              <input
                type={show ? 'text' : 'password'}
                placeholder="再输一次，防手误"
                autoComplete="off"
                value={confirm}
                disabled={busy}
                onChange={(e) => setConfirm(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void submit()
                }}
              />
            </div>
          </div>

          <div className="set-status">
            {newPwd.length > 0 && <span>强度：{STRENGTH_TEXT[strength] || '偏弱'}</span>}
            {tooShort && <span className="bad">至少 8 个字符</span>}
            {mismatch && <span className="bad">两次输入不一致</span>}
            {unchanged && <span className="bad">新旧密码相同，无需更换</span>}
          </div>

          {error && <div className="set-error">{error}</div>}

          <div className="set-actions">
            <button className="set-cancel" disabled={busy} onClick={onClose}>取消</button>
            <button className="lock-btn" style={{ flex: 1, marginTop: 0 }} disabled={!ready} onClick={submit}>
              {busy ? '正在重新加密…' : '更换主密码'}
            </button>
          </div>

          <p className="set-hint" style={{ marginTop: 12 }}>
            建议：换完后确认新密码能在笔记里复现一次——密码管理器最怕的不是被攻破，
            而是主人自己忘了钥匙{desktop ? '' : '（演示模式下仅走前端流程，不会改动任何文件）'}。
          </p>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>历史版本</span>
            <span className="set-rev">{loadingBackups ? '读取中…' : `${backups.length} 份`}</span>
          </div>
          <p className="set-hint">
            每次保存前都会把上一版整份加密文件留在 history 目录里，最多保留 5 份。
            <b>预览</b>只读这一份备份，用当前会话的密钥解，不碰现行文件；
            回滚只替换文件、不重新加密，完成后需要用该版本对应的主密码重新解锁。
          </p>

          <div className="hist-list">
            {backups.map((b) => (
              <Fragment key={b.name}>
                <div className="hist-row">
                  <div className="hist-meta">
                    <b>第 {b.revision} 版</b>
                    <span>
                      {relTime(b.updated_at)} · {(b.size / 1024).toFixed(1)} KB
                    </span>
                  </div>
                  {confirmRestore === b.name ? (
                    <div className="hist-actions">
                      <button className="hist-btn ghost" disabled={restoring} onClick={() => setConfirmRestore(null)}>
                        取消
                      </button>
                      <button className="hist-btn danger" disabled={restoring} onClick={() => void doRestore(b.name)}>
                        {restoring ? '恢复中…' : '确认覆盖'}
                      </button>
                    </div>
                  ) : (
                    <div className="hist-actions">
                      <button
                        className="hist-btn ghost"
                        disabled={restoring || previewBusy}
                        onClick={() => void doPreview(b.name)}
                      >
                        {previewName === b.name ? '收起' : '预览'}
                      </button>
                      <button className="hist-btn" disabled={restoring} onClick={() => setConfirmRestore(b.name)}>
                        恢复
                      </button>
                    </div>
                  )}
                </div>

                {previewName === b.name && (
                  <div className="hist-preview">
                    {previewBusy && <p className="set-hint">解密中…</p>}
                    {previewErr && <div className="set-error">{previewErr}</div>}
                    {previewRows && previewRows.length === 0 && (
                      <p className="set-hint">这一版里还没有条目</p>
                    )}
                    {previewRows && previewRows.length > 0 && (
                      <>
                        <p className="set-hint">
                          共 {previewRows.length} 条 · 只显示标题与账号，密码不解出来
                        </p>
                        {previewRows.map((p) => (
                          <div className="hist-prev-row" key={p.id}>
                            <span className="t">{p.title}</span>
                            <span className="u">{p.username || '—'}</span>
                          </div>
                        ))}
                      </>
                    )}
                  </div>
                )}
              </Fragment>
            ))}
            {!loadingBackups && backups.length === 0 && (
              <div className="tag-empty">
                {desktop ? '还没有历史版本——先保存一次条目，下一次保存前就会留下这份' : '演示模式没有历史版本'}
              </div>
            )}
          </div>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>Windows Hello 快速解锁</span>
            <span className="set-rev">
              {!desktop ? '仅桌面端' : hello?.configured ? '已开启' : hello?.available ? '未开启' : '不可用'}
            </span>
          </div>
          <p className="set-hint">
            {desktop
              ? (hello?.detail ?? '正在读取 Windows Hello 状态…')
              : '演示模式没有系统凭据可用'}
          </p>

          {desktop && (
            <p className="set-hint">
              <b>它只是主密码的辅助登录方式</b>：创建保险库、换到新设备重建密钥、恢复历史版本，
              都仍然只能走主密码。关掉它不会锁死保险库，随时可以用主密码进来。
            </p>
          )}

          {desktop && hello?.configured && (
            <>
              <p className="set-hint">
                锁屏时用指纹 / 人脸 / PIN 代替主密码。文件密钥由 Windows DPAPI 绑定当前账户加密保存
                （%APPDATA% 下的 <b>hello.secret</b>）；更换主密码后这份材料自动失效，需要重新开启。
              </p>
              <div className="set-actions">
                <button className="set-cancel" disabled={helloBusy} onClick={() => void doHelloDisable()}>
                  {helloBusy ? '处理中…' : '关闭 Hello 解锁'}
                </button>
              </div>
            </>
          )}

          {desktop && hello && !hello.configured && hello.available && (
            <>
              <div className="set-row">
                <span className="k">主密码</span>
                <div className="pw-wrap">
                  <input
                    type="password"
                    placeholder="验证身份后再交给系统保管"
                    autoComplete="off"
                    value={helloPwd}
                    disabled={helloBusy}
                    onChange={(e) => setHelloPwd(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') void doHelloEnable()
                    }}
                  />
                </div>
              </div>
              <div className="set-actions">
                <button
                  className="lock-btn"
                  style={{ flex: 1, marginTop: 0 }}
                  disabled={helloBusy || helloPwd.length === 0}
                  onClick={() => void doHelloEnable()}
                >
                  {helloBusy ? '等待 Hello 确认…' : '开启（会弹出指纹 / PIN 确认）'}
                </button>
              </div>
            </>
          )}

          {helloErr && <div className="set-error">{helloErr}</div>}

          {desktop && (
            <p className="set-hint" style={{ marginTop: 10 }}>
              边界说明：Hello 挡的是「别人坐到这台电脑前」。能登录这个 Windows 账户并运行程序的人，
              可以直接解开 DPAPI——所以它不替代主密码，设备丢失时请确保 Windows 账户本身有强口令。
            </p>
          )}
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>浏览器插件</span>
            <span className="set-rev">
              {!desktop
                ? '演示模式'
                : !host
                  ? '读取中…'
                  : host.extension_ids.length === 0
                    ? '未注册'
                    : `已放行 ${host.extension_ids.length} 个 ID`}
            </span>
          </div>
          <p className="set-hint">
            插件要靠 Native Messaging 才能找到桌面端，而浏览器注册表里只认一个东西：扩展的 32 位 ID。
            桌面端替你写好一份 manifest 和 Chrome / Edge / Chromium 三个 HKCU 根键（<b>不需要管理员权限</b>），
            三个浏览器共用这一份 manifest，也就是共用同一个客户端、同一份保险库。
          </p>
          <p className="set-hint">
            三个浏览器加载<b>同一个</b> <span className="mono">extension/</span> 目录时 ID 是一样的，只填一行就够；
            如果某个浏览器装的是商店版或另一份副本，ID 会不同，就把它填在自己那一行。
          </p>

          {!desktop && (
            <p className="set-hint" style={{ marginTop: 8 }}>
              演示模式不会碰注册表，但下面这套控件可以照着点一遍，看清注册前后的状态差别。
            </p>
          )}

          <>
            {(['Chrome', 'Edge', 'Chromium'] as const).map((name) => (
              <div className="set-row" key={name}>
                <span className="k">{name}</span>
                <div className="pw-wrap">
                  <input
                    type="text"
                    spellCheck={false}
                    autoComplete="off"
                    placeholder="32 个 a–p 的字母（不用就留空）"
                    value={hostIds[name]}
                    disabled={hostBusy}
                    onChange={(e) => setHostIds({ ...hostIds, [name]: e.target.value })}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') void doHostRegister()
                    }}
                  />
                </div>
              </div>
            ))}

            <p className="set-hint" style={{ marginTop: 6 }}>
              Chrome 那一行填好后，可以
              <button
                className="link-btn"
                disabled={hostBusy || hostIds.Chrome.trim() === ''}
                onClick={() =>
                  setHostIds({ ...hostIds, Edge: hostIds.Chrome.trim(), Chromium: hostIds.Chrome.trim() })
                }
              >
                一键复制到另外两个
              </button>
              ——同目录加载时三者 ID 相同，这样填一次就行。
            </p>

            <div className="host-state">
              {host && (
                <>
                  <span className={`host-pill ${host.bridge_found ? 'ok' : 'bad'}`}>
                    {host.bridge_found ? 'bridge 在位' : 'bridge 缺失'}
                  </span>
                  {host.browsers.map((b) => (
                    <span key={b.name} className={`host-pill ${b.registered ? 'ok' : ''}`}>
                      {b.name} {b.registered ? '✓' : '—'}
                    </span>
                  ))}
                </>
              )}
            </div>

            {host && host.extension_ids.length > 0 && (
              <p className="set-hint" style={{ marginTop: 6 }}>
                当前放行：
                {host.extension_ids.map((id) => (
                  <span key={id} className="mono">
                    {' '}
                    {id}
                  </span>
                ))}
              </p>
            )}

            {host && !host.bridge_found && (
              <div className="set-error">
                找不到 vaultine-bridge.exe（{host.bridge_path}）。安装包装好就有；绿色版要连同它一起解压。
              </div>
            )}

            {hostErr && <div className="set-error">{hostErr}</div>}

            <div className="set-actions">
              {host && host.extension_ids.length > 0 && (
                <button className="set-cancel" disabled={hostBusy} onClick={() => void doHostUnregister()}>
                  {hostBusy ? '处理中…' : '撤销注册'}
                </button>
              )}
              <button
                className="lock-btn"
                style={{ flex: 1, marginTop: 0 }}
                disabled={hostBusy || filledIds.length === 0}
                onClick={() => void doHostRegister()}
              >
                {hostBusy
                  ? '写入中…'
                  : host && host.extension_ids.length > 0
                    ? '更新放行的扩展'
                    : '注册到浏览器'}
              </button>
            </div>

            <p className="set-hint" style={{ marginTop: 10 }}>
              安全边界：manifest 里只会写你填的这些 ID（最多三个），多一条 origin 就等于多一个能调 bridge 的扩展，
              所以这里不做「追加」只做覆盖——撤销掉某个浏览器的 ID，它的插件立刻连不上。
              浏览器需要重启才会重新读注册表。注册只写了「哪个扩展能连」，插件本身仍要你点一下才会填充。
            </p>
          </>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>唤出与离开</span>
            <span className="set-rev">{desktop ? '全局热键' : '仅桌面端'}</span>
          </div>
          <p className="set-hint">
            按下热键就把窗口顶到前台：锁着时焦点落在主密码框，解锁后落在搜索框，
            这样「按键 → 打字 → 回车」不用再去点任务栏。
          </p>

          <div className="set-row">
            <span className="k">唤出热键</span>
            <div className="pw-wrap">
              <input
                type="text"
                spellCheck={false}
                autoComplete="off"
                placeholder="例如 Ctrl+Alt+V"
                value={hotkeyDraft}
                disabled={!desktop || hotkeyBusy}
                onChange={(e) => setHotkeyDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void applyHotkey()
                }}
              />
            </div>
          </div>

          {hotkeyMsg && (
            <div className={hotkeyOk === false ? 'set-error' : 'set-hint'} style={{ marginTop: 4 }}>
              {hotkeyMsg}
            </div>
          )}

          <div className="set-actions">
            <button
              className="lock-btn"
              style={{ flex: 1, marginTop: 0 }}
              disabled={!desktop || hotkeyBusy || hotkeyDraft.trim() === ''}
              onClick={() => void applyHotkey()}
            >
              {hotkeyBusy ? '注册中…' : '应用热键'}
            </button>
          </div>

          <p className="set-hint" style={{ marginTop: 4 }}>
            写法：至少一个修饰键（Ctrl / Shift / Alt / Win）+ 一个键（A–Z、0–9、F1–F24、Space）。
            这个组合被别的程序占用时，注册会失败并在这里说明，换一个再试即可。
          </p>

          <div className="set-row" style={{ marginTop: 8 }}>
            <span className="k">锁屏 / 休眠自动锁定</span>
            <span className="set-hint" style={{ flex: 1 }}>
              <b>始终开启</b>
            </span>
          </div>
          <p className="set-hint" style={{ marginTop: 2 }}>
            按 Win+L、切换用户、合盖休眠时，Rust 侧立刻擦掉内存里的密钥，回来要用主密码重新解锁。
            这条不提供开关：安全边界不该由「有没有打开某个选项」决定。
          </p>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>窗口行为</span>
            <span className="set-rev">托盘</span>
          </div>
          <div className="set-row">
            <span className="k">关闭窗口时收进托盘</span>
            <div className="set-switch-line">
              <div className={`switch ${closeToTray ? 'on' : ''}`} onClick={toggleCloseToTray} />
              <span className="set-hint" style={{ flex: 1 }}>
                {closeToTray
                  ? '关闭按钮只是把窗口收起来，程序继续在托盘里跑；锁定 / 退出走托盘右键菜单'
                  : '关闭按钮直接退出程序（保险库已落盘，不会丢数据；未保存的编辑会丢）'}
              </span>
            </div>
          </div>
          <p className="set-hint" style={{ marginTop: 10 }}>
            收进托盘<b>不会</b>立刻锁定，但按 Win+L 锁屏、切换用户、合盖休眠都会自动锁（见上一块）。
            只是离开座位、电脑还亮着时，按顶栏的锁形按钮或托盘菜单里的「锁定保险库」。
          </p>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>关于</span>
            <span className="set-rev">v{APP_VERSION}</span>
          </div>

          <div className="about-head">
            <div className="about-logo">
              <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
                <path d="M12 2 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6l-8-4z" />
                <circle cx="12" cy="11" r="2.2" />
                <path d="M12 13.2V16" />
              </svg>
            </div>
            <div className="about-title">
              <b>{APP_NAME}</b>
              <span>{APP_TAGLINE}</span>
            </div>
          </div>

          <p className="set-hint" style={{ marginTop: 10 }}>{APP_BLURB}</p>

          <div className="set-row" style={{ marginTop: 12 }}>
            <span className="k">版本</span>
            <span className="about-val">
              v{APP_VERSION}
              <span className="about-dim"> · 构建于 {APP_BUILD}</span>
            </span>
          </div>
          <div className="set-row">
            <span className="k">保险库</span>
            <span className="about-val mono">{vaultPath || '—'}</span>
          </div>
          <div className="set-row">
            <span className="k">运行形态</span>
            <span className="about-val">
              {desktop ? '桌面端（Tauri 2 · Rust · React 18）' : '浏览器演示模式（内存 mock，不读写文件）'}
            </span>
          </div>

          <p className="set-hint" style={{ marginTop: 10 }}>
            主密码、文件密钥、Hello 材料都不出本机；出问题的只有两件事——忘了主密码，或者丢了整个文件。
            前者没有后门，后者靠历史版本与同步兜底。
          </p>
        </div>
      </div>
    </div>
  )
}