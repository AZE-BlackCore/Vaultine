#Requires -Version 7.0
<#
.SYNOPSIS
    Vaultine 发版前检查（一条命令跑完所有门禁）。

.DESCRIPTION
    依次执行：
      1. 版本号一致性（package.json / tauri.conf.json / src-tauri/Cargo.toml /
         extension/manifest.json / extension/manifest.firefox.json）
      2. 前端：tsc --noEmit + vite build
      3. Rust 单元测试（在 build-test 下，不复用 build-debug 增量产物）
      4. release 编译并断言零告警
      5. 依赖漏洞扫描：cargo audit + npm audit（官方源）
      6. exe 签名状态（未签名只告警，不失败）
      7. 可选：打包便携版并生成 SHA-256
      8. Microsoft Store 配置（离线 WebView2 + 构建脚本存在）

.PARAMETER SkipTests
    跳过 Rust 单测（仅调试脚本时用）。

.PARAMETER SkipAudit
    跳过依赖扫描（离线环境用，正式发版不要跳）。

.PARAMETER Pack
    打包 release\Vaultine-<版本>-win-x64-portable.zip 并重写 SHA256SUMS.txt。

.EXAMPLE
    pwsh -File scripts\preflight.ps1
    pwsh -File scripts\preflight.ps1 -Pack
#>
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$SkipAudit,
    [switch]$Pack
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

# ---- 工具链 ----
# 优先用 PATH 里的工具。下面的固定路径只在本机生效（这台机器的 cargo / node 没进 PATH），
# 换机器时只要工具在 PATH 中，这段回退逻辑不会参与。
function Find-Tool([string]$name, [string]$fallback) {
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    if ($fallback -and (Test-Path -LiteralPath $fallback)) { return $fallback }
    throw "找不到 $name：请先安装，或把它加入 PATH"
}

$cargo = Find-Tool 'cargo' 'C:\Software\rust\cargo\bin\cargo.exe'
$node = Find-Tool 'node' 'C:\Software\nodejs\node.exe'
$npm = Find-Tool 'npm' 'C:\Software\nodejs\npm.cmd'
# cargo-audit 是可选依赖：缺失时只告警，不中断流程
$audit = $null
try { $audit = Find-Tool 'cargo-audit' 'C:\Software\rust\cargo\bin\cargo-audit.exe' } catch { }

# 本机专属的链接器与 rustup 目录，存在才生效
$mingw = 'E:\AZE-BlackCore-Agent\16-Tools\xpack-tools\xpack-mingw-w64-gcc-15.2.0-2\bin'
if (Test-Path -LiteralPath $mingw) { $env:PATH = "$mingw;$env:PATH" }
if (Test-Path -LiteralPath 'C:\Software\rust\cargo') { $env:CARGO_HOME = 'C:\Software\rust\cargo' }
if (Test-Path -LiteralPath 'C:\Software\rust\rustup') { $env:RUSTUP_HOME = 'C:\Software\rust\rustup' }

$script:failed = 0
$script:warned = 0

function Ok($msg) { Write-Host "  [通过] $msg" -ForegroundColor Green }
function Bad($msg, $detail) {
    Write-Host "  [失败] $msg" -ForegroundColor Red
    if ($detail) { Write-Host "         $detail" -ForegroundColor DarkGray }
    $script:failed++
}
function Warn($msg, $detail) {
    Write-Host "  [注意] $msg" -ForegroundColor Yellow
    if ($detail) { Write-Host "         $detail" -ForegroundColor DarkGray }
    $script:warned++
}
function Section($title) { Write-Host "`n== $title" -ForegroundColor Cyan }

# ---------------------------------------------------------------- 1. 版本号
Section '1/8 版本号一致性'
$pkgVer = (Get-Content -LiteralPath "$root\package.json" -Raw | ConvertFrom-Json).version
$tauriCfg = Get-Content -LiteralPath "$root\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json
$tauriVer = $tauriCfg.version
$cargoVer = (
    Select-String -LiteralPath "$root\src-tauri\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"'
).Matches[0].Groups[1].Value
Write-Host "  package.json=$pkgVer  tauri.conf.json=$tauriVer  Cargo.toml=$cargoVer"
if ($pkgVer -eq $tauriVer -and $tauriVer -eq $cargoVer) {
    Ok '三处版本号一致'
} else {
    Bad '版本号不一致，发版前必须统一'
}
$version = $pkgVer

