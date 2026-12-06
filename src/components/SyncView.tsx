interface Props {
  onToast: (msg: string) => void
  lastSync: string
}

const providers = [
  {
    id: 'folder',
    title: '本地文件夹',
    desc: '~/Vaults/sync · 可用网盘客户端接管',
    icon: (
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" />
      </svg>
    ),
  },
  {
    id: 'webdav',
    title: 'WebDAV',
    desc: '坚果云 / Nextcloud / 自建 · 未配置',
    icon: (
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="M4 7h16v10H4z" />
        <path d="M4 7l8 6 8-6" />
      </svg>
    ),
  },
  {
    id: 's3',
    title: 'S3 / 对象存储',
    desc: 'MinIO、兼容 S3 协议 · 未配置',
    icon: (
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <ellipse cx="12" cy="6" rx="7" ry="3" />
        <path d="M5 6v6c0 1.7 3.1 3 7 3s7-1.3 7-3V6" />
        <path d="M5 12v6c0 1.7 3.1 3 7 3s7-1.3 7-3v-6" />
      </svg>
    ),
  },
  {
    id: 'off',
    title: '仅本机',
    desc: '不同步，只做本地快照备份',
    icon: (
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <rect x="3" y="4" width="18" height="12" rx="2" />
        <path d="M8 20h8M12 16v4" />
      </svg>
    ),
  },
]

export default function SyncView({ onToast, lastSync }: Props) {
  return (
    <div className="view show">
      <div className="page-title">同步</div>
      <div className="page-sub">同步是可插拔的可选能力，只上传加密后的 Vault 文件，服务端无法解密</div>

      <div className="card" style={{ marginBottom: 16 }}>
        <div className="sec-label" style={{ marginBottom: 12 }}>同步方式</div>
        {providers.map((p, i) => (
          <div
            key={p.id}
            className={`provider ${i === 0 ? 'on' : ''}`}
            onClick={() => onToast(i === 0 ? '当前使用本地文件夹同步' : '同步模块将在二期接入（WebDAV / S3）')}
          >
            <div className="p-ico" style={{ color: i === 0 ? '#8fa5ff' : '#9aa6b8' }}>{p.icon}</div>
            <div className="p-main">
              <b>{p.title}</b>
              <span>{p.desc}</span>
            </div>
            <div className="radio" />
          </div>
        ))}
      </div>

      <div className="two-col">
        <div className="card">
          <div className="sec-label" style={{ marginBottom: 6 }}>同步策略</div>
          <div className="row-line">
            <span>自动同步</span>
            <div className="switch on" />
          </div>
          <div className="row-line">
            <span>同步间隔</span>
            <select defaultValue="15">
              <option value="15">每 15 分钟</option>
              <option value="60">每小时</option>
              <option value="0">仅手动</option>
            </select>
          </div>
          <div className="row-line">
            <span>冲突处理</span>
            <select defaultValue="merge">
              <option value="merge">提示并手动合并</option>
              <option value="newer">保留较新版本</option>
            </select>
          </div>
          <div className="row-line">
            <span>同步前本地快照</span>
            <div className="switch on" />
          </div>
        </div>

        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>最近记录</div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 11, fontSize: 12 }}>
            <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
              <span style={{ color: 'var(--green)' }}>●</span>
              <span style={{ flex: 1, color: 'var(--text-2)' }}>{lastSync}</span>
              <span style={{ color: 'var(--text-3)' }}>本地</span>
            </div>
            <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
              <span style={{ color: 'var(--green)' }}>●</span>
              <span style={{ flex: 1, color: 'var(--text-2)' }}>本地快照已保留 20 份</span>
              <span style={{ color: 'var(--text-3)' }}>自动</span>
            </div>
            <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
              <span style={{ color: 'var(--amber)' }}>●</span>
              <span style={{ flex: 1, color: 'var(--text-2)' }}>云端同步未开启</span>
              <span style={{ color: 'var(--text-3)' }}>待配置</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}