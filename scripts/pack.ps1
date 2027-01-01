#Requires -Version 7.0
<#
.SYNOPSIS
    把桌面端和浏览器插件分别打包进 release\。两个包分开发，但版本号必须一致。

.DESCRIPTION
    桌面端（版本取自 package.json）
      Vaultine-Desktop-<ver>-win-x64-setup.exe    NSIS 安装包，取 build\target\release\bundle\nsis 的产物
      Vaultine-Desktop-<ver>-win-x64-portable.zip 绿色版：Vaultine.exe + vaultine-bridge.exe + README + CHANGELOG
                                                + docs\*.md + docs\screenshots\*.webp（开发期原始 png 不进包）

    插件端（版本取自 extension\manifest.json）
      Vaultine-Extension-<extver>.zip             扩展商店提交包（Edge Add-ons / Chrome Web Store）：
                                                 只含运行所需文件（manifest、后台/内容/弹窗脚本与样式、图标）
      Vaultine-Extension-<extver>-unpacked.zip    解压加载版：在商店包基础上附 native host 注册脚本与安装说明
      Vaultine-Extension-Firefox-<extver>.zip     Firefox 版（Manifest V2，解压 / 临时载入）

    为什么分成两个包：桌面端和插件的生命周期完全不同——桌面端是重量级 Rust 二进制、要过安装器实测，
    插件是纯前端文件、改一行就得让用户重新加载；合成一个包会让「插件只改了一行」也逼着重新发安装包，
    版本号也会互相绑架。分开打包后，各自按各自的节奏升版。

    两个包都只从 build\ 的产物打出（BUILD_DIR_RULES），写完包统一重算 release\SHA256SUMS.txt，
    并把**非当前版本**的旧包移进 release\history\（根目录只留本次发行的一份）。

.PARAMETER Target
    Desktop / Extension / All（默认 All）。

.PARAMETER SkipChecks
    跳过产物新鲜度检查（仅调试脚本时用）。

.EXAMPLE
    pwsh -File scripts\pack.ps1                 # 两个包都打
    pwsh -File scripts\pack.ps1 -Target Extension
