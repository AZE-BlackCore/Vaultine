# Windows Hello 快速解锁 · 方案（v1.0）

> 版本：2026-12-07 · 对应提交：Windows Hello 解锁
> 相关文件：`src-tauri/src/hello.rs`、`src-tauri/src/dpapi.rs`、`src/components/SettingsModal.tsx`、`src/components/LockScreen.tsx`

## 一、目标与非目标

**目标**：锁屏时用指纹 / 人脸 / PIN 代替主密码，把「每次开库都要敲一长串主密码」这件事降成一次触控。

**非目标**（明确不做，避免被误读成「更安全」）：

- 不替代主密码。主密码仍是唯一的、可跨设备重建密钥的依据；Hello 材料只是一份「本机本账户可用的副本」。
- 不改变保险库文件格式。`.vault` 的头部、KDF 参数、AEAD 密文都不动。
- 不做「记住密码自动登录」之类的功能扩张。

## 二、两个必须分开看的问题

| 问题 | 手段 | 说明 |
|---|---|---|
| 怎么确认「是本人」 | `UserConsentVerifier` | 系统弹出的 Hello 对话框，指纹 / 人脸 / PIN |
| 密钥放哪儿 | Windows DPAPI | 绑定当前 Windows 账户，落盘为密文 |

两者缺一不可：只做验证不存密钥，解锁时还是得跑 Argon2；只存密钥不验证，等于把库的钥匙挂在墙上。

## 三、为什么必须走 interop（三个坑，都是实测踩出来的）

### 3.1 桌面进程不能用 `RequestVerificationAsync`

`UserConsentVerifier.RequestVerificationAsync(message)` 是 UWP 用法。Win32 桌面进程调它，系统找不到「当前应用窗口」，直接失败。必须用 interop 接口：

```
IUserConsentVerifierInterop::RequestVerificationForWindowAsync(HWND, HSTRING, REFIID, void**)
GUID: 39E050C3-4E74-441A-8DC0-B81104DF949C
```

`HWND` 从 `tauri::WebviewWindow::hwnd()` 取。

### 3.2 这个接口是 WinRT 接口，vtable 前 6 槽不是你的方法

`windows` crate 不生成 interop 接口，`#[windows::core::interface]` 宏也不支持返回 `IAsyncOperation` 的方法（只处理同步返回值）。所以按 COM vtable 手工调。布局必须是：

```
[0] QueryInterface
[1] AddRef
[2] Release
[3] GetIids            ← IInspectable
[4] GetRuntimeClassName
[5] GetTrustLevel
[6] RequestVerificationForWindowAsync
```

**漏掉 IInspectable 那三槽的后果**：调用跳到 `GetIids` 上，参数全错位，进程直接消失（访问冲突终止，没有任何 panic 输出）。第一次实测就是这样崩的。

### 3.3 参数里必须带 `REFIID`

这是 async interop 的标准形状：方法不直接返回 `IAsyncOperation<T>*`，而是接受 `riid` 并按它输出 `void**`。少了这个参数会返回 `E_NOINTERFACE`（`0x80004002`）——看起来像「接口不存在」，其实是参数错位。

正确传参：

```rust
let iid = IAsyncOperation::<UserConsentVerificationResult>::IID;
(vt.request_verification_for_window_async)(interop, hwnd, msg_ptr, &iid, &mut op_raw);
```

### 3.4 还要注意的两件事

- **线程必须初始化 WinRT**：`op.join()` 会阻塞到用户按完指纹，不能放在 UI 线程（界面会冻住）。命令写成 `async fn`，用 `spawn_blocking` 跑，线程里先 `RoInitialize(RO_INIT_MULTITHREADED)`，结束后 `RoUninitialize`。不初始化会拿到 `CO_E_NOTINITIALIZED`，表现成「Hello 不可用」。
- **`windows` 0.62 把异步接口挪到了 `windows-future`**：`IAsyncOperation` 从这里取；等待方法是 `join()`（`get()` 已不存在）。`CheckAvailability` 也只剩 `CheckAvailabilityAsync`。

## 四、材料格式（`%APPDATA%\io.vaultine.desktop\hello.secret`）

DPAPI 加密后的二进制，明文是：

```json
{
  "v": 1,
  "salt": "<文件头里的 salt，Base64>",
  "key": "<32 字节文件密钥，hex>",
  "vault": "<建立材料时的库文件绝对路径>",
  "created_at": 1765000000000
}
```

三个字段各有用途，缺一不可：

- `salt`：判断材料是否还属于当前这份库。**改主密码会换 salt 与密钥**，旧材料必须失效。
- `vault`：同一台机器上可能存在多份库（比如 `VAULTINE_VAULT_PATH` 指到测试库），材料不能串库。
- `key`：解锁时直接用它 AEAD 解密，**不重新跑 Argon2**（这是「快速」的全部来源）。

