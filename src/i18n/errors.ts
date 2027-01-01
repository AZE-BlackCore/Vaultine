/**
 * Rust 后端错误消息的英文翻译层。
 *
 * 后端（Tauri 命令、vault_core / vault_crypto / vault_sync）的错误文案以中文原文返回，
 * 这里在界面层统一按「静态消息精确匹配 + 动态消息正则匹配」翻译成英文；中文界面或未命中规则时
 * 原样返回，不改变任何控制逻辑（后端返回的错误码、字段结构保持不动）。
 */
import { getLang } from './index'

const EXACT: Record<string, string> = {
  /* ---- 保险库 / 加密 ---- */
  保险库处于锁定状态: 'Vault is locked',
  主密码错误或文件已损坏: 'Wrong master password or the file is corrupted',
  'salt 不是合法 Base64': 'salt is not valid Base64',
  salt长度非法: 'Invalid salt length',
  'salt 长度非法': 'Invalid salt length',
  'magic 不匹配，不是 Vaultine 保险库': 'Magic mismatch: not a Vaultine vault',
  头部长度异常: 'Invalid header length',
  头部长度非法: 'Invalid header length',
  文件过短: 'File is too short',
  'format 字段不匹配': 'format field mismatch',
  密钥派生参数非法: 'Invalid key derivation parameters',
  密钥派生失败: 'Key derivation failed',
  密钥长度非法: 'Invalid key length',
  加密失败: 'Encryption failed',
  '解密失败：主密码错误或文件已被篡改': 'Decryption failed: wrong master password or the file was tampered with',
  随机数源不可用: 'Random source unavailable',
  密文长度非法: 'Invalid ciphertext length',
  备份文件名非法: 'Invalid backup file name',
  '文件过短，不是 Vaultine 保险库': 'File is too short to be a Vaultine vault',
  'magic 不匹配，远端文件不是 Vaultine 保险库': 'Magic mismatch: the remote file is not a Vaultine vault',

  /* ---- 桌面端命令 ---- */
  主密码至少8个字符: 'Master password must be at least 8 characters',
  '主密码至少 8 个字符': 'Master password must be at least 8 characters',
  '新主密码至少 8 个字符': 'New master password must be at least 8 characters',
  保险库尚未初始化: 'Vault is not initialized yet',
  保险库未加载: 'Vault is not loaded',
  保险库未解锁: 'Vault is locked',
  '保险库已锁定，解锁后才能预览历史版本': 'Vault is locked; unlock it to preview snapshots',
  '这一版是用旧主密码加密的，当前密钥解不开——需要恢复后用它当时的主密码解锁':
    'This snapshot was encrypted with an older master password and cannot be opened with the current key — restore it and unlock with the master password it used at the time',
  '文件超过 16 MB，先确认它确实是密码表导出': 'File exceeds 16 MB; double-check that it really is a password export',
  主密码不正确: 'Incorrect master password',

  /* ---- 导入 / 导出 ---- */
  文件是空的: 'File is empty',
  这份导出里没有条目: 'This export contains no entries',
  'JSON 里既没有 format=vaultine-export，也没有 Bitwarden 的 items 数组':
    'JSON has neither format=vaultine-export nor a Bitwarden items array',
  文件里的条目都是空的没有可导入的内容: 'All entries in the file are empty; nothing to import',
  '文件里的条目都是空的，没有可导入的内容': 'All entries in the file are empty; nothing to import',
  'CSV 只有表头，没有数据行': 'CSV has only a header and no data rows',
  表头之后没有任何可导入的行: 'No importable rows after the header',
  'CSV 是空的': 'CSV is empty',
  '表头里找不到 title / password 列，判断不出这是不是密码表':
    'No title / password columns in the header; cannot tell if this is a password list',

  /* ---- WebDAV 同步 ---- */
  保存的密码不是合法文本: 'Saved password is not valid text',
  '同步未配置完整：需要目录地址与用户名': 'Sync is not fully configured: directory URL and username are required',
  '远端地址不是 HTTPS。若这是内网自建服务，请先勾选「允许明文 HTTP」':
    'The remote URL is not HTTPS. For a self-hosted LAN service, tick "Allow plaintext HTTP" first',
  '还没有保存 WebDAV 密码，请先在同步设置里填写': 'No WebDAV password saved yet; fill it in under Sync settings first',
  本地和远端都没有保险库先在本机新建一个再同步: 'Neither local nor remote has a vault; create one on this machine first',
  '本地和远端都没有保险库，先在本机新建一个再同步': 'Neither local nor remote has a vault; create one on this machine first',
  本地没有保险库文件无法上传: 'No local vault file to upload',
  '本地没有保险库文件，无法上传': 'No local vault file to upload',
  上传后读不到本地文件: 'Cannot read the local file after upload',
  两边都没有变化: 'No changes on either side',
  远端原本没有保险库已上传: 'The remote had no vault; uploaded',
  '远端原本没有保险库，已上传': 'The remote had no vault; uploaded',
  '本地有改动，已上传': 'Local changes uploaded',
  '远端有更新的版本，已下载（旧库留在历史版本里）': 'A newer version was on the remote; downloaded (the old vault stays in snapshots)',
  '远端已经有保险库，本地从未同步过。请选择以哪一边为准——这一步不会自动决定':
    'The remote already has a vault and this device has never synced. Choose which side wins — this is never decided automatically',
  '上次同步之后本地和远端都改过。直接覆盖任何一边都会丢数据，请先选方向':
    'Both local and remote changed since the last sync. Overwriting either side would lose data; choose a direction first',
  '目录地址必须以 https:// 或 http:// 开头': 'Directory URL must start with https:// or http://',
  'http 地址需要显式允许明文传输': 'http URLs require explicitly allowing plaintext transport',
  还没有密码无法测试连接: 'No password saved yet; cannot test the connection',
  '还没有密码，无法测试连接': 'No password saved yet; cannot test the connection',
  连接成功: 'Connection succeeded',
  上一次同步还没完成: 'The previous sync has not finished yet',
  '地址无效：': 'Invalid URL: ',
  '远端要求 HTTPS。若这是内网自建服务，请在设置里显式允许明文 HTTP':
    'The remote requires HTTPS. For a self-hosted LAN service, explicitly allow plaintext HTTP in settings',
  '认证失败，请检查用户名与应用密码': 'Authentication failed; check the username and app password',

  /* ---- Git 仓库同步 ---- */
  保存的令牌不是合法文本: 'Saved token is not valid text',
  'Git 同步未配置完整：需要仓库地址与分支': 'Git sync is not fully configured: repository URL and branch are required',
  还没有保存访问令牌请先在Git同步设置里填写: 'No access token saved yet; fill it in under Git sync settings first',
  '还没有保存访问令牌，请先在 Git 同步设置里填写': 'No access token saved yet; fill it in under Git sync settings first',
  仓库里还没有保险库文件无法下载: 'There is no vault file in the repository to download',
  '仓库里还没有保险库文件，无法下载': 'There is no vault file in the repository to download',
  本地与仓库里的保险库没有变化: 'Neither the local vault nor the repository vault changed',
  '仓库原本没有保险库，已上传并生成第一个版本（README.md 与更新记录已一并生成）':
    'The repository had no vault; uploaded and created the first version (README.md and change log generated together)',
  '本地有改动，已上传并生成新版本（README.md 与更新记录已同步更新）':
    'Local changes uploaded as a new version (README.md and change log updated together)',
  '仓库里有更新的版本，已下载（旧库留在历史版本里）': 'A newer version was in the repository; downloaded (the old vault stays in snapshots)',
  '仓库里已经有保险库，本地从未连过这个仓库。请选择以哪一边为准——这一步不会自动决定':
    'The repository already has a vault and this device has never connected to it. Choose which side wins — this is never decided automatically',
  '上次同步之后本地和仓库里都改过。直接覆盖任何一边都会丢数据，请先选方向':
    'Both local and repository changed since the last sync. Overwriting either side would lose data; choose a direction first',
  还没有访问令牌无法测试连接: 'No access token saved yet; cannot test the connection',
  '还没有访问令牌，无法测试连接': 'No access token saved yet; cannot test the connection',
  版本号格式不对: 'Invalid version format',
  这个版本里没有保险库文件无法恢复: 'That version contains no vault file and cannot be restored',
  '这个版本里没有保险库文件，无法恢复': 'That version contains no vault file and cannot be restored',
  仓库地址不能为空: 'Repository URL cannot be empty',
  '仓库地址必须以 https:// 开头（GitCode 形如 https://gitcode.com/<用户>/<仓库>.git，GitHub 形如 https://github.com/<用户>/<仓库>.git）':
    'Repository URL must start with https:// (GitCode: https://gitcode.com/<user>/<repo>.git, GitHub: https://github.com/<user>/<repo>.git)',
  '仓库地址不完整：应包含主机名与仓库路径': 'Incomplete repository URL: it must include a host and a repository path',
  '仓库地址里不要带用户名或令牌：令牌请填在下方单独一栏':
    'Do not put a username or token in the repository URL; enter the token in the separate field below',
  仓库地址里不能有空格: 'Repository URL cannot contain spaces',
  分支名不能为空: 'Branch name cannot be empty',
  分支名太长: 'Branch name is too long',
  分支名不符合Git规则: 'Branch name does not follow Git rules',
  '分支名不符合 Git 规则': 'Branch name does not follow Git rules',
  '分支名只能包含字母、数字与 / - _ .': 'Branch name may only contain letters, digits and / - _ .',
  仓库内文件路径不能为空: 'Path inside the repository cannot be empty',
  仓库内文件路径要以文件名结尾: 'Path inside the repository must end with a file name',
  仓库内文件路径不合法: 'Invalid path inside the repository',
  仓库内文件路径含控制字符: 'Path inside the repository contains control characters',
  '本地与仓库里都没有保险库：先在本机新建一个再同步': 'Neither local nor repository has a vault; create one on this machine first',
  读不到本地保险库文件: 'Cannot read the local vault file',
  还没有填写访问令牌: 'Access token is not filled in yet',
  '找不到 git 命令：请先安装 Git for Windows 并加入 PATH': 'git command not found: install Git for Windows and add it to PATH',
  '仓库不存在或没有权限：请确认这是私有仓库的 https 地址，且令牌属于有权限的账号':
    'Repository does not exist or access is denied: check that it is the https URL of a private repository and the token belongs to an account with access',
  远端没有这个分支: 'The remote does not have this branch',
  '远端有更新的提交，本次推送被拒绝；请重新同步并处理冲突':
    'The remote has newer commits and the push was rejected; sync again and resolve the conflict',
  没有可提交的改动: 'Nothing to commit',
  仓库文档路径不能与保险库文件路径相同: 'Repository document path cannot equal the vault file path',

  /* ---- 浏览器桥 / Native host ---- */
  请先填入扩展ID: 'Enter an extension ID first',
  '请先填入扩展 ID': 'Enter an extension ID first',
  '扩展 ID 是 32 个 a–p 的字母，可在 chrome://extensions 的扩展卡片上看到':
    'An extension ID is 32 letters from a to p, shown on the extension card at chrome://extensions',
  至少填一个扩展ID: 'Enter at least one extension ID',
  '至少填一个扩展 ID': 'Enter at least one extension ID',
  '读不到 %LOCALAPPDATA%，无法确定 native host 放哪': 'Cannot read %LOCALAPPDATA%, so the native host location is unknown',
  仅支持Windows: 'Windows only',
  '仅支持 Windows': 'Windows only',

  /* ---- 热键 / 剪贴板 / DPAPI ---- */
  热键已生效: 'Hotkey is active',
  还没注册热键: 'No hotkey registered yet',
  热键不能为空: 'Hotkey cannot be empty',
  只支持一个非修饰键: 'Only one non-modifier key is supported',
  '缺少要按的键，例如 Ctrl+Shift+Space': 'Missing the key to press, e.g. Ctrl+Shift+Space',
  '至少需要一个修饰键（Ctrl / Shift / Alt / Win）': 'At least one modifier is required (Ctrl / Shift / Alt / Win)',
  系统事件线程还没起来: 'System event thread is not running yet',
  系统事件线程已退出: 'System event thread has exited',
  等待热键注册结果超时: 'Timed out waiting for the hotkey registration result',
  '热键注册失败：该组合已被其它程序占用，换一个试试':
    'Hotkey registration failed: the combination is taken by another program; try another one',
  剪贴板写入失败: 'Failed to write to the clipboard',
  剪贴板被其他程序占用: 'The clipboard is in use by another program',
  当前平台未实现: 'Not implemented on this platform',
  'DPAPI 解密失败（换过 Windows 账号或配置文件被拷到别的机器）':
    'DPAPI decryption failed (Windows account changed or the profile was copied to another machine)',
  当前平台不支持DPAPI: 'DPAPI is not supported on this platform',
  '当前平台不支持 DPAPI': 'DPAPI is not supported on this platform',

  /* ---- Windows Hello ---- */
  '已配置 Windows Hello（PIN 或生物识别）': 'Windows Hello is configured (PIN or biometrics)',
  '这台电脑还没配置 Windows Hello，请先在「设置 → 账户 → 登录选项」里设置 PIN':
    'Windows Hello is not set up on this PC; set a PIN under Settings → Accounts → Sign-in options first',
  '未检测到可用的 Hello 设备': 'No usable Windows Hello device detected',
  '系统策略已禁用 Windows Hello': 'Windows Hello is disabled by system policy',
  'Hello 设备正忙，稍后再试': 'Windows Hello device is busy; try again later',
  'Windows Hello 当前不可用': 'Windows Hello is currently unavailable',
  '当前平台不支持 Windows Hello': 'Windows Hello is not supported on this platform',
  '已取消 Windows Hello 验证': 'Windows Hello verification was cancelled',
  'Windows Hello 验证未通过': 'Windows Hello verification failed',
  'Hello 设备正忙，请稍后再试': 'Windows Hello device is busy; try again later',
  '还没有保险库，请先用主密码创建': 'No vault yet; create one with a master password first',
  '还没有保险库：请先用主密码创建，Windows Hello 只用于辅助登录':
    'No vault yet: create one with a master password first; Windows Hello only assists sign-in',
  '尚未开启 Windows Hello 解锁': 'Windows Hello unlock is not enabled',
  'Hello 材料已损坏或属于其他 Windows 账户，请用主密码解锁后重新开启':
    'Windows Hello material is corrupted or belongs to another Windows account; unlock with the master password and enable it again',
  'Hello 材料属于另一份保险库，请用主密码解锁后重新开启':
    'Windows Hello material belongs to another vault; unlock with the master password and enable it again',
  'Hello 材料格式异常，请重新开启': 'Windows Hello material has an invalid format; enable it again',
  '主密码已修改，Windows Hello 需要重新开启才能真正解锁':
    'The master password changed; re-enable Windows Hello to use it for unlock',
  'Hello 保存的密钥已失效，请用主密码解锁后重新开启':
    'The key saved for Windows Hello is no longer valid; unlock with the master password and enable it again',

  /* ---- 安全体检 ---- */
  使用了公开字典里的常见口令: 'Uses a common password from public wordlists',
  '与其他条目只差几个字符（同根词干），改一处就能猜到另一处':
    'Differs from another entry by only a few characters (same stem); changing one reveals the other',
  '网站使用明文 HTTP，密码可能在传输途中被截获': 'The site uses plaintext HTTP; the password could be intercepted in transit',

  /* ---- 浏览器桥返回给扩展的错误 ---- */
  '凭据不匹配，请重启桌面端后重试': 'Credentials do not match; restart the desktop app and try again',
  状态锁失效: 'State lock failed',
  保险库尚未加载: 'Vault is not loaded',
  '保险库已锁定，请在 Vaultine 桌面端解锁': 'Vault is locked; unlock it in the Vaultine desktop app',
  '只支持 http / https 页面': 'Only http / https pages are supported',
  该站点请求过于频繁请稍后再试: 'Too many requests for this site; try again later',
  '该站点请求过于频繁，请稍后再试': 'Too many requests for this site; try again later',
  条目不存在: 'Entry does not exist',
  '该条目不属于当前网站，已拒绝填充': 'This entry does not belong to the current site; filling was refused',
  该条目不属于当前网站: 'This entry does not belong to the current site',
  该条目没有配置验证码: 'This entry has no authenticator configured',
  生成过于频繁请稍后再试: 'Too many generation requests; try again later',
  '生成过于频繁，请稍后再试': 'Too many generation requests; try again later',
  密码为空未提交保存: 'Password is empty; nothing was saved',
  '密码为空，未提交保存': 'Password is empty; nothing was saved',
  '已有一个保存请求正在桌面端等待确认': 'A save request is already waiting for confirmation in the desktop app',
  '桌面端窗口不可用，无法确认保存': 'Desktop window unavailable; cannot confirm the save',
  等待确认失败: 'Failed to wait for confirmation',
  用户取消了保存: 'You cancelled the save',
  '等待确认超时，请重新在浏览器里点保存': 'Timed out waiting for confirmation; click Save in the browser again',
  保险库已锁定: 'Vault is locked',
  '桌面端未运行，请先启动 Vaultine': 'The desktop app is not running; start Vaultine first',
  桌面端没有响应: 'The desktop app did not respond',
  连接超时: 'Connection timed out',
  消息过长: 'Message too long',
}

