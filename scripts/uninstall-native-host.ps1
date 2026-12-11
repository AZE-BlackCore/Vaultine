# 撤销 Native Messaging host 注册。只删本程序写进去的东西，不碰其他 host。

[CmdletBinding()]
param()

$HostName = 'io.vaultine.bridge'

$registryRoots = @(
    'HKCU:\Software\Google\Chrome\NativeMessagingHosts',
    'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts',
    'HKCU:\Software\Chromium\NativeMessagingHosts',
    'HKCU:\Software\Mozilla\NativeMessagingHosts'
)

foreach ($root in $registryRoots) {
    $key = Join-Path $root $HostName
    if (Test-Path -LiteralPath $key) {
        Remove-Item -LiteralPath $key -Recurse -Force
        Write-Output "已删除注册表项：$key"
    }
}

$manifestPath = Join-Path $env:LOCALAPPDATA "Vaultine\native-host\$HostName.json"
if (Test-Path -LiteralPath $manifestPath) {
    Remove-Item -LiteralPath $manifestPath -Force
    Write-Output "已删除 manifest：$manifestPath"
}

$ffManifestPath = Join-Path $env:LOCALAPPDATA "Vaultine\native-host\$HostName.firefox.json"
if (Test-Path -LiteralPath $ffManifestPath) {
    Remove-Item -LiteralPath $ffManifestPath -Force
    Write-Output "已删除 Firefox manifest：$ffManifestPath"
}

Write-Output '浏览器需要重启；插件那边会显示「桌面端未运行」，这是预期行为。'