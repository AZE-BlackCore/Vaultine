#Requires -Version 7.0
<#
.SYNOPSIS
    把已经发布到 GitHub 的版本同步到 GitCode：分支、tag、Release 与资产一次做完。

.DESCRIPTION
    步骤（全部幂等，可重复执行）：

      1. 把本地 main 推到 GitCode（显式 refs/heads/main，不做 --all / --mirror）；
      2. tag 已存在就复用，不存在才推；
      3. Release 不存在则创建（标题与正文取自 CHANGELOG.md），已存在则更新说明；
      4. release\ 下的资产逐个上传，同名附件已存在则跳过。

    令牌只从环境变量 ATOMGIT_TOKEN 读取，用 `git -c url...insteadOf` 临时注入，
    不写入 .git/config、不落盘、不打印。GitCode API 为 v5：
    https://api.gitcode.com/api/v5/repos/{owner}/{repo}/releases

.PARAMETER Tag
    版本 tag，例如 v0.6.1。

.PARAMETER Owner
    仓库所属空间，默认 AZE-BlackCore。

.PARAMETER Repo
    仓库名，默认 Vaultine。

.PARAMETER AssetsDir
    待上传资产目录，默认仓库根下的 release。

.EXAMPLE
    $env:ATOMGIT_TOKEN = '***'
    pwsh -File scripts/sync-gitcode.ps1 -Tag v0.6.1
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$Owner = 'AZE-BlackCore',
    [string]$Repo = 'Vaultine',
    [string]$AssetsDir = 'release',
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

$root = Split-Path -Parent $PSScriptRoot
$apiBase = "https://api.gitcode.com/api/v5"
$webBase = 'https://gitcode.com'
$pushUrl = "$webBase/$Owner/$Repo.git"
$version = $Tag -replace '^v', ''

$token = $env:ATOMGIT_TOKEN
if ([string]::IsNullOrWhiteSpace($token)) { throw 'ATOMGIT_TOKEN 未设置，无法同步到 GitCode' }

$assetsRoot = Join-Path $root $AssetsDir
$summary = New-Object System.Collections.Generic.List[string]
function Step($msg) { Write-Host "`n== $msg" -ForegroundColor Cyan }
function Ok($msg) { Write-Host "  [完成] $msg" -ForegroundColor Green }
function Note($msg) { Write-Host "  $msg" -ForegroundColor DarkGray }
function Warn($msg) { Write-Host "  [注意] $msg" -ForegroundColor Yellow; $summary.Add("- [注意] $msg") }

function Invoke-GitCodeApi {
    param(
        [string]$Method,
        [string]$Path,
        $Body
    )
    $sep = if ($Path.Contains('?')) { '&' } else { '?' }
    $uri = "$apiBase$Path$sep" + 'access_token=' + [uri]::EscapeDataString($token)
    $params = @{
        Method      = $Method
        Uri         = $uri
        Headers     = @{ Accept = 'application/json' }
        TimeoutSec  = 120
        ErrorAction = 'Stop'
    }
    if ($null -ne $Body) {
        $params.ContentType = 'application/json; charset=utf-8'
        $params.Body = ($Body | ConvertTo-Json -Depth 5 -Compress)
    }
    Invoke-RestMethod @params
}

function Get-ReleaseOrNull {
    try {
        return Invoke-GitCodeApi -Method GET -Path "/repos/$Owner/$Repo/releases/$Tag"
    } catch {
        $status = 0
        if ($_.Exception.Response) { $status = [int]$_.Exception.Response.StatusCode }
        if ($status -eq 404) { return $null }
        throw "查询 GitCode Release 失败（HTTP $status）：$($_.Exception.Message)"
    }
}

# ---------------------------------------------------------------- 1. 推分支
Step "推送 main 到 GitCode"
$instead = "url.https://oauth2:$token@gitcode.com/.insteadOf=https://gitcode.com/"
if ($DryRun) {
    Note 'DryRun：跳过 git push refs/heads/main'
} else {
    git -c $instead push $pushUrl 'refs/heads/main:refs/heads/main'
    if ($LASTEXITCODE -ne 0) { throw '推送 main 到 GitCode 失败' }
    Ok 'main 已同步'
}

# ---------------------------------------------------------------- 2. 推 tag
Step "同步 tag $Tag"
$remoteTag = (git -c $instead ls-remote $pushUrl "refs/tags/$Tag") -join ''
if ($remoteTag) {
    $remoteSha = ($remoteTag -split '\s+')[0]
    $localSha = (git rev-parse "$Tag" 2>$null)
    if ($LASTEXITCODE -eq 0 -and $localSha -and $localSha.Trim() -eq $remoteSha) {
        Ok "tag $Tag 已存在且指向同一对象"
    } else {
        Warn "GitCode 上的 $Tag 已存在（$remoteSha），与本地不同，保留远端不动"
    }
} elseif ($DryRun) {
    Note "DryRun：跳过 git push refs/tags/$Tag"
} else {
    # 用 ${Tag}：写成 "$Tag:refs..." 时 PowerShell 会把 "$Tag:refs" 当成作用域/驱动器变量，展开成空串。
    git -c $instead push $pushUrl "refs/tags/${Tag}:refs/tags/${Tag}"
    if ($LASTEXITCODE -ne 0) { throw "推送 tag $Tag 到 GitCode 失败" }
    Ok "tag $Tag 已推送"
}

