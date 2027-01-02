#Requires -Version 7.0
<#
.SYNOPSIS
    构建 Microsoft Store 用的 EXE 安装包（离线 WebView2 + 可选代码签名）。

.DESCRIPTION
    使用 src-tauri/tauri.microsoftstore.conf.json 叠加默认配置：
      - bundle.windows.webviewInstallMode = offlineInstaller（安装时不再联网下载 WebView2）
      - 仍由 NSIS 产出 setup.exe，支持 /S 静默安装

    发布到 Microsoft Store 前必须配置代码签名证书：
      $env:VAULTINE_SIGN_PFX = 'C:\path\cert.pfx'
      $env:VAULTINE_SIGN_PFX_PASSWORD = '...'
    未配置时脚本仍会产出未签名包（仅用于本地验证），并给出警告。

    产物：
      release\Vaultine-Desktop-<ver>-win-x64-store-setup.exe
      release\SHA256SUMS.txt（重算该目录下全部 Vaultine 资产）

.PARAMETER SkipBuild
    跳过 cargo / tauri 构建，直接把 build\target\release\bundle\nsis 现有安装包复制到 release。
    仅用于调试脚本，正式出包不要使用。

.EXAMPLE
    pwsh -NoProfile -File scripts\build-store.ps1
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$buildDir = Join-Path $root 'build'
$releaseDir = Join-Path $root 'release'
$historyDir = Join-Path $releaseDir 'history'
$storeConfigRel = 'src-tauri\tauri.microsoftstore.conf.json'
$storeConfig = Join-Path $root $storeConfigRel

function Step($msg) { Write-Host "`n== $msg" -ForegroundColor Cyan }
function Ok($msg) { Write-Host "  [完成] $msg" -ForegroundColor Green }
function Note($msg) { Write-Host "  $msg" -ForegroundColor DarkGray }
function Warn($msg, $detail) {
    Write-Host "  [注意] $msg" -ForegroundColor Yellow
    if ($detail) { Write-Host "         $detail" -ForegroundColor Yellow }
}
function Fail($msg, $detail) {
    Write-Host "  [失败] $msg" -ForegroundColor Red
    if ($detail) { Write-Host "         $detail" -ForegroundColor Red }
    exit 1
}

function Find-Tool([string]$name, [string]$fallback) {
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    if ($fallback -and (Test-Path -LiteralPath $fallback)) { return $fallback }
    return $null
}

# ---- 本地工具链回退（与 preflight.ps1 保持一致；CI 上直接走 PATH）----
$mingw = 'E:\AZE-BlackCore-Agent\16-Tools\xpack-tools\xpack-mingw-w64-gcc-15.2.0-2\bin'
if (Test-Path -LiteralPath $mingw) { $env:PATH = "$mingw;$env:PATH" }
if (Test-Path -LiteralPath 'C:\Software\rust\cargo') { $env:CARGO_HOME = 'C:\Software\rust\cargo' }
if (Test-Path -LiteralPath 'C:\Software\rust\rustup') { $env:RUSTUP_HOME = 'C:\Software\rust\rustup' }
# 本机若存在已知可用的 Rust 工具链，优先用它并把目录放到 PATH 最前，
# 避免 PATH 里残留的失效链接让 Tauri CLI 找不到 cargo。
$cargoFallback = 'C:\Software\rust\cargo\bin\cargo.exe'
if (Test-Path -LiteralPath $cargoFallback) {
    $cargo = $cargoFallback
    $cargoDir = Split-Path -Parent $cargo
    if (($env:PATH -split ';') -notcontains $cargoDir) { $env:PATH = "$cargoDir;$env:PATH" }
} else {
    $cargo = Find-Tool 'cargo' $null
}
$npx = Find-Tool 'npx.cmd' 'C:\Software\nodejs\npx.cmd'
if (-not $npx) { $npx = Find-Tool 'npx' $null }
if (-not $cargo) { Fail '找不到 cargo：请先安装 Rust 工具链' }
if (-not $npx) { Fail '找不到 npx：请先安装 Node.js' }

