# Microsoft Store 上架（EXE / MSI 应用）

> 适用版本：v0.8.0+ · 相关配置：`src-tauri/tauri.microsoftstore.conf.json`、`scripts/build-store.ps1`、`scripts/sign-windows.ps1`、`.github/workflows/release.yml`
>
> 说明：Tauri 2 不原生输出 MSIX；本项目的桌面端通过 Microsoft Store 支持的 **EXE/MSI 应用** 类型提交，直接使用现有 NSIS 安装器，不改变安装形态，浏览器插件的 Native Messaging / HKCU 注册表逻辑保持可用。

## 一、产物与配置

| 项 | 值 |
|---|---|
| 产物文件名 | `Vaultine-Desktop-<ver>-win-x64-store-setup.exe`（位于 `release\`；仅配置代码签名证书时随 GitHub Release 发布，未配置时不构建、不发布） |
| 构建配置 | `src-tauri/tauri.microsoftstore.conf.json` 叠加在 `src-tauri/tauri.conf.json` 上 |
| WebView2 | `webviewInstallMode: offlineInstaller`（silent=true）：离线安装包，安装时不联网下载 WebView2，实测安装包约 287 MB |
| 安装器 | NSIS（`installMode: currentUser`，与普通版相同的 `nsis/hooks.nsh` 卸载清理钩子） |
| 静默安装参数 | `/S`（大写 S）；静默卸载参数 `/S` |
| 静默装/卸范围 | 当前用户，安装到 `%LOCALAPPDATA%\Vaultine`，不弹 UI |
| 代码签名 | 流水线检测到 `WINDOWS_CERTIFICATE` secret 时自动用 `signtool` 签名 `vaultine.exe`、`vaultine-bridge.exe`、`store-setup.exe` 及 Tauri 调用的所有 PE；未配置时跳过整个商店包构建，不发布未签名包 |

流水线顺序（`release.yml` 的 `build-package`）：

1. `npx tauri build --bundles nsis` 构建普通 NSIS 安装包；
2. `scripts/pack.ps1 -Target All` 产出普通安装包、绿色版与扩展包；
3. **仅当配置了 `WINDOWS_CERTIFICATE`**：`scripts/build-store.ps1` 用商店配置重新打包（增量编译），复制为 `release\Vaultine-Desktop-<ver>-win-x64-store-setup.exe`，重算 `release\SHA256SUMS.txt`；未配置证书时跳过此步并清除任何 `*-store-setup.exe`；
4. 后续的 `publish-github` / `sync-gitcode` 在已签名时自动带上该资产；未配置证书时 Release 中不包含也不发布未签名商店安装包。

## 二、GitHub Secrets（代码签名）

Microsoft Store 的 EXE/MSI 提交要求安装器以及安装器内部所有 PE 文件都用受信任 CA 签发的代码签名证书签名。

在仓库 Settings → Secrets and variables → Actions 中添加：

| Secret | 内容 |
|---|---|
| `WINDOWS_CERTIFICATE` | 代码签名证书 `.pfx` 的 Base64（可包含换行，工作流会去掉空白） |
| `WINDOWS_CERTIFICATE_PASSWORD` | `.pfx` 导出密码（无密码可留空） |

生成 Base64：

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes('C:\path\code-sign.pfx'))
```

证书要求：

- 由 Microsoft Trusted Root Program 内的 CA 签发，用途为 Code Signing；
- 私钥可导出为 PFX；
- 未配置 `WINDOWS_CERTIFICATE` 时流水线会输出 `::warning title=Unsigned Microsoft Store installer skipped::` 并跳过商店安装包构建，不产出、不上传、不发布未签名商店包；本地仍可手动运行 `build-store.ps1` 生成未签名包做安装验证，但不能用于商店提交。

可选环境变量（本地构建时用）：`VAULTINE_SIGN_TIMESTAMP_URL`，默认 `http://timestamp.digicert.com`。

## 三、本地构建

```powershell
# 可选：配置签名证书（不配置则出未签名包，仅用于本地验证）
$env:VAULTINE_SIGN_PFX = 'C:\path\code-sign.pfx'
$env:VAULTINE_SIGN_PFX_PASSWORD = 'pfx-password'

pwsh -NoProfile -File scripts\build-store.ps1
```

输出：

- `release\Vaultine-Desktop-<ver>-win-x64-store-setup.exe`
- `release\SHA256SUMS.txt`（已包含商店安装包的 SHA-256）