# 扩展版本必须与桌面端一致：两端是一套产品一起发的，各自漂移会让用户看到
# 「桌面端 0.1.0 + 插件 0.3.0」这种对不上的组合，也没法在 README 里用一句话说清版本。
$extVer = (Get-Content -LiteralPath "$root\extension\manifest.json" -Raw | ConvertFrom-Json).version
Write-Host "  extension/manifest.json=$extVer（须与桌面端一致）"
if ($extVer -match '^\d+\.\d+\.\d+$') { Ok "扩展版本号 $extVer" } else { Bad "扩展版本号不是 X.Y.Z：$extVer" }
if ($extVer -eq $pkgVer) {
    Ok '扩展与桌面端版本号一致'
} else {
    Bad "扩展 $extVer 与桌面端 $pkgVer 不一致：同步改 package.json / tauri.conf.json / Cargo.toml / extension/manifest.json"
}

# Firefox 清单单独一份，pack.ps1 打包时会校验它与 manifest.json 一致；这里提前拦下来，
# 免得测试全绿、到打包阶段才失败。
$ffVer = (Get-Content -LiteralPath "$root\extension\manifest.firefox.json" -Raw | ConvertFrom-Json).version
Write-Host "  extension/manifest.firefox.json=$ffVer（须与桌面端一致）"
if ($ffVer -eq $pkgVer) {
    Ok 'Firefox 清单与桌面端版本号一致'
} else {
    Bad "Firefox 清单 $ffVer 与桌面端 $pkgVer 不一致：同步改 extension/manifest.firefox.json"
}

# ---------------------------------------------------------------- 2. 前端
Section '2/8 前端类型检查与构建'
Push-Location -LiteralPath $root
try {
    & $node '.\node_modules\typescript\bin\tsc' --noEmit
    if ($LASTEXITCODE -eq 0) { Ok 'tsc --noEmit' } else { Bad 'tsc --noEmit 有类型错误' }

    $buildOut = & $node '.\node_modules\vite\bin\vite.js' build 2>&1
    if ($LASTEXITCODE -eq 0) { Ok 'vite build' } else { Bad 'vite build 失败' ($buildOut | Select-Object -Last 5 | Out-String) }
    if ($buildOut -match 'warning') { Warn '前端构建有告警' (($buildOut | Select-String 'warning' | ForEach-Object { $_.Line }) -join '; ') }
}
finally { Pop-Location }

# ---------------------------------------------------------------- 3. Rust 测试
Section '3/8 Rust 单元测试（build-test）'
if ($SkipTests) {
    Warn '已按参数跳过'
} else {
    $env:CARGO_TARGET_DIR = "$root\build-test\target"
    Push-Location -LiteralPath "$root\src-tauri"
    try {
        # vaultine 这一包也要跑：热键写法解析、锁屏窗口这些系统相关逻辑的单测在这里面
        $testOut = & $cargo test -p vault_crypto -p vault_core -p vault_bridge -p vault_sync -p vaultine 2>&1
        $code = $LASTEXITCODE
        # 汇总形如 "test result: ok. 26 passed; 0 failed"
        $summary = ($testOut | Select-String 'test result:' | ForEach-Object { $_.Line.Trim() }) -join ' | '
        if ($code -eq 0) {
            Ok "cargo test 通过 — $summary"
        } else {
            Bad 'cargo test 未通过' (($testOut | Select-String 'FAILED|panicked|error\[' | Select-Object -First 5 | ForEach-Object { $_.Line }) -join '; ')
        }
    }
    finally { Pop-Location }
}