$env:CARGO_TARGET_DIR = Join-Path $buildDir 'target'
$ver = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
$outName = "Vaultine-Desktop-$ver-win-x64-store-setup.exe"
$outPath = Join-Path $releaseDir $outName
$bridge = Join-Path $buildDir 'target\release\vaultine-bridge.exe'
$appExe = Join-Path $buildDir 'target\release\vaultine.exe'

New-Item -ItemType Directory -Force -Path $releaseDir, $historyDir | Out-Null

Step '校验 Microsoft Store 配置'
if (-not (Test-Path -LiteralPath $storeConfig)) { Fail "缺少 $storeConfigRel" }
$storeCfg = Get-Content -LiteralPath $storeConfig -Raw | ConvertFrom-Json
$mode = $storeCfg.bundle.windows.webviewInstallMode
if (-not $mode -or $mode.type -ne 'offlineInstaller') {
    Fail "商店配置必须使用 offlineInstaller：$storeConfigRel" 'Microsoft Store EXE/MSI 要求安装过程离线，不能在线下载 WebView2'
}
$baseCfg = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
if (@($baseCfg.bundle.targets) -notcontains 'nsis') {
    Fail 'tauri.conf.json 的 bundle.targets 必须包含 nsis'
}
Ok "webviewInstallMode = offlineInstaller（silent = $($mode.silent)），目标格式 nsis"

$pfx = $env:VAULTINE_SIGN_PFX
$signEnabled = -not [string]::IsNullOrWhiteSpace($pfx) -and (Test-Path -LiteralPath $pfx)
if (-not [string]::IsNullOrWhiteSpace($pfx) -and -not $signEnabled) {
    Fail "VAULTINE_SIGN_PFX 指向的文件不存在：$pfx"
}
if ($signEnabled) {
    Ok "已配置代码签名证书：$pfx"
} else {
    Warn '未配置 VAULTINE_SIGN_PFX：将产出未签名商店安装包' 'Microsoft Store EXE/MSI 认证要求安装器及内部所有 PE 文件使用 CA 代码签名证书签名；未签名包不能通过商店审核'
}

if (-not $SkipBuild) {
    Step '构建浏览器桥'
    if (-not (Test-Path -LiteralPath $bridge)) {
        Push-Location -LiteralPath $root
        try {
            & $cargo build -p vault_bridge --release
            if ($LASTEXITCODE -ne 0) { Fail 'cargo build -p vault_bridge --release 失败' }
        }
        finally { Pop-Location }
    } else {
        Note "复用已有产物：$bridge"
    }

    if ($signEnabled) {
        Step '签名浏览器桥（提前签名，确保被打进安装包）'
        & pwsh -NoProfile -File (Join-Path $PSScriptRoot 'sign-windows.ps1') $bridge
        if ($LASTEXITCODE -ne 0) { Fail '签名 vaultine-bridge.exe 失败' }
    }

    Step '构建 Microsoft Store 安装包（离线 WebView2）'
    $tmpCfg = Join-Path ([System.IO.Path]::GetTempPath()) "vaultine-store-sign-$([guid]::NewGuid().ToString('N')).json"
    try {
        $tauriArgs = @('tauri', 'build', '--bundles', 'nsis', '--config', $storeConfigRel)
        if ($signEnabled) {
            $signScript = Join-Path $PSScriptRoot 'sign-windows.ps1'
            $signCfg = [ordered]@{
                bundle = [ordered]@{
                    windows = [ordered]@{
                        signCommand = [ordered]@{
                            cmd = 'pwsh'
                            args = @('-NoProfile', '-File', $signScript, '%1')
                        }
                    }
                }
            }
            $signCfg | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $tmpCfg -Encoding utf8
            $tauriArgs += @('--config', $tmpCfg)
        }

        Push-Location -LiteralPath $root
        try {
            & $npx @tauriArgs
            $buildCode = $LASTEXITCODE
        }
        finally { Pop-Location }
        if ($buildCode -ne 0) { Fail 'tauri build（Microsoft Store 配置）失败' }
    }
    finally {
        if (Test-Path -LiteralPath $tmpCfg) { Remove-Item -LiteralPath $tmpCfg -Force -ErrorAction SilentlyContinue }
    }
} else {
    Note '已指定 -SkipBuild：跳过编译与 Tauri 打包'
}