#>
[CmdletBinding()]
param(
    [ValidateSet('Desktop', 'Extension', 'All')]
    [string]$Target = 'All',
    [switch]$SkipChecks
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$releaseDir = Join-Path $root 'release'
$historyDir = Join-Path $releaseDir 'history'
$buildDir = Join-Path $root 'build'

function Step($msg) { Write-Host "`n== $msg" -ForegroundColor Cyan }
function Ok($msg) { Write-Host "  [完成] $msg" -ForegroundColor Green }
function Note($msg) { Write-Host "  $msg" -ForegroundColor DarkGray }
function Fail($msg, $detail) {
    Write-Host "  [失败] $msg" -ForegroundColor Red
    if ($detail) { Write-Host "         $detail" -ForegroundColor Red }
    exit 1
}
function Warn($msg, $detail) {
    Write-Host "  [注意] $msg" -ForegroundColor Yellow
    if ($detail) { Write-Host "         $detail" -ForegroundColor Yellow }
}

New-Item -ItemType Directory -Force -Path $historyDir | Out-Null
$stamp = Get-Date -Format 'HHmmss'
$stage = Join-Path $buildDir "pack-stage-$stamp"

function New-ZipFromStage([string]$stageDir, [string]$zipPath) {
    if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    # Compress-Archive 会把目录本身也塞进去，所以传 * 而不是目录路径
    Compress-Archive -Path (Join-Path $stageDir '*') -DestinationPath $zipPath -CompressionLevel Optimal
}

# ------------------------------------------------------------------ 桌面端
function Pack-Desktop {
    Step '桌面端'

    $ver = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
    $exe = Join-Path $buildDir 'target\release\vaultine.exe'
    $bridge = Join-Path $buildDir 'target\release\vaultine-bridge.exe'
    foreach ($f in @($exe, $bridge)) {
        if (-not (Test-Path -LiteralPath $f)) {
            Fail "缺少构建产物：$f" '先在 build\target 下编译：cargo build --release -p vaultine -p vault_bridge'
        }
    }

    # NSIS 安装包由 tauri build --bundles nsis 产出，这里只搬运改名，不重复打包
    $nsis = Get-ChildItem -LiteralPath (Join-Path $buildDir 'target\release\bundle\nsis') -Filter '*-setup.exe' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $nsis) {
        Warn '没找到 NSIS 安装包' '需要时执行：$env:CARGO_TARGET_DIR="$PWD\build\target"; npx tauri build --bundles nsis'
    }

    # 绿色版里的 exe 优先从安装包里解出来：
    # tauri 会把 exe 里的 __TAURI_BUNDLE_TYPE_VAR_xxx__ 就地打成 NSS 再打包，随后又把
    # build\target 里那份还原成占位符。直接从 build\target 拷，绿色版就与安装包装出来的
    # 差 3 个字节（UNK vs NSS），核对哈希时天天误报。从安装包里取，两份资产才是同一份二进制。
    $patched = $null
    if ($nsis) {
        $sevenZip = @(
            (Join-Path $root '..\..\..\16-Tools\7zip\7z.exe'),
            'C:\Program Files\7-Zip\7z.exe',
            'C:\Program Files (x86)\7-Zip\7z.exe'
        ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if ($sevenZip) {
            $out = Join-Path $stage 'nsis-exe'
            New-Item -ItemType Directory -Force -Path $out | Out-Null
            # 不要按精确文件名抽：7z 的过滤器区分大小写，而安装包里的条目名是小写的
            # `vaultine.exe`，早先写成 'Vaultine.exe' 时静默抽了个空，绿色版又回退到 build\target
            # 那份占位符版本——问题被「差 3 字节」掩盖了整整一轮。这里先列目录再逐个匹配。
            & $sevenZip x $nsis.FullName "-o$out" '*.exe' -y *> $null
            $cand = Get-ChildItem -LiteralPath $out -Filter 'vaultine.exe' -File -ErrorAction SilentlyContinue |
                Select-Object -First 1
            if ($cand) {
                # 认标记不认文件名：抽出来的这份必须已经是 tauri 打过 NSS 补丁的版本，
                # 否则说明安装包本身就不是当前一次 bundle 出来的，宁可报警也不要悄悄发出去。
                $patchedText = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($cand.FullName))
                if ($patchedText.Contains('__TAURI_BUNDLE_TYPE_VAR_NSS__')) {
                    $patched = $cand.FullName
                }
                else {
                    Warn '安装包内嵌的 exe 没有 NSS 标记' '安装包可能是上一轮 bundle 的旧产物，建议重跑 tauri build 后再打包'
                }
            }
        }
        if (-not $patched) { Warn '没能从安装包里解出 exe，绿色版暂用 build\target 的版本' '两者的 bundle 类型标记不同，哈希会差 3 字节' }
    }
    $exeForPortable = if ($patched) { $patched } else { $exe }

    Note ("vaultine.exe        {0:N0} 字节  {1}" -f (Get-Item -LiteralPath $exe).Length, (Get-Item -LiteralPath $exe).LastWriteTime)
    if ($patched) { Note "绿色版 exe 取自安装包内嵌版本（与 setup 同字节）" }

    # bridge 与桌面端必须同时出现：插件端只负责发请求，真正握密码的是桌面端，
    # 少一个 bridge，扩展装上去也只能显示「桌面端未启动」。
    if (-not $SkipChecks) {
        if ((Get-Item -LiteralPath $bridge).LastWriteTime -lt (Get-Item -LiteralPath $exe).LastWriteTime.AddDays(-1)) {
            Warn 'vaultine-bridge.exe 比 vaultine.exe 老一天以上' '确认没漏编 vault_bridge'
        }
    }

    $desktopStage = Join-Path $stage 'desktop'
    New-Item -ItemType Directory -Force -Path $desktopStage | Out-Null
    Copy-Item -LiteralPath $exeForPortable -Destination (Join-Path $desktopStage 'Vaultine.exe')
    Copy-Item -LiteralPath $bridge -Destination (Join-Path $desktopStage 'vaultine-bridge.exe')
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $desktopStage
    # README 的文档索引里指向 CHANGELOG，包里缺它就成了死链
    $changelog = Join-Path $root 'CHANGELOG.md'
    if (Test-Path -LiteralPath $changelog) { Copy-Item -LiteralPath $changelog -Destination $desktopStage }

    # 绿色版只带对外文档：docs\*.md + 被 README 引用的 webp 截图。
    # 原始 png 是开发期抓帧（23 张 5.34 MB），进包只会让下载体积翻几倍，留在仓库里即可。
    $docsSrc = Join-Path $root 'docs'
    $docsStage = Join-Path $desktopStage 'docs'
    New-Item -ItemType Directory -Force -Path $docsStage | Out-Null
    # 内部计划类文档不进包：读者拿到的是产品说明，不是我们的开发排期
    $docMd = @(Get-ChildItem -LiteralPath $docsSrc -Filter '*.md' -File | Where-Object { $_.Name -notmatch '后续开发计划|路线图|版本发布计划|版本规划' })
    Copy-Item -Path $docMd.FullName -Destination $docsStage
    $shotsSrc = Join-Path $docsSrc 'screenshots'
    $shotsStage = Join-Path $docsStage 'screenshots'
    $webp = @(Get-ChildItem -LiteralPath $shotsSrc -Filter '*.webp' -File -ErrorAction SilentlyContinue)
    if ($webp.Count -gt 0) {
        New-Item -ItemType Directory -Force -Path $shotsStage | Out-Null
        Copy-Item -Path $webp.FullName -Destination $shotsStage
    }
    # 文档一变就要跟着重打资产（RELEASE_QUALITY_RULES Q6）：README 引用的图必须真的在包里
    $readmeText = Get-Content -LiteralPath (Join-Path $root 'README.md') -Raw
    # 只取带图片后缀的引用：README 里还有 `docs/screenshots/` 这种代码片段，不能当成文件名
    $refs = [regex]::Matches($readmeText, 'docs/screenshots/[A-Za-z0-9._-]+\.(webp|png|jpg|jpeg)') | ForEach-Object { $_.Value -replace '^docs/screenshots/', '' } | Sort-Object -Unique
    $missingShots = @($refs | Where-Object { -not (Test-Path -LiteralPath (Join-Path $shotsStage $_)) })
    if ($missingShots.Count -gt 0) {
        Fail ('README 引用的截图不在包里：' + ($missingShots -join ', ')) '检查 docs\screenshots\*.webp 是否生成，或改用已存在的文件名'
    }
    Note ("包内文档：{0} 篇 md / {1} 张 webp（{2:N0} 字节）" -f $docMd.Count, $webp.Count, (@($webp | Measure-Object Length -Sum).Sum))

    $readme = @"
Vaultine 桌面端 $ver（Windows x64 · 绿色版）

1. 把整个目录放到一个固定位置（不要只拷 Vaultine.exe，vaultine-bridge.exe 要跟它同目录）。
2. 双击 Vaultine.exe 启动，首次使用在主界面新建保险库，务必记牢主密码——没有找回通道。
3. 图标进托盘即可常驻；锁屏后可用主密码或 Windows Hello 解锁。

vaultine-bridge.exe 是浏览器插件的桥程序，扩展通过它来找桌面端，单独删掉它插件就用不了。

校验：见 release\SHA256SUMS.txt。
"@
    Set-Content -LiteralPath (Join-Path $desktopStage '安装说明.txt') -Value $readme -Encoding utf8

    $portable = Join-Path $releaseDir "Vaultine-Desktop-$ver-win-x64-portable.zip"
    New-ZipFromStage $desktopStage $portable
    Ok ("绿色版：{0}  {1:N0} 字节" -f (Split-Path -Leaf $portable), (Get-Item -LiteralPath $portable).Length)

    # NSIS 安装包由 tauri build --bundles nsis 产出，这里只搬运改名，不重复打包
    $nsis = Get-ChildItem -LiteralPath (Join-Path $buildDir 'target\release\bundle\nsis') -Filter '*-setup.exe' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $nsis) {
        Warn '没找到 NSIS 安装包' '需要时执行：$env:CARGO_TARGET_DIR="$PWD\build\target"; npx tauri build --bundles nsis'
    }
    else {
        $setup = Join-Path $releaseDir "Vaultine-Desktop-$ver-win-x64-setup.exe"
        Copy-Item -LiteralPath $nsis.FullName -Destination $setup -Force
        Ok ("安装包：{0}  {1:N0} 字节（源 {2}）" -f (Split-Path -Leaf $setup), (Get-Item -LiteralPath $setup).Length, $nsis.Name)
    }
}