type Rule = [RegExp, (...groups: string[]) => string]

/** 翻译复合消息（错误文本里嵌套的中文原因）。 */
function trRaw(text: string): string {
  return translateBackendMessage(text)
}

/** 合并摘要："新增 1、更新 2" / "没有差异" → 英文。 */
function trMergeSummary(text: string): string {
  if (text === '没有差异') return 'no differences'
  return text
    .split('、')
    .map((part) => {
      const m = part.match(/^(新增|更新|删除|恢复|冲突副本) (\d+)$/)
      if (!m) return part
      const words: Record<string, string> = {
        新增: 'added',
        更新: 'updated',
        删除: 'deleted',
        恢复: 'revived',
        冲突副本: 'conflict copies',
      }
      return `${words[m[1]]} ${m[2]}`
    })
    .join(', ')
}

const RULES: Rule[] = [
  [/^保险库文件不存在：([\s\S]+)$/, (p) => `Vault file not found: ${p}`],
  [/^保险库文件已存在：([\s\S]+)$/, (p) => `Vault file already exists: ${p}`],
  [/^文件格式非法：([\s\S]+)$/, (p) => `Invalid file format: ${trRaw(p)}`],
  [/^找不到条目：([\s\S]+)$/, (p) => `Entry not found: ${p}`],
  [/^IO 错误：([\s\S]+)$/, (p) => `I/O error: ${p}`],
  [/^数据解析失败：([\s\S]+)$/, (p) => `Failed to parse data: ${p}`],
  [/^不支持的格式版本：?([\s\S]+)$/, (p) => `Unsupported format version: ${p}`],
  [/^头部 JSON 解析失败：([\s\S]+)$/, (p) => `Failed to parse header JSON: ${p}`],
  [/^尝试过于频繁，请等待 (\d+) 秒后再试$/, (s) => `Too many attempts; try again in ${s} s`],
  [/^([\s\S]+)（连续失败，请等待 (\d+) 秒后再试）$/, (msg, s) => `${trRaw(msg)} (too many consecutive failures; try again in ${s} s)`],
  [/^检查线程失败：([\s\S]+)$/, (e) => `Check thread failed: ${e}`],
  [/^不支持的导出格式：([\s\S]+)$/, (f) => `Unsupported export format: ${f}`],
  [/^找不到文件：([\s\S]+)$/, (p) => `File not found: ${p}`],
  [/^读取失败（导出文件需要 UTF-8 编码）：([\s\S]+)$/, (e) => `Read failed (export files must be UTF-8): ${e}`],
  [/^上传前读取远端失败，为免覆盖远端上一版，已中止：([\s\S]+)$/, (e) => `Reading the remote before upload failed; upload aborted to avoid overwriting the last remote version: ${e}`],
  [/^远端版本留底失败，已中止上传：([\s\S]+)$/, (e) => `Failed to archive the remote version; upload aborted: ${e}`],
  [/^两边都改过，已自动合并：([\s\S]+)$/, (s) => `Both sides changed; auto-merged: ${trMergeSummary(s)}`],
  [/^自动同步间隔只能是 (.+) 分钟其中之一$/, (c) => `Auto-sync interval must be one of ${c} minutes`],
  [/^已恢复到版本 ([\s\S]+)，并在仓库里生成了一个新版本$/, (s) => `Restored to version ${s} and created a new version in the repository`],
  [/^最多放行 (\d+) 个扩展——三个浏览器各一个就够了$/, (n) => `At most ${n} extensions can be allowed — one per browser is enough`],
  [/^找不到 vaultine-bridge\.exe（([\s\S]+)）。安装包会把它装在主程序旁边，绿色版请连同它一起解压。$/, (p) => `vaultine-bridge.exe not found (${p}). The installer places it next to the main program; portable users should extract it together.`],
  [/^建目录 ([\s\S]+) 失败：([\s\S]+)$/, (d, e) => `Failed to create directory ${d}: ${e}`],
  [/^写 manifest 失败：([\s\S]+)$/, (e) => `Failed to write manifest: ${e}`],
  [/^三个浏览器都没注册成功（([\s\S]*)）$/, (f) => `Registration failed for all three browsers (${f.split('；').map(trRaw).join('; ')})`],
  [/^打开键失败，错误码 ([\s\S]+)$/, (c) => `Failed to open key, error code ${c}`],
  [/^写值失败，错误码 ([\s\S]+)$/, (c) => `Failed to write value, error code ${c}`],
  [/^删除键失败，错误码 ([\s\S]+)$/, (c) => `Failed to delete key, error code ${c}`],
  [/^「([\s\S]+)」写法不对：\+ 两边都要有键名$/, (raw) => `Invalid hotkey "${raw}": both sides of + must have a key name`],
  [/^不认识的键：([\s\S]+)$/, (k) => `Unknown key: ${k}`],
  [/^([\s\S]+) 没能注册：可能被其它程序占用了$/, (spec) => `${spec} could not be registered: another program may be using it`],
  [/^([\s\S]+)；已保留原来的 ([\s\S]+)$/, (e, last) => `${trRaw(e)}; kept the previous ${last}`],
  [/^热键注册失败：系统拒绝了这次注册（([\s\S]+)）$/, (e) => `Hotkey registration failed: the system rejected it (${e})`],
  [/^取随机数失败：([\s\S]+)$/, (e) => `Failed to obtain random bytes: ${e}`],
  [/^DPAPI 加密失败：([\s\S]+)$/, (e) => `DPAPI encryption failed: ${e}`],
  [/^无法查询 Windows Hello 状态：([\s\S]+)$/, (e) => `Failed to query Windows Hello status: ${e}`],
  [/^拿不到窗口句柄：([\s\S]+)$/, (e) => `Cannot get window handle: ${e}`],
  [/^等待 Hello 结果失败：([\s\S]+)$/, (e) => `Failed to wait for Windows Hello result: ${e}`],
  [/^保存 Hello 材料失败：([\s\S]+)$/, (e) => `Failed to save Windows Hello material: ${e}`],
  [/^删除 Hello 材料失败：([\s\S]+)$/, (e) => `Failed to delete Windows Hello material: ${e}`],
  [/^强度不足：(\d+) 位、约 (\d+) bit$/, (n, bits) => `Weak: ${n} chars, about ${bits} bits`],
  [/^与另外 (\d+) 个条目重复使用同一密码$/, (n) => `Same password reused on ${n} other entries`],
  [/^上次更新于 (\d+) 天前$/, (d) => `Last updated ${d} days ago`],
  [/^这个 JSON 读不动：([\s\S]+)$/, (e) => `Cannot parse this JSON: ${e}`],
  [/^entries 结构和预期不符：([\s\S]+)$/, (e) => `entries structure does not match the expected format: ${e}`],
  [/^一次最多导入 (\d+) 条，这份文件有 (\d+) (条|行)$/, (max, n, unit) => `At most ${max} items can be imported at once; this file has ${n} ${unit === '行' ? 'rows' : 'items'}`],
  [/^这是加密过的导出文件[\s\S]*$/, () => 'This is an encrypted export (Bitwarden ".json (encrypted)" or a Vaultine .vault). Export an unencrypted copy first: in Bitwarden choose the plain ".json" or ".csv" export, not the password-protected one.'],
  [/^地址无效：([\s\S]+)$/, (e) => `Invalid URL: ${e}`],
  [/^只支持 http \/ https，当前是：([\s\S]+)$/, (p) => `Only http / https is supported; got: ${p}`],
  [/^连不上远端：([\s\S]+)$/, (e) => `Cannot reach the remote: ${e}`],
  [/^服务端返回 (\d+)：([\s\S]*)$/, (status, body) => `Server returned ${status}: ${body}`],
  [/^初始化 TLS 失败：([\s\S]+)$/, (e) => `TLS initialization failed: ${e}`],
  [/^泄露库返回 HTTP (\d+)$/, (c) => `Breach database returned HTTP ${c}`],
  [/^连不上泄露库：([\s\S]+)$/, (e) => `Cannot reach the breach database: ${e}`],
  [/^读取泄露库响应失败：([\s\S]+)$/, (e) => `Failed to read the breach database response: ${e}`],
  [/^启动 git 失败：([\s\S]+)$/, (e) => `Failed to start git: ${e}`],
  [/^([\s\S]+) 认证失败：请检查访问令牌是否有效、是否勾选了仓库读写权限，以及仓库地址是否填对$/, (provider) => `${provider} authentication failed: check that the access token is valid, has repository read/write permission, and the repository URL is correct`],
  [/^创建本地仓库目录失败：([\s\S]+)$/, (e) => `Failed to create the local repository directory: ${e}`],
  [/^创建仓库内目录失败：([\s\S]+)$/, (e) => `Failed to create a directory in the repository: ${e}`],
  [/^写入本地镜像失败：([\s\S]+)$/, (e) => `Failed to write the local mirror: ${e}`],
  [/^写入仓库文档失败：([\s\S]+)$/, (e) => `Failed to write repository documents: ${e}`],
  [/^请求无法解析：([\s\S]+)$/, (e) => `Request could not be parsed: ${e}`],
  [/^请求格式错误：([\s\S]+)$/, (e) => `Invalid request format: ${e}`],
  [/^无法连接桌面端（([\s\S]+)）。请确认 Vaultine 已启动。$/, (e) => `Cannot connect to the desktop app (${e}). Make sure Vaultine is running.`],
  [/^写入桌面端失败：([\s\S]+)$/, (e) => `Failed to write to the desktop app: ${e}`],
  [/^桌面端回包无法解析：([\s\S]+)$/, (e) => `Cannot parse the desktop app response: ${e}`],
  [/^读取桌面端响应失败：([\s\S]+)$/, (e) => `Failed to read the desktop app response: ${e}`],
  [/^消息长度 (\d+) 超过上限 (\d+)$/, (len, max) => `Message length ${len} exceeds the limit ${max}`],
  [/^启动 git 失败/gi, (e) => `Failed to start git: ${e}`],
]

const CJK = /[\u4e00-\u9fff]/

/** 把后端返回的中文消息翻译为当前界面语言（仅英文模式生效；未命中规则原样返回）。 */
export function translateBackendMessage(msg: string): string {
  if (!msg || getLang() !== 'en' || !CJK.test(msg)) return msg
  const exact = EXACT[msg]
  if (exact) return exact
  for (const [re, fn] of RULES) {
    const m = msg.match(re)
    if (m) return fn(...m.slice(1))
  }
  return msg
}