Step '收集商店安装包'
$nsisDir = Join-Path $buildDir 'target\release\bundle\nsis'
$expectedSetup = Join-Path $nsisDir "Vaultine_${ver}_x64-setup.exe"
$setup = if (Test-Path -LiteralPath $expectedSetup) {
    Get-Item -LiteralPath $expectedSetup
} else {
    Warn "未找到按版本命名的安装包 $expectedSetup，回退到最新的 *-setup.exe"
    Get-ChildItem -LiteralPath $nsisDir -Filter '*-setup.exe' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
}
if (-not $setup) {
    Fail "找不到 NSIS 安装包（$nsisDir）" '先构建商店安装包，不要加 -SkipBuild'
}

# 旧版本商店包归档到 history，release 根目录只保留当前版本
Get-ChildItem -LiteralPath $releaseDir -File -Filter 'Vaultine-Desktop-*-store-setup.exe' -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -notmatch [regex]::Escape("-$ver-") } |
    ForEach-Object {
        Move-Item -LiteralPath $_.FullName -Destination (Join-Path $historyDir $_.Name) -Force
        Note "归档旧商店包：$($_.Name)"
    }

Copy-Item -LiteralPath $setup.FullName -Destination $outPath -Force
$hash = (Get-FileHash -LiteralPath $outPath -Algorithm SHA256).Hash
Ok ("{0}  {1:N0} 字节  SHA256 {2}" -f $outName, (Get-Item -LiteralPath $outPath).Length, $hash)

Step '校验签名'
if ($signEnabled) {
    $targets = @(
        @{ Name = 'vaultine.exe'; Path = $appExe },
        @{ Name = 'vaultine-bridge.exe'; Path = $bridge },
        @{ Name = $outName; Path = $outPath }
    )
    foreach ($t in $targets) {
        if (-not (Test-Path -LiteralPath $t.Path)) { Fail "缺少待校验文件：$($t.Path)" }
        $sig = Get-AuthenticodeSignature -LiteralPath $t.Path
        if ($sig.Status -eq 'NotSigned' -or -not $sig.SignerCertificate) {
            Fail "未签名：$($t.Name)" '请确认证书有效，并检查 Tauri signCommand 是否被调用'
        }
        if ($sig.Status -ne 'Valid') {
            Fail "$($t.Name) 签名状态不是 Valid：$($sig.Status)" 'Microsoft Store 要求证书链受信任且带有效时间戳；请检查代码签名证书与时间戳服务'
        }
        Ok "$($t.Name) 已签名：$($sig.SignerCertificate.Subject)"
    }
} else {
    Warn '跳过签名校验（未配置证书）'
}

Step 'SHA256SUMS.txt'
$assets = Get-ChildItem -LiteralPath $releaseDir -File |
    Where-Object { $_.Name -match '^Vaultine-.+\.(exe|zip)$' } |
    Sort-Object Name
if (-not $assets) { Fail 'release\ 下没有任何 Vaultine 资产' }
$lines = foreach ($a in $assets) {
    "$((Get-FileHash -LiteralPath $a.FullName -Algorithm SHA256).Hash)  $($a.Name)"
}
Set-Content -LiteralPath (Join-Path $releaseDir 'SHA256SUMS.txt') -Value $lines -Encoding ASCII
$lines | ForEach-Object { Note $_ }

Write-Host ''
Write-Host 'Microsoft Store 安装包构建完成。' -ForegroundColor Green
if (-not $signEnabled) {
    Write-Host '提醒：当前包未签名，不能用于提交 Microsoft Store 认证；请配置 VAULTINE_SIGN_PFX 后重跑。' -ForegroundColor Yellow
}