说明：

- 脚本会检查 `src-tauri/tauri.microsoftstore.conf.json` 的 `webviewInstallMode` 是否为 `offlineInstaller`，不是则直接失败；
- 配置了证书时，`build-store.ps1` 先用 `sign-windows.ps1` 签 `vaultine-bridge.exe`，再通过临时 Tauri 配置注入 `signCommand`（调用 `sign-windows.ps1`）让 Tauri 签名主程序与最终安装器；
- 构建完成后逐个校验 `vaultine.exe`、`vaultine-bridge.exe`、`store-setup.exe` 的 Authenticode 状态；配置了证书但签名状态不是 `Valid` 会直接失败；
- 首次使用 `offlineInstaller` 时 Tauri 会下载 WebView2 离线安装器（约 127 MB），CI 需要外网访问。

## 四、Partner Center 提交步骤

1. 登录 [Microsoft Partner Center](https://partner.microsoft.com/dashboard) → Apps and Games → **New product** → 选择 **EXE or MSI app** → 保留产品名 `Vaultine`（名称需与安装器 `productName` / 应用显示名一致）。
2. 填写产品信息（定价与可用性、属性、年龄分级；这些与扩展商店可复用现有文案与 `docs/edge-store/` 的图标/截图，桌面端截图建议用 0.8.0 实际界面另截）。
3. 进入 **Packages**：
   - 安装包地址填 GitHub Release 的版本化 HTTPS 直链，例如：
     `https://github.com/AZE-BlackCore/Vaultine/releases/download/v0.8.0/Vaultine-Desktop-0.8.0-win-x64-store-setup.exe`
   - 架构：`x64`
   - 静默安装参数：`/S`（如页面要求卸载参数，也填 `/S`）
   - **该 URL 必须指向提交后不再变化的二进制**：每次发新版都要用新版本号的新 URL，不能覆盖同名 Release 资产。
4. Store listing：填写描述、功能列表、隐私政策 URL（可使用仓库 `PRIVACY.md` / 网站隐私页）、支持联系方式，上传 300×300 商店 Logo、截图等素材。
5. 提交认证。认证通过前不要删除或覆盖对应 GitHub Release 的资产。

## 五、上架前检查清单

- [ ] `WINDOWS_CERTIFICATE` / `WINDOWS_CERTIFICATE_PASSWORD` 已配置，流水线日志中 `vaultine.exe` / `vaultine-bridge.exe` / `store-setup.exe` 均为 `Valid` 签名；
- [ ] `release\Vaultine-Desktop-<ver>-win-x64-store-setup.exe` 已随 GitHub Release 发布，且 `SHA256SUMS.txt` 包含其哈希；
- [ ] 在干净 Windows 沙箱/虚拟机实测静默安装：

  ```powershell
  .\Vaultine-Desktop-0.8.0-win-x64-store-setup.exe /S
  # 安装完成后启动桌面端、解锁、验证浏览器插件可连接
  # 卸载测试（设置 → 应用 → Vaultine → 卸载，或控制面板卸载）
  ```

- [ ] 安装过程离线可用（断网后运行安装器，确认 WebView2 由安装包内置提供，不再下载）；
- [ ] 版本号八处一致（`package.json` / `tauri.conf.json` / `Cargo.toml` / `README` / tag 与 Release / 关于页 / `CHANGELOG` / 资产名）；
- [ ] 商店安装包 URL 是版本化固定链接，未覆盖旧资产。

## 六、常见问题

**Q：为什么不出 MSIX？**
A：Tauri 2 不原生产出 MSIX；另外本项目浏览器插件依赖 HKCU 下的 Native Messaging 注册表项与 `%LOCALAPPDATA%\Vaultine` 路径，MSIX 默认的注册表/文件虚拟化会让外部浏览器看不到这些注册，需要额外改造和验证。商店自 2021 年起支持 EXE/MSI 应用提交，当前直接沿用 NSIS 更稳。

**Q：普通版和商店版有什么区别？**
A：普通版 NSIS 默认用 WebView2 Bootstrapper（在线引导，安装包 ~2 MB）；商店版用 `offlineInstaller`（实测约 287 MB，离线安装 WebView2），其余安装路径、数据目录与功能完全一致。

**Q：商店版更新怎么处理？**
A：每次版本发布都会生成新的版本化 GitHub Release 资产 URL；在 Partner Center 提交新版本时更新为新的 URL 即可（旧 URL 保持可访问不变）。