不存主密码，不存明文密码，不存任何可用于在其他设备重建密钥的材料。

## 五、流程图

```
开启（需先解锁）
  用户输入主密码 → Rust 校验 → 取文件密钥
        ↓
  spawn_blocking: Hello 对话框（绑 HWND）→ Verified
        ↓
  DPAPI 加密 {v,salt,key,vault,created_at} → hello.secret

解锁（锁屏）
  点「使用 Windows Hello 解锁」
        ↓
  spawn_blocking: Hello 对话框 → Verified
        ↓
  读 hello.secret → DPAPI 解密 → 校验 v / vault 路径 / salt
        ↓
  Vault::open_with_key(key)  ← AEAD 解密，密钥不对就失败
        ↓
  写入 AppState，清空主密码节流
```

**顺序不能反**：先验人、再解密材料。没确认身份就把密钥解出来放内存，等于 Hello 白做。

## 六、失效与降级

| 情况 | 结果 | 处理 |
|---|---|---|
| 改过主密码 | salt 变了 → `stale` | 改密成功后 Rust 侧主动删材料，并提示「需重新开启」 |
| 换了库文件（同步下载 / 回滚历史版本） | vault/salt 不匹配 → `stale` | 提示用主密码解锁后重新开启 |
| 材料被拷到别的 Windows 账户 | DPAPI 解不开 → `stale` | 同上 |
| 用户取消对话框 | `cancelled` | 不提示错误，退回输入主密码 |
| 机器没配 Hello | 按钮不显示 | 设置项里说明「请先在 Windows 设置里配置 PIN」 |
| 材料文件被删 | `not_enabled` | 按钮自动收掉 |

主密码永远是兜底路径：任何 `stale` / `can't` 都能用主密码解锁，然后重新开启。

## 七、失败码（前端按 code 分支）

| code | 含义 |
|---|---|
| `not_enabled` | 还没开启 Hello 解锁 |
| `stale` | 材料失效（改过主密码 / 换过库 / 换了账户） |
| `cancelled` | 用户取消 |
| `denied` | 验证未通过（重试次数用尽） |
| `unavailable` | Hello 不可用（未配置 / 策略禁用 / 无设备） |
| `busy` | Hello 设备正忙 |
| `wrong_password` | 开启时主密码不正确 |
| `no_vault` / `failed` | 其它 |

## 八、安全边界（必须写进产品文案）

**Hello 挡的是「别人坐到这台电脑前」，挡不住「本账户里的恶意软件」。**

原因很直接：DPAPI 的密钥由 Windows 账户的登录凭据派生，同账户下任何进程都能调 `CryptUnprotectData` 解开 `hello.secret`，完全绕过 Hello 提示。所以：

- 它不提升「库被攻破」时的安全性，只提升「人离开座位 / 电脑被顺手打开」时的体验与门槛。
- 设备丢失且 Windows 账户本身是弱口令时，风险显著上升——攻击者可以先破 Windows 登录，再解 DPAPI。
- 保险库文件本身的保护强度不变：仍然是 Argon2id + ChaCha20-Poly1305，仍然与主密码绑定。

**默认关闭**，且只在主密码校验通过后允许开启。这是有意的：一个「点了就开」的开关会让用户误以为库变安全了。

## 九、验收清单

- [x] `Vault::open_with_key` 用错误密钥必须失败（不打开空库）
- [x] `Vault::open_with_key` 用正确密钥能打开并读到条目
- [x] `key_copy` 在锁定态返回 `Locked`（而不是零值密钥）
- [x] DPAPI 往返：密文 ≠ 明文；篡改一字节后解密失败
- [x] 材料落盘是密文（文件里搜不到明文 salt）
- [x] 材料损坏 / 版本号不认识 → 当「未开启」处理，不 panic
- [x] `hello_status` 在真机返回 `available: true`（本机 Goodix 指纹）
- [x] 点「开启」能弹出系统 Hello 对话框（`CredentialUIBroker` 窗口出现）
- [ ] **真机完成一次 Verified → 写材料 → 锁屏 Hello 解锁**（需本人按指纹，见下）
- [x] 改主密码后材料被删除，UI 提示需重新开启（代码路径，未跑真机）
- [x] 前端 `tsc --noEmit` 通过，`vite build` 通过
- [x] `cargo test -p vault_core -p vault_crypto -p vault_bridge -p vault_sync` 全绿
- [x] `cargo test -p vaultine --lib` 6 项通过（DPAPI 2 + Hello 材料 4）

**关于最后一项未勾**：Hello 验证需要真人在系统对话框上按指纹或输 PIN，无法自动化。验证做到「对话框确实弹出且进程在等待」为止，最后一步留给本人操作。