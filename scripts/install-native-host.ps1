# 注册 Vaultine 的 Native Messaging host。
#
# Chrome / Edge 只认注册表里登记的 manifest，且 manifest 里的 allowed_origins 必须写出
# 扩展的完整 ID——这是这道机制唯一的鉴权手段，写错就等于谁都能调这个 host。
#
# 用法：
#   .\install-native-host.ps1                    # 用 manifest.key 推出来的固定 ID（推荐）
#   .\install-native-host.ps1 -ExtensionId abcdefghijklmnopabcdefghijklmnop
#   .\install-native-host.ps1 -ExtensionId id1,id2 -BridgePath D:\path\vaultine-bridge.exe
#
# 卸载：.\uninstall-native-host.ps1

[CmdletBinding()]
param(
    # 扩展 ID。留空就从 extension/manifest.json 的 key 推导——那份 key 固定了扩展 ID，
    # 不用再开 chrome://extensions 抄。未打包且没有 key 的旧目录才需要手工传。
    [string[]]$ExtensionId = @(),

    # bridge 可执行文件位置。默认与安装包布局一致。
    [string]$BridgePath = (Join-Path $env:LOCALAPPDATA 'Vaultine\vaultine-bridge.exe'),

    # 只打印将要做的改动，不落盘、不写注册表
    [switch]$DryRun,

    # Firefox 的扩展标识（manifest.firefox.json 里 browser_specific_settings.gecko.id）。
    # Firefox 不认 allowed_origins，只认 allowed_extensions，所以它需要另一份 manifest。
    [string]$FirefoxId = 'vaultine@azeblackcore.local'
)

$HostName = 'io.vaultine.bridge'

function Test-ExtensionId([string]$id) {
    # Chrome 扩展 ID 是 32 个 a-p 的字母（由公钥哈希的十六进制映射而来）
    return $id -match '^[a-p]{32}$'
}

# 与浏览器同一套算法：SHA-256(公钥 DER) 取前 16 字节，每个半字节映射成 a-p
function Get-ExtensionIdFromManifest {
    $mp = Join-Path (Split-Path -Parent $PSScriptRoot) 'extension\manifest.json'
    if (-not (Test-Path -LiteralPath $mp)) { return $null }
    $key = (Get-Content -LiteralPath $mp -Raw | ConvertFrom-Json).key
    if (-not $key) { return $null }
    $der = [Convert]::FromBase64String($key)
    $sha = [System.Security.Cryptography.SHA256]::Create().ComputeHash($der)
    return -join ($sha[0..15] | ForEach-Object { [char](97 + ($_ -shr 4)); [char](97 + ($_ -band 15)) })
}

if ($ExtensionId.Count -eq 0) {
    $derived = Get-ExtensionIdFromManifest
    if (-not $derived) {
        throw '没有传 -ExtensionId，且 extension\manifest.json 里没有 key 可以推导扩展 ID'
    }
    $ExtensionId = @($derived)
}

foreach ($id in $ExtensionId) {
    if (-not (Test-ExtensionId $id)) {
        throw "扩展 ID 格式不对：$id（应为 32 个 a-p 的字母，可在 chrome://extensions 的扩展卡片上看到）"
    }
}

# 与桌面端同一套语义：归一化 → 去重 → 上限三个。
# 三个浏览器加载同一份 extension 目录时 ID 相同，去重后只剩一条；装在不同路径时才有三条。
$ExtensionId = @($ExtensionId | ForEach-Object { $_.Trim().ToLower() } | Select-Object -Unique)
if ($ExtensionId.Count -eq 0) { throw '至少要给一个扩展 ID' }
if ($ExtensionId.Count -gt 3) {
    throw "最多三个扩展 ID（Chrome / Edge / Chromium 各一个）；多写一条就等于多放行一个扩展"
}

if (-not (Test-Path -LiteralPath $BridgePath)) {
    throw "找不到 bridge 可执行文件：$BridgePath。先构建 crate vault_bridge，或改用 -BridgePath 指定。"
}

$manifestDir = Join-Path $env:LOCALAPPDATA 'Vaultine\native-host'
$manifestPath = Join-Path $manifestDir "$HostName.json"

$manifest = [ordered]@{
    name            = $HostName
    description     = 'Vaultine 浏览器桥：把扩展的请求转给桌面端'
    path            = (Resolve-Path -LiteralPath $BridgePath).Path
    type            = 'stdio'
    allowed_origins = @($ExtensionId | ForEach-Object { "chrome-extension://$_/" })
}

# 浏览器各自的注册表位置。Chromium 内核的都用同一套约定，只是根键不同。
$registryRoots = @(
    'HKCU:\Software\Google\Chrome\NativeMessagingHosts',
    'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts',
    'HKCU:\Software\Chromium\NativeMessagingHosts'
)

# Firefox 需要单独的 manifest 与注册位置：allowed_extensions 用的是 gecko id，
# 而且 Firefox 会拒收带 allowed_origins 的清单，两份必须分开写。
$ffManifestPath = Join-Path $manifestDir "$HostName.firefox.json"
$ffManifest = [ordered]@{
    name               = $HostName
    description        = 'Vaultine 浏览器桥：把扩展的请求转给桌面端'
    path               = (Resolve-Path -LiteralPath $BridgePath).Path
    type               = 'stdio'
    allowed_extensions = @($FirefoxId)
}
$ffRegistryRoot = 'HKCU:\Software\Mozilla\NativeMessagingHosts'

if ($DryRun) {
    Write-Output '--- DryRun：以下内容不会真的写入 ---'
    Write-Output "manifest: $manifestPath"
    Write-Output ($manifest | ConvertTo-Json -Depth 4)
    Write-Output "Firefox manifest: $ffManifestPath"
    Write-Output ($ffManifest | ConvertTo-Json -Depth 4)
    foreach ($root in $registryRoots) { Write-Output "注册表: $root\$HostName" }
    Write-Output "注册表: $ffRegistryRoot\$HostName"
    return
}

New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null
# manifest 必须是 UTF-8 无 BOM：带 BOM 时 Chrome 解析失败，且报错只说「格式无效」
$json = $manifest | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($manifestPath, $json, (New-Object System.Text.UTF8Encoding($false)))
$ffJson = $ffManifest | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($ffManifestPath, $ffJson, (New-Object System.Text.UTF8Encoding($false)))

$written = @()
foreach ($root in $registryRoots) {
    $key = Join-Path $root $HostName
    New-Item -Path $key -Force | Out-Null
    # 默认值（未命名值）必须用 '(default)' 这个名字来写
    Set-ItemProperty -Path $key -Name '(default)' -Value $manifestPath
    $written += $key
}

$ffKey = Join-Path $ffRegistryRoot $HostName
New-Item -Path $ffKey -Force | Out-Null
Set-ItemProperty -Path $ffKey -Name '(default)' -Value $ffManifestPath
$written += $ffKey

Write-Output "已写入 manifest：$manifestPath"
Write-Output "已写入 Firefox manifest：$ffManifestPath"
$written | ForEach-Object { Write-Output "已注册：$_" }
Write-Output ''
Write-Output "放行的扩展：$($ExtensionId -join ', ')（Chromium）；Firefox：$FirefoxId"
Write-Output '改完扩展 ID 或换了 bridge 路径后，重新跑一次本脚本；浏览器需要重启才会重新读注册表。'