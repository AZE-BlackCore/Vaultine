# 生成 Vaultine 应用图标（PNG 多尺寸 + PNG 帧 ICO）
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'

$iconDir = Join-Path $PSScriptRoot 'icons'
if (-not (Test-Path -LiteralPath $iconDir)) { New-Item -ItemType Directory -Path $iconDir | Out-Null }

function New-IconBitmap([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.Clear([System.Drawing.Color]::Transparent)

    $rect = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $rect,
        [System.Drawing.Color]::FromArgb(255, 108, 140, 255),
        [System.Drawing.Color]::FromArgb(255, 154, 124, 255),
        45.0)
    $radius = [Math]::Max(2, [int]($size * 0.22))
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $radius * 2
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($size - $d - 1, 0, $d, $d, 270, 90)
    $path.AddArc($size - $d - 1, $size - $d - 1, $d, $d, 0, 90)
    $path.AddArc(0, $size - $d - 1, $d, $d, 90, 90)
    $path.CloseFigure()
    $g.FillPath($brush, $path)

    # 白色盾牌（多边形近似，小尺寸下足够清晰）
    $pts = @(
        @(0.50, 0.235), @(0.63, 0.275), @(0.745, 0.305), @(0.745, 0.525),
        @(0.725, 0.605), @(0.665, 0.685), @(0.585, 0.745), @(0.50, 0.775),
        @(0.415, 0.745), @(0.335, 0.685), @(0.275, 0.605), @(0.255, 0.525),
        @(0.255, 0.305), @(0.37, 0.275)
    ) | ForEach-Object { New-Object System.Drawing.PointF([single]($_[0] * $size), [single]($_[1] * $size)) }
    $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $g.FillPolygon($white, [System.Drawing.PointF[]]$pts)

    # 钥匙孔（用图标底色画，形成镂空观感）
    $holeColor = [System.Drawing.Color]::FromArgb(255, 122, 129, 250)
    $holeBrush = New-Object System.Drawing.SolidBrush($holeColor)
    $hr = $size * 0.052
    $g.FillEllipse($holeBrush, [single]($cx - $hr), [single]($size * 0.395), [single]($hr * 2), [single]($hr * 2))
    $stemW = [single][Math]::Max(1.0, $size * 0.032)
    $g.FillRectangle($holeBrush, [single]($cx - $stemW / 2), [single]($size * 0.46), $stemW, [single]($size * 0.135))

    $g.Dispose()
    return $bmp
}

$targets = @(
    @{ name = '32x32.png'; size = 32 },
    @{ name = '128x128.png'; size = 128 },
    @{ name = '128x128@2x.png'; size = 256 },
    @{ name = 'icon.png'; size = 512 }
)
$pngBytes = @{}
foreach ($t in $targets) {
    $bmp = New-IconBitmap $t.size
    $p = Join-Path $iconDir $t.name
    $bmp.Save($p, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngBytes[$t.size] = [System.IO.File]::ReadAllBytes($p)
    $bmp.Dispose()
}

# 组装 ICO（各尺寸均用 PNG 帧）
$sizes = @(16, 32, 48, 64, 128, 256)
$frames = @()
foreach ($s in $sizes) {
    $bmp = New-IconBitmap $s
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $frames += @{ size = $s; bytes = $ms.ToArray() }
    $ms.Dispose()
    $bmp.Dispose()
}

$icoPath = Join-Path $iconDir 'icon.ico'
$fs = [System.IO.File]::Create($icoPath)
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([UInt16]0)          # reserved
$bw.Write([UInt16]1)          # type = icon
$bw.Write([UInt16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($f in $frames) {
    $dim = if ($f.size -ge 256) { 0 } else { $f.size }
    $bw.Write([Byte]$dim)
    $bw.Write([Byte]$dim)
    $bw.Write([Byte]0)        # colors
    $bw.Write([Byte]0)        # reserved
    $bw.Write([UInt16]1)      # planes
    $bw.Write([UInt16]32)     # bpp
    $bw.Write([UInt32]$f.bytes.Length)
    $bw.Write([UInt32]$offset)
    $offset += $f.bytes.Length
}
foreach ($f in $frames) { $bw.Write($f.bytes) }
$bw.Flush(); $bw.Dispose(); $fs.Dispose()

Get-ChildItem -LiteralPath $iconDir | Select-Object Name, Length