# ---------------------------------------------------------------- 4. release 编译
Section '4/8 release 编译（零告警）'
$env:CARGO_TARGET_DIR = "$root\build\target"
Push-Location -LiteralPath "$root\src-tauri"
try {
    $relOut = & $cargo build -p vaultine --release 2>&1
    if ($LASTEXITCODE -ne 0) {
        Bad 'release 编译失败' (($relOut | Select-String 'error' | Select-Object -First 5 | ForEach-Object { $_.Line }) -join '; ')
    } else {
        $warnLines = $relOut | Select-String '^warning' | ForEach-Object { $_.Line }
        if ($warnLines) { Bad "release 编译有 $($warnLines.Count) 条告警" ($warnLines -join '; ') } else { Ok 'release 编译通过，零告警' }
    }
}
finally { Pop-Location }
$exePath = "$root\build\target\release\vaultine.exe"
if (Test-Path -LiteralPath $exePath) {
    $exeInfo = Get-Item -LiteralPath $exePath
    Write-Host ("  产物：{0}  {1:N0} 字节  {2}" -f $exeInfo.Name, $exeInfo.Length, $exeInfo.LastWriteTime)
} else {
    Bad "找不到产物 $exePath"
}

# ---------------------------------------------------------------- 5. 依赖扫描
Section '5/8 依赖漏洞扫描'
if ($SkipAudit) {
    Warn '已按参数跳过（正式发版不要跳）'
} else {
    if (-not $audit) {
        Warn 'cargo-audit 未安装' 'cargo install cargo-audit --locked'
    } else {
        Push-Location -LiteralPath $root
        $auditJson = ''
        $auditNote = $null
        try {
            # Cargo.lock 在 workspace 根，必须在根目录跑，否则报 Couldn't load Cargo.lock。
            # 走临时文件而不是管道：进度和错误都写在 stderr 上，管道一合并 JSON 就废了。
            $tmp = Join-Path $env:TEMP "vaultine-audit-$PID.json"
            & $audit audit --json > $tmp 2>$null
            if (Test-Path -LiteralPath $tmp) { $auditJson = Get-Content -LiteralPath $tmp -Raw; Remove-Item -LiteralPath $tmp -Force }
            if (-not "$auditJson".Trim()) {
                # 从 GitHub 拉 advisory-db 失败（常见于网络受限），退回本地缓存
                & $audit audit --json --no-fetch > $tmp 2>$null
                if (Test-Path -LiteralPath $tmp) { $auditJson = Get-Content -LiteralPath $tmp -Raw; Remove-Item -LiteralPath $tmp -Force }
                if ("$auditJson".Trim()) {
                    $auditNote = 'advisory 数据库未能更新（拉取失败），本次使用本地缓存'
                }
            }
        }
        finally { Pop-Location }
        if ($auditNote) { Warn $auditNote '联网环境中重跑一次可确认最新结果' }

        $j = $null
        if ("$auditJson".Trim()) {
            try { $j = $auditJson | ConvertFrom-Json } catch { $j = $null }
        }
        if (-not $j) {
            Warn 'cargo-audit 没有返回结果' '通常是网络问题；确认 advisory-db 可访问后重跑'
        } else {
            if ($j.vulnerabilities.found) {
                Bad "cargo-audit 发现 $($j.vulnerabilities.count) 个漏洞" (
                    ($j.vulnerabilities.list | ForEach-Object { "$($_.package.name) $($_.advisory.id)" }) -join ', '
                )
            } else {
                Ok 'cargo-audit：无已知漏洞'
            }

            # unmaintained 等警告：要判断它是否真的进入 Windows 产物依赖图
            $maintainedWarn = @($j.warnings.unmaintained + $j.warnings.yanked + $j.warnings.unsound)
            $maintainedWarn = $maintainedWarn | Where-Object { $_ }
            if ($maintainedWarn.Count -eq 0) {
                Ok 'cargo-audit：无 unmaintained / yanked 警告'
            } else {
                Push-Location -LiteralPath $root
                try {
                    foreach ($w in $maintainedWarn) {
                        $crateName = $w.package.name
                        # 只看 Windows 产物这一个 target：per-target 依赖不进 exe
                        $treeOut = & $cargo tree -i $crateName --target x86_64-pc-windows-gnu 2>&1
                        $inGraph = -not ($LASTEXITCODE -ne 0 -or "$treeOut" -match 'nothing to print|nothing depends on')
                        $label = "$crateName $($w.package.version) $($w.advisory.id)"
                        if ($inGraph) {
                            Warn "依赖图内含告警 crate：$label" '需评估或替换'
                        } else {
                            Ok "告警 crate 不在 Windows 产物依赖图内：$label"
                        }
                    }
                }
                finally { Pop-Location }
            }
        }
    }

    Push-Location -LiteralPath $root
    try {
        # npmmirror 不实现 audit 接口，必须显式用官方源
        $npmOut = & $npm audit --omit=dev --registry=https://registry.npmjs.org --json 2>&1 | Out-String
        $npmJson = $null
        try { $npmJson = $npmOut | ConvertFrom-Json } catch { }
        if ($npmJson -and $npmJson.metadata) {
            $total = $npmJson.metadata.vulnerabilities.total
            if ($total -eq 0) { Ok 'npm audit：生产依赖 0 漏洞' } else { Bad "npm audit：生产依赖 $total 个漏洞" }
        } else {
            Warn 'npm audit 未返回可用结果' '检查网络或 --registry 参数'
        }
    }
    finally { Pop-Location }
}