# ---------------------------------------------------------------- 3. Release
Step '创建或更新 GitCode Release'
$notesDir = Join-Path ([System.IO.Path]::GetTempPath()) "vaultine-notes-$([guid]::NewGuid().ToString('N'))"
pwsh -NoProfile -File (Join-Path $PSScriptRoot 'release-notes.ps1') -Version $version -OutDir $notesDir | Out-Null
$title = (Get-Content -LiteralPath (Join-Path $notesDir 'title.txt') -Raw).Trim()
$notes = (Get-Content -LiteralPath (Join-Path $notesDir 'notes.md') -Raw).Trim()

$release = Get-ReleaseOrNull
if ($null -eq $release) {
    $body = [ordered]@{
        tag_name         = $Tag
        name             = $title
        body             = $notes
        target_commitish = 'main'
        release_status   = 'latest'
    }
    if ($DryRun) {
        Note ('DryRun：POST /releases ' + ($body | ConvertTo-Json -Compress))
    } else {
        $release = Invoke-GitCodeApi -Method POST -Path "/repos/$Owner/$Repo/releases" -Body $body
        Ok "已创建 Release $Tag（$title）"
    }
} else {
    $body = [ordered]@{
        tag_name = $Tag
        name     = $title
        body     = $notes
    }
    try {
        if ($DryRun) {
            Note ('DryRun：PATCH /releases/' + $Tag + ' ' + ($body | ConvertTo-Json -Compress))
        } else {
            $release = Invoke-GitCodeApi -Method PATCH -Path "/repos/$Owner/$Repo/releases/$Tag" -Body $body
            Ok "已更新 Release $Tag 的标题与说明"
        }
    } catch {
        Warn "Release $Tag 已存在，但更新说明失败（$($_.Exception.Message)），继续上传资产"
        $release = Get-ReleaseOrNull
    }
}

# ---------------------------------------------------------------- 4. 资产
Step '上传发布资产'
$existing = @()
if ($release -and $release.assets) { $existing = @($release.assets | ForEach-Object { $_.name }) }

$files = @(Get-ChildItem -LiteralPath $assetsRoot -File |
    Where-Object { $_.Extension -in @('.exe', '.zip') -or $_.Name -eq 'SHA256SUMS.txt' } |
    Sort-Object Name)
if ($files.Count -eq 0) { throw "$assetsRoot 下没有可上传的资产" }

$uploaded = 0
$skipped = 0
foreach ($file in $files) {
    if ($existing -contains $file.Name) {
        Note "已存在，跳过：$($file.Name)"
        $skipped++
        continue
    }
    $encoded = [uri]::EscapeDataString($file.Name)
    $slot = Invoke-GitCodeApi -Method GET -Path "/repos/$Owner/$Repo/releases/$Tag/upload_url?file_name=$encoded"
    if (-not $slot.url) { throw "没有拿到 $($file.Name) 的上传地址" }

    $headers = @{}
    $contentType = 'application/octet-stream'
    foreach ($prop in $slot.headers.PSObject.Properties) {
        if ($prop.Name -ieq 'Content-Type') { $contentType = [string]$prop.Value } else { $headers[$prop.Name] = [string]$prop.Value }
    }
    if ($DryRun) {
        Note "DryRun：会上传 $($file.Name)（$([math]::Round($file.Length / 1KB, 1)) KB）→ $($slot.url)"
        $skipped++
        continue
    }
    Invoke-WebRequest -Method Put -Uri $slot.url -InFile $file.FullName -Headers $headers `
        -ContentType $contentType -TimeoutSec 300 -ErrorAction Stop | Out-Null
    Write-Host "  [上传] $($file.Name)（$([math]::Round($file.Length / 1KB, 1)) KB）" -ForegroundColor Green
    $uploaded++
}

$final = Get-ReleaseOrNull
$names = @($final.assets | ForEach-Object { $_.name })
$releaseUrl = "$webBase/$Owner/$Repo/releases/tag/$Tag"
Ok "资产：新上传 $uploaded 个，跳过 $skipped 个，GitCode 现有 $($names.Count) 个"
$summary.Add("- 资产：新上传 $uploaded 个，跳过 $skipped 个")
$summary.Add("- Release：$releaseUrl")

Remove-Item -LiteralPath $notesDir -Recurse -Force -ErrorAction SilentlyContinue

if ($env:GITHUB_STEP_SUMMARY) {
    $md = @('', '### GitCode 同步结果', '') + $summary + @('')
    Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value ($md -join "`n") -Encoding utf8
}
Write-Host "`nGitCode Release：$releaseUrl" -ForegroundColor Cyan