# ------------------------------------------------------------------ 插件端
function Pack-Extension {
    Step '插件端'

    $extDir = Join-Path $root 'extension'
    $manifestPath = Join-Path $extDir 'manifest.json'
    if (-not (Test-Path -LiteralPath $manifestPath)) { Fail "找不到 $manifestPath" }

    $mf = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $extVer = $mf.version

    # manifest 的 name / description / default_title 用 __MSG_xxx__ 占位，由 _locales 解析（中/英双语）。
    # 商店审核看的是解析后的文案：长度校验必须针对解析结果，并确认默认语言与各语言文件都齐全。
    $defaultLocale = [string]$mf.default_locale
    if (-not $defaultLocale) { Fail 'manifest 缺少 default_locale：已启用 _locales 本地化，必须声明默认语言' }
    $localesRoot = Join-Path $extDir '_locales'
    if (-not (Test-Path -LiteralPath $localesRoot)) { Fail '缺少 extension\_locales 目录（中/英本地化文案）' }
    $localeFiles = @(Get-ChildItem -LiteralPath $localesRoot -Directory | Sort-Object Name | ForEach-Object { "_locales/$($_.Name)/messages.json" })
    if ($localeFiles.Count -lt 2) { Fail '至少需要 _locales\en 与 _locales\zh_CN 两份文案' }
    foreach ($rel in $localeFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $extDir ($rel -replace '/', '\')))) { Fail "缺少本地化文案文件：$rel" }
    }
    $defaultMsgsPath = Join-Path $localesRoot "$defaultLocale\messages.json"
    if (-not (Test-Path -LiteralPath $defaultMsgsPath)) { Fail "default_locale=$defaultLocale 对应的 _locales\$defaultLocale\messages.json 不存在" }
    $localeMessages = Get-Content -LiteralPath $defaultMsgsPath -Raw | ConvertFrom-Json
    function Resolve-Msg([string]$text, $messages, [string]$where) {
        $resolved = $text
        foreach ($m in [regex]::Matches($text, '__MSG_([A-Za-z0-9_]+)__')) {
            $key = $m.Groups[1].Value
            $prop = $messages.PSObject.Properties[$key]
            if (-not $prop -or -not $prop.Value.message) { Fail "$where 引用的消息 $key 在默认语言 $defaultLocale 的 messages.json 中不存在" }
            $resolved = $resolved.Replace($m.Value, [string]$prop.Value.message)
        }
        return $resolved
    }
    # 桌面端版本在 Pack-Desktop 里是局部变量，这里重读一次，别指望函数外的 $ver
    $desktopVer = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
    Note "manifest version：$extVer（须与桌面端 $desktopVer 一致）"
    if ($extVer -ne $desktopVer) { Fail "扩展 $extVer 与桌面端 $desktopVer 不一致，先统一版本号再打包" }

    if ($mf.manifest_version -ne 3) { Fail "manifest_version 应为 3，实际 $($mf.manifest_version)" }

    # 扩展商店（Edge Add-ons / Chrome Web Store）对提交包的硬性约束：
    # 不能带 update_url、不能申请用不到的权限（审核会要求逐项说明理由，多余的建议提前移除）、
    # 名称与描述长度要符合 manifest 限制。把这些检查放在打包侧，避免坏包流到 Partner Center。
    if ($mf.update_url) { Fail 'manifest 里不能带 update_url（商店要求移除）' }
    $storePerms = @('nativeMessaging', 'scripting', 'storage')
    $extraPerms = @($mf.permissions | Where-Object { $_ -notin $storePerms })
    if ($extraPerms.Count -gt 0) {
        Fail ('manifest 声明了商店提交包不需要的权限：' + ($extraPerms -join ', ')) '移除多余权限后再打包，或在 pack.ps1 里确认并更新白名单'
    }
    $badHosts = @($mf.host_permissions | Where-Object { $_ -notin @('http://*/*', 'https://*/*') })
    if ($badHosts.Count -gt 0) { Fail ('manifest 的 host_permissions 超出预期：' + ($badHosts -join ', ')) }
    $resolvedName = Resolve-Msg ([string]$mf.name) $localeMessages 'manifest.json name'
    $resolvedDesc = Resolve-Msg ([string]$mf.description) $localeMessages 'manifest.json description'
    $null = Resolve-Msg ([string]$mf.action.default_title) $localeMessages 'manifest.json action.default_title'
    if ($resolvedName.Length -gt 75) { Fail "manifest name 超过 75 字符：$($resolvedName.Length)" }
    if ($resolvedDesc.Length -gt 132) { Fail "manifest description 超过 132 字符：$($resolvedDesc.Length)" }
    Ok "manifest 符合商店提交约束（权限 $($mf.permissions.Count) 项、无 update_url、文本长度合规；$defaultLocale：$resolvedName，描述 $($resolvedDesc.Length) 字符）"

    $sourceHasKey = $mf.PSObject.Properties.Name -contains 'key'
    if ($sourceHasKey) {
        Note '源 manifest 带 key（供本地解压加载固定扩展 ID）；商店提交包会自动剥离 key'
    }

    # 商店包只放扩展运行所需文件：教程明确要求包内是「manifest + 扩展所需的图像和其他文件」。
    # 用显式白名单组包，避免把 native-host 脚本、安装说明、Firefox MV2 清单等无关文件带进审核包。
    $runtimeFiles = @('manifest.json', 'background.js', 'bridge.js', 'i18n.js', 'content.js', 'popup.html', 'popup.css', 'popup.js') + $localeFiles
    $iconFiles = @(Get-ChildItem -LiteralPath (Join-Path $extDir 'icons') -Filter '*.png' -File | Sort-Object Name | ForEach-Object { "icons/$($_.Name)" })
    if ($iconFiles.Count -eq 0) { Fail '找不到扩展图标 icons\*.png' }
    $storeFiles = @($runtimeFiles + $iconFiles)

    # 打包前先确认 manifest 引用的文件都在：Chrome 对缺文件的报错只说「清单文件无效」，
    # 用户根本看不出缺了哪个，所以在打包这一侧就卡住。
    $needed = @()
    if ($mf.background.service_worker) { $needed += $mf.background.service_worker }
    if ($mf.action.default_popup) { $needed += $mf.action.default_popup }
    foreach ($cs in @($mf.content_scripts)) { $needed += @($cs.js) }
    $needed += @($mf.icons.PSObject.Properties.Value)
    $needed += $localeFiles
    $needed += @($mf.action.default_icon.PSObject.Properties.Value)
    $missing = $needed | Sort-Object -Unique | Where-Object { -not (Test-Path -LiteralPath (Join-Path $extDir $_)) }
    if ($missing) { Fail ('manifest 引用了不存在的文件：' + ($missing -join ', ')) }
    $offList = @($needed | Sort-Object -Unique | Where-Object { $_ -notin $storeFiles })
    if ($offList.Count -gt 0) { Fail ('manifest 引用了商店包白名单之外的文件：' + ($offList -join ', ')) }
    Ok "manifest 引用文件齐全（$((($needed | Sort-Object -Unique).Count)) 个，均在商店包白名单内）"

    # ---- 1) 扩展商店提交包：只含运行所需文件 ----
    $storeStage = Join-Path $stage 'extension-store'
    New-Item -ItemType Directory -Force -Path $storeStage | Out-Null
    foreach ($rel in $storeFiles) {
        $src = Join-Path $extDir ($rel -replace '/', '\')
        if (-not (Test-Path -LiteralPath $src)) { Fail "缺少扩展运行文件：$rel" }
        $dst = Join-Path $storeStage ($rel -replace '/', '\')
        $dstDir = Split-Path -Parent $dst
        if (-not (Test-Path -LiteralPath $dstDir)) { New-Item -ItemType Directory -Force -Path $dstDir | Out-Null }
        if ($rel -eq 'manifest.json') {
            # Edge Add-ons 包校验明确拒绝 manifest 含 key 字段（"The manifest shouldn't contain the key field"）。
            # 商店提交包一律剥离 key 并以无 BOM UTF-8 写回；解压加载版随后还原带 key 的源清单以保持本地 ID。
            $storeManifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
            if ($storeManifest.PSObject.Properties.Name -contains 'key') {
                $storeManifest.PSObject.Properties.Remove('key')
            }
            $storeJson = ($storeManifest | ConvertTo-Json -Depth 20) + "`n"
            [System.IO.File]::WriteAllText($dst, $storeJson, [System.Text.UTF8Encoding]::new($false))
        } else {
            Copy-Item -LiteralPath $src -Destination $dst
        }
    }
    # 组出来的包必须与白名单完全一致：多一个少一个都说明白名单与 extension\ 现状不一致
    $stagedList = @(Get-ChildItem -LiteralPath $storeStage -Recurse -File |
        ForEach-Object { $_.FullName.Substring($storeStage.Length + 1).Replace('\', '/') } | Sort-Object)
    $expectList = @($storeFiles | Sort-Object)
    if (($stagedList -join "`n") -ne ($expectList -join "`n")) {
        Fail '商店包文件清单与白名单不一致' ("实际: " + ($stagedList -join ', ') + "；期望: " + ($expectList -join ', '))
    }
    # 落盘后的商店 manifest 再核一遍：不能残留 key / update_url，且字段仍然合法
    $storeManifestPath = Join-Path $storeStage 'manifest.json'
    $storeRaw = Get-Content -LiteralPath $storeManifestPath -Raw
    if ($storeRaw -match '"key"\s*:') { Fail '商店提交包 manifest 仍残留 key 字段（Edge Add-ons 校验会拒绝）' }
    $storeMf = $storeRaw | ConvertFrom-Json
    if ($storeMf.PSObject.Properties.Name -contains 'key') { Fail '商店提交包 manifest 对象仍包含 key 属性' }
    if ($storeMf.update_url) { Fail '商店提交包 manifest 不能包含 update_url' }
    if ($storeMf.manifest_version -ne 3) { Fail '商店提交包 manifest_version 应为 3' }
    if ($storeMf.version -ne $extVer) { Fail "商店提交包 version $($storeMf.version) 与源 manifest $extVer 不一致" }
    Ok '商店提交包 manifest 已通过校验（无 key、无 update_url、MV3、版本一致）'
    $storeZip = Join-Path $releaseDir "Vaultine-Extension-$extVer.zip"
    New-ZipFromStage $storeStage $storeZip
    Ok ("商店提交包：{0}  {1:N0} 字节（{2} 个文件，仅运行所需）" -f (Split-Path -Leaf $storeZip), (Get-Item -LiteralPath $storeZip).Length, $storeFiles.Count)

    # ---- 2) 解压加载版：商店包 + native host 注册脚本 + 安装说明 ----
    $extStage = Join-Path $stage 'extension-unpacked'
    New-Item -ItemType Directory -Force -Path $extStage | Out-Null
    Copy-Item -Path (Join-Path $storeStage '*') -Destination $extStage -Recurse
    # 解压加载版还原带 key 的源清单：本地加载的扩展 ID 固定为 idpikjolgodadenagichknphpbffkkhp
    Copy-Item -LiteralPath $manifestPath -Destination (Join-Path $extStage 'manifest.json') -Force
    # native host 注册脚本跟着解压加载版走：用户拿到 zip 就能自己完成注册，不用回头找仓库
    $hostDir = Join-Path $extStage 'native-host'
    New-Item -ItemType Directory -Force -Path $hostDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'scripts\install-native-host.ps1') -Destination $hostDir
    Copy-Item -LiteralPath (Join-Path $root 'scripts\uninstall-native-host.ps1') -Destination $hostDir

    $readme = @"
Vaultine 浏览器插件 $extVer（Chromium / Manifest V3 · 解压加载版）

商店提交包是同目录的 Vaultine-Extension-$extVer.zip：只含扩展运行所需文件，用于上传扩展商店。
本压缩包额外带 native host 注册脚本与安装说明，供未上架商店或本地开发时解压加载。

安装（开发者模式加载）：
1. 把本压缩包解压到一个固定目录，之后不要删——浏览器是按住那个目录加载的。
2. Chrome 打开 chrome://extensions（Edge 是 edge://extensions），打开右上角「开发者模式」，
   点「加载已解压的扩展程序」，选择刚才解压出来的目录。
3. 记下扩展卡片上显示的 ID（32 个 a-p 的字母；本地加载时固定为 idpikjolgodadenagichknphpbffkkhp），
   然后注册 native host（二选一）：
   - 图形界面：打开桌面端「安全设置 → 浏览器插件」，填入扩展 ID，点「注册到浏览器」，重启浏览器。
   - 命令行：powershell -ExecutionPolicy Bypass -File native-host\install-native-host.ps1 -ExtensionId <扩展ID>

   注册脚本默认去 %LOCALAPPDATA%\Vaultine\vaultine-bridge.exe 找桥程序；
   绿色版用户请加 -BridgePath 指向解压目录里的 vaultine-bridge.exe。
4. 注册完重启浏览器。

如果是从 Edge 扩展商店安装的版本，不需要解压本包；扩展 ID 以 edge://extensions 显示为准，
在桌面端「安全设置 → 浏览器插件」填入该 ID 注册即可。

插件本身不存任何密码：每次填充都现问桌面端，桌面端没解锁就填不出来。

卸载：先从浏览器扩展页移除扩展，再在桌面端「安全设置 → 浏览器插件」撤销注册
（或跑 native-host\uninstall-native-host.ps1）。
"@
    Set-Content -LiteralPath (Join-Path $extStage '安装说明.txt') -Value $readme -Encoding utf8

    $zip = Join-Path $releaseDir "Vaultine-Extension-$extVer-unpacked.zip"
    New-ZipFromStage $extStage $zip
    Ok ("解压加载版：{0}  {1:N0} 字节" -f (Split-Path -Leaf $zip), (Get-Item -LiteralPath $zip).Length)

    # ---- Firefox（Manifest V2）----
    # 与 Chromium 共用同一份代码，只有清单不同：Firefox 没有 service worker / scripting API，
    # 后台走 background.html + module，注入退到 tabs.executeScript。
    $ffManifestSrc = Join-Path $extDir 'manifest.firefox.json'
    if (-not (Test-Path -LiteralPath $ffManifestSrc)) { Fail "缺少 $ffManifestSrc（Firefox 清单）" }
    $ffMf = Get-Content -LiteralPath $ffManifestSrc -Raw | ConvertFrom-Json
    $ffVer = $ffMf.version
    if ($ffVer -ne $extVer) { Fail "manifest.firefox.json 版本 $ffVer 与 manifest.json $extVer 不一致" }
    if (-not $ffMf.default_locale) { Fail 'manifest.firefox.json 缺少 default_locale' }
    $null = Resolve-Msg ([string]$ffMf.name) $localeMessages 'manifest.firefox.json name'
    $null = Resolve-Msg ([string]$ffMf.description) $localeMessages 'manifest.firefox.json description'
    $null = Resolve-Msg ([string]$ffMf.browser_action.default_title) $localeMessages 'manifest.firefox.json browser_action.default_title'

    $ffStage = Join-Path $stage 'extension-firefox'
    New-Item -ItemType Directory -Force -Path $ffStage | Out-Null
    Copy-Item -Path (Join-Path $storeStage '*') -Destination $ffStage -Recurse
    Copy-Item -LiteralPath (Join-Path $extDir 'background.html') -Destination $ffStage
    Remove-Item -LiteralPath (Join-Path $ffStage 'manifest.json') -Force
    Copy-Item -LiteralPath $ffManifestSrc -Destination (Join-Path $ffStage 'manifest.json')
    $ffHostDir = Join-Path $ffStage 'native-host'
    New-Item -ItemType Directory -Force -Path $ffHostDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'scripts\install-native-host.ps1') -Destination $ffHostDir
    Copy-Item -LiteralPath (Join-Path $root 'scripts\uninstall-native-host.ps1') -Destination $ffHostDir

    $ffReadme = @"
Vaultine 浏览器插件 $extVer（Firefox / Manifest V2）

安装（开发模式加载，未上架 AMO）：
1. 把本压缩包解压到一个固定目录，之后不要删——Firefox 是按住那个目录加载的。
2. 地址栏打开 about:debugging#/runtime/this-firefox，点「临时载入附加组件」，
   选中解压目录里的 manifest.json。
   临时载入在重启后消失；要长期使用见第 4 条。
3. 注册 native host（Firefox 走 Mozilla 那一套注册位置，脚本会自动写）：

   powershell -ExecutionPolicy Bypass -File native-host\install-native-host.ps1

   Firefox 不需要扩展 ID，脚本默认放行 gecko id：vaultine@azeblackcore.local
   （见 manifest.json 的 browser_specific_settings）。改了这个 id 才需要 -FirefoxId。
   脚本默认去 %LOCALAPPDATA%\Vaultine\vaultine-bridge.exe 找桥程序；
   绿色版用户请加 -BridgePath 指向解压目录里的 vaultine-bridge.exe。
4. 长期使用：Firefox 的正式包需要签名，可先用 about:config 的
   xpinstall.signatures.required=false（仅限 Firefox Developer Edition / ESR 等允许关闭签名校验的版本），
   把解压目录压成 zip 后在 about:addons 里「从文件安装附加组件」。

插件本身不存任何密码：每次填充都现问桌面端，桌面端没解锁就填不出来。

卸载：先 about:addons 移除附加组件，再跑 native-host\uninstall-native-host.ps1。
"@
    Set-Content -LiteralPath (Join-Path $ffStage '安装说明.txt') -Value $ffReadme -Encoding utf8
    $ffZip = Join-Path $releaseDir "Vaultine-Extension-Firefox-$extVer.zip"
    New-ZipFromStage $ffStage $ffZip
    Ok ("Firefox 插件包：{0}  {1:N0} 字节" -f (Split-Path -Leaf $ffZip), (Get-Item -LiteralPath $ffZip).Length)
    return $extVer
}

# ------------------------------------------------------------------ 打包
if ($Target -in @('Desktop', 'All')) { Pack-Desktop }
if ($Target -in @('Extension', 'All')) { $null = Pack-Extension }

# Remove-Item -Recurse 在 Windows 上遇到长路径 / 占用时会对普通临时目录报「目录不是空的」并中断脚本，
# 用 .NET 的递归删除替掉，并在子进程刚退出、句柄短暂未释放时重试几次；清理失败只提示，不拦后续重算哈希。
if (Test-Path -LiteralPath $stage) {
    $stageRemoved = $false
    foreach ($attempt in 1..5) {
        try { [System.IO.Directory]::Delete($stage, $true); $stageRemoved = $true; break }
        catch { Start-Sleep -Milliseconds 250 }
    }
    if (-not $stageRemoved) { Note "临时目录未能清理（不影响产物）：$stage" }
}

# ------------------------------------------------------------------ 历史归档
# release 根只留**当前版本**的资产，旧版本一律进 history\。
# 早期按「每个组件留 5 个」保留，结果 `SHA256SUMS.txt` 会把两个版本的哈希混在一份清单里，
# 下载的人分不清哪个是本次发行；现在改成按版本号判定，根目录与清单只对应一个版本。
Step '归档旧包'
$desktopVer = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
$extManifest = Join-Path $root 'extension\manifest.json'
$extVerNow = if (Test-Path -LiteralPath $extManifest) {
    (Get-Content -LiteralPath $extManifest -Raw | ConvertFrom-Json).version
} else { $desktopVer }
Get-ChildItem -LiteralPath $releaseDir -File |
    Where-Object { $_.Name -match '^Vaultine-.+\.(exe|zip)$' } |
    Where-Object {
        $isExt = $_.Name -match '^Vaultine-Extension-'
        $cur = if ($isExt) { $extVerNow } else { $desktopVer }
        # 文件名里必须带着当前版本号，否则就是旧包
        $_.Name -notmatch [regex]::Escape("-$cur-") -and $_.Name -notmatch [regex]::Escape("-$cur.")
    } | ForEach-Object {
        Move-Item -LiteralPath $_.FullName -Destination (Join-Path $historyDir $_.Name) -Force
        Note "归档：$($_.Name)"
    }
Note "release 根：桌面端 $desktopVer / 插件 $extVerNow"

# ------------------------------------------------------------------ 哈希
Step 'SHA256SUMS.txt'
$assets = Get-ChildItem -LiteralPath $releaseDir -File | Where-Object { $_.Name -match '^Vaultine-.+\.(exe|zip)$' } | Sort-Object Name
if (-not $assets) { Fail 'release\ 下没有任何 Vaultine 资产' }
$lines = foreach ($a in $assets) {
    $h = (Get-FileHash -LiteralPath $a.FullName -Algorithm SHA256).Hash
    "$h  $($a.Name)"
}
Set-Content -LiteralPath (Join-Path $releaseDir 'SHA256SUMS.txt') -Value $lines -Encoding ASCII
$lines | ForEach-Object { Note $_ }

Write-Host ''
Write-Host '打包完成：桌面端与插件端是两个独立资产，各自版本号，各自分发。' -ForegroundColor Green