# ---------------------------------------------------------------- 6. 签名
Section '6/8 代码签名'
if (Test-Path -LiteralPath $exePath) {
    $sig = Get-AuthenticodeSignature -LiteralPath $exePath
    if ($sig.Status -eq 'Valid') {
        Ok "已签名：$($sig.SignerCertificate.Subject)"
    } else {
        Warn "exe 未签名（$($sig.Status)）" '需要代码签名证书；有证书后执行：signtool sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 /f <pfx> /p <密码> Vaultine.exe'
        Write-Host "  当前替代手段：release\SHA256SUMS.txt 提供哈希校验" -ForegroundColor DarkGray
    }
}

# ---------------------------------------------------------------- 7. 打包
Section '7/8 打包'
if (-not $Pack) {
    Write-Host '  未指定 -Pack，跳过（需要打包时加 -Pack）' -ForegroundColor DarkGray
} else {
    # 打包逻辑集中在 pack.ps1：桌面端与插件端是两个独立资产，各自版本号、各自分发。
    # 这里只负责把桌面端打出来，插件端用 pack.ps1 -Target Extension。
    & (Join-Path $PSScriptRoot 'pack.ps1') -Target Desktop
    if ($LASTEXITCODE -ne 0) { Bad 'pack.ps1 打包失败' }
    Write-Host "  插件端单独打包：pwsh -File scripts\pack.ps1 -Target Extension" -ForegroundColor DarkGray
}

# ---------------------------------------------------------------- 8. 商店配置
Section '8/8 Microsoft Store 配置'
$storeCfgPath = "$root\src-tauri\tauri.microsoftstore.conf.json"
$storeBuildScript = "$root\scripts\build-store.ps1"
if (-not (Test-Path -LiteralPath $storeCfgPath)) {
    Bad '缺少 src-tauri/tauri.microsoftstore.conf.json' 'Microsoft Store 的 EXE/MSI 安装包必须离线安装 WebView2'
} else {
    try {
        $storeCfg = Get-Content -LiteralPath $storeCfgPath -Raw | ConvertFrom-Json
        $storeMode = $storeCfg.bundle.windows.webviewInstallMode
        if ($storeMode -and $storeMode.type -eq 'offlineInstaller' -and $storeMode.silent -eq $true) {
            Ok 'webviewInstallMode = offlineInstaller（silent）'
        } else {
            Bad 'Microsoft Store 配置的 webviewInstallMode 不是 offlineInstaller / silent=true'
        }
    } catch {
        Bad 'Microsoft Store 配置不是合法 JSON' $_.Exception.Message
    }
    if (Test-Path -LiteralPath $storeBuildScript) {
        Ok '存在 scripts/build-store.ps1'
    } else {
        Bad '缺少 scripts/build-store.ps1'
    }
}

# ---------------------------------------------------------------- 汇总
Write-Host ''
if ($script:failed -gt 0) {
    Write-Host "结果：$($script:failed) 项失败，$($script:warned) 项需注意 —— 不允许发版" -ForegroundColor Red
    exit 1
}
Write-Host "结果：全部通过（$($script:warned) 项需注意）" -ForegroundColor Green
exit 0