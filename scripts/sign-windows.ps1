#Requires -Version 7.0
<#
.SYNOPSIS
    供 Tauri signCommand 调用的 Windows 代码签名脚本。

.DESCRIPTION
    读取环境变量：
      VAULTINE_SIGN_PFX              PFX 证书路径（不设置时跳过签名，退出码仍为 0）
      VAULTINE_SIGN_PFX_PASSWORD     PFX 密码（可空）
      VAULTINE_SIGN_TIMESTAMP_URL    时间戳服务地址（默认 http://timestamp.digicert.com）

    Tauri 会在命令行参数里用实际文件路径替换 `%1`，因此本脚本只接收一个位置参数。
    仅对 PE 文件（.exe / .dll / .msi / .sys）调用 signtool；其他扩展名直接跳过。
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Path
)

$ErrorActionPreference = 'Stop'

$pfx = $env:VAULTINE_SIGN_PFX
if ([string]::IsNullOrWhiteSpace($pfx) -or -not (Test-Path -LiteralPath $pfx)) {
    Write-Host "[sign] 未配置 VAULTINE_SIGN_PFX，跳过签名：$Path"
    exit 0
}

if (-not (Test-Path -LiteralPath $Path)) {
    Write-Host "[sign] 待签名文件不存在：$Path" -ForegroundColor Red
    exit 1
}

$ext = [System.IO.Path]::GetExtension($Path).ToLowerInvariant()
if ($ext -notin @('.exe', '.dll', '.msi', '.sys')) {
    Write-Host "[sign] 非 PE 文件，跳过：$Path"
    exit 0
}

function Find-SignTool {
    $cmd = Get-Command 'signtool.exe' -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $bases = @(
        [Environment]::GetFolderPath('ProgramFilesX86'),
        $env:ProgramFiles
    ) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    foreach ($base in $bases) {
        $kits = Join-Path $base 'Windows Kits\10\bin'
        if (-not (Test-Path -LiteralPath $kits)) { continue }
        $candidate = Get-ChildItem -LiteralPath $kits -Filter 'signtool.exe' -Recurse -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($candidate) { return $candidate.FullName }
    }
    return $null
}

$signtool = Find-SignTool
if (-not $signtool) {
    Write-Host '[sign] 找不到 signtool.exe，请安装 Windows SDK Signing Tools' -ForegroundColor Red
    exit 1
}

$timestamp = if ([string]::IsNullOrWhiteSpace($env:VAULTINE_SIGN_TIMESTAMP_URL)) {
    'http://timestamp.digicert.com'
} else {
    $env:VAULTINE_SIGN_TIMESTAMP_URL
}
$password = $env:VAULTINE_SIGN_PFX_PASSWORD

$signArgs = @('sign', '/fd', 'SHA256', '/td', 'SHA256', '/tr', $timestamp, '/f', $pfx)
if (-not [string]::IsNullOrEmpty($password)) {
    $signArgs += @('/p', $password)
}
$signArgs += $Path

Write-Host "[sign] signtool sign $Path"
& $signtool @signArgs
if ($LASTEXITCODE -ne 0) {
    Write-Host "[sign] 签名失败（exit $LASTEXITCODE）：$Path" -ForegroundColor Red
    exit $LASTEXITCODE
}
Write-Host "[sign] 已签名：$Path"
exit 0
