#Requires -Version 7.0
<#
.SYNOPSIS
    从 CHANGELOG.md 里取某个版本的发布说明，生成 Release 标题与正文。

.DESCRIPTION
    版本标题约定写成三段：`## v0.6.1 · 自动化发布流水线 · 2027-01-01`。
    中间那段是给人看的版本名，会拼成 `Vaultine 0.6.1 · 自动化发布流水线`；
    只有两段（老格式 `## v0.6.0 · 2027-01-01`）时标题退化为 `Vaultine 0.6.0`。
    正文取该标题到下一条 `## ` 之间的内容；找不到该版本就用一句兜底说明。

.PARAMETER Version
    不带 v 的版本号，例如 0.6.1。

.PARAMETER OutDir
    输出目录，写 title.txt 与 notes.md。默认当前目录。

.EXAMPLE
    pwsh -File scripts/release-notes.ps1 -Version 0.6.1 -OutDir $env:RUNNER_TEMP
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Version,
    [string]$OutDir = (Get-Location).Path
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$changelogPath = Join-Path $root 'CHANGELOG.md'

$title = "Vaultine $Version"
$body = "Vaultine $Version 自动发布。"

if (Test-Path -LiteralPath $changelogPath) {
    $lines = Get-Content -LiteralPath $changelogPath -Encoding utf8
    $start = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^##\s+\[?v?' + [regex]::Escape($Version) + '\]?(\s|$)') { $start = $i; break }
    }
    if ($start -ge 0) {
        $heading = $lines[$start]
        $parts = ($heading -replace '^##\s+', '') -split '·' | ForEach-Object { $_.Trim() }
        $named = @($parts | Where-Object { $_ -and $_ -notmatch '^\[?v?[\d.]+\]?$' -and $_ -notmatch '^\d{4}-\d{2}-\d{2}$' })
        if ($named.Count -gt 0) { $title = "Vaultine $Version · $($named[0])" }

        $collected = New-Object System.Collections.Generic.List[string]
        for ($j = $start + 1; $j -lt $lines.Count; $j++) {
            if ($lines[$j] -match '^##\s') { break }
            $collected.Add($lines[$j])
        }
        $text = ($collected -join "`n").Trim()
        if ($text) { $body = $text }
    }
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$titlePath = Join-Path $OutDir 'title.txt'
$notesPath = Join-Path $OutDir 'notes.md'
[System.IO.File]::WriteAllText($titlePath, $title + "`n", [System.Text.UTF8Encoding]::new($false))
[System.IO.File]::WriteAllText($notesPath, $body + "`n", [System.Text.UTF8Encoding]::new($false))

Write-Host "标题：$title"
Write-Host "正文：$notesPath（$((Get-Content -LiteralPath $notesPath).Count) 行）"
