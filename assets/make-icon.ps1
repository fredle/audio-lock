# Draws this app's icon and writes, next to this script:
#   app.ico            the app icon: rounded tile, multi-size PNG-in-ICO
#   store-logo.png     the Store's 1:1 logo, 1080 px, full-bleed square
#   icon-preview.png   the tile at 256 px, to look at
#   icon-preview-32.png  the tile at 32 px, to check it still reads when small
#   icon-64.rgba       the window icon, read by src/app.rs at compile time
#
#   pwsh -NoProfile -File assets/make-icon.ps1
#
# Audio Lock's mark: a mixing-desk fader held in place with a strip of masking
# tape, which is what sound engineers do to a level nobody is allowed to move.
# Flat colours, drawn by Graphics. No glyph on a gradient (owner rule).

$Plate = [System.Drawing.Color]::FromArgb(255, 49, 75, 108)
$Rim   = [System.Drawing.Color]::FromArgb(255, 126, 156, 190)
$Slot  = [System.Drawing.Color]::FromArgb(255, 14, 22, 36)
$Tick  = [System.Drawing.Color]::FromArgb(255, 196, 212, 230)
$Cap   = [System.Drawing.Color]::FromArgb(255, 232, 82, 56)
$CapLo = [System.Drawing.Color]::FromArgb(255, 158, 46, 34)
$Line  = [System.Drawing.Color]::FromArgb(255, 255, 244, 224)
$Tape  = [System.Drawing.Color]::FromArgb(255, 244, 210, 112)

function New-RoundRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $d = [math]::Min($r * 2, [math]::Min($w, $h))
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

# One rounded block, in fractions of the mark's box.
function Add-Block($g, $color, $box, [single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $b = [System.Drawing.SolidBrush]::new($color)
    $path = New-RoundRect ($box[0] + $x * $box[2]) ($box[0] + $y * $box[2]) ($w * $box[2]) ($h * $box[2]) ($r * $box[2])
    $g.FillPath($b, $path)
    $path.Dispose(); $b.Dispose()
}

# $simple drops the scale marks and fattens the rest, for 24 px and below.
function Draw-Mark($g, [single]$left, [single]$size, [bool]$simple) {
    $box = @($left, 0, $size)
    if ($simple) {
        Add-Block $g $Slot $box 0.42 0.07 0.16 0.86 0.08
        Add-Block $g $CapLo $box 0.19 0.30 0.62 0.52 0.09
        Add-Block $g $Cap $box 0.19 0.30 0.62 0.43 0.09
        Add-Block $g $Line $box 0.19 0.60 0.62 0.09 0.01
        $tapeY = 0.37; $tapeH = 0.18
    } else {
        Add-Block $g $Slot $box 0.455 0.09 0.09 0.82 0.045
        foreach ($y in 0.15, 0.27, 0.73, 0.85) {
            Add-Block $g $Tick $box 0.16 $y 0.15 0.028 0.014
            Add-Block $g $Tick $box 0.69 $y 0.15 0.028 0.014
        }
        $shade = [System.Drawing.Color]::FromArgb(80, 0, 0, 0)
        Add-Block $g $shade $box 0.29 0.36 0.47 0.45 0.07
        Add-Block $g $CapLo $box 0.265 0.31 0.47 0.45 0.07
        Add-Block $g $Cap $box 0.265 0.31 0.47 0.38 0.07
        Add-Block $g $Line $box 0.265 0.575 0.47 0.05 0.01
        $tapeY = 0.43; $tapeH = 0.175
    }

    # The tape: a tilted strip with torn ends, stuck across cap and desk.
    $state = $g.Save()
    $g.TranslateTransform($left + 0.5 * $size, $tapeY * $size + $left)
    $g.RotateTransform(-27)
    $hw = 0.47 * $size; $hh = $tapeH * $size / 2; $t = 0.035 * $size
    $pts = [System.Drawing.PointF[]]@(
        [System.Drawing.PointF]::new(-$hw, -$hh),
        [System.Drawing.PointF]::new($hw, -$hh),
        [System.Drawing.PointF]::new($hw - $t, -$hh / 2),
        [System.Drawing.PointF]::new($hw, 0),
        [System.Drawing.PointF]::new($hw - $t, $hh / 2),
        [System.Drawing.PointF]::new($hw, $hh),
        [System.Drawing.PointF]::new(-$hw, $hh),
        [System.Drawing.PointF]::new(-$hw + $t, $hh / 2),
        [System.Drawing.PointF]::new(-$hw, 0),
        [System.Drawing.PointF]::new(-$hw + $t, -$hh / 2))
    $shadow = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(70, 0, 0, 0))
    $g.TranslateTransform(0, 0.022 * $size)
    $g.FillPolygon($shadow, $pts)
    $g.TranslateTransform(0, -0.022 * $size)
    $b = [System.Drawing.SolidBrush]::new($Tape)
    $g.FillPolygon($b, $pts)
    $b.Dispose(); $shadow.Dispose()
    $g.Restore($state)
}

# ------------------------------------------------------- Factory plumbing

function New-IconBitmap([int]$size, [bool]$rounded, [bool]$simple = $false) {
    $bmp = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = [single]$size
    $brush = [System.Drawing.SolidBrush]::new($Plate)
    if ($rounded) {
        $g.FillPath($brush, (New-RoundRect 0 0 $s $s ($s * 0.22)))
        # A lighter rim keeps the tile's edge on a dark taskbar.
        $pen = [System.Drawing.Pen]::new($Rim, [single]($s * 0.025))
        $in = [single]($s * 0.0125)
        $g.DrawPath($pen, (New-RoundRect $in $in ($s - 2 * $in) ($s - 2 * $in) ($s * 0.21)))
        $pen.Dispose()
    } else { $g.FillRectangle($brush, 0, 0, $s, $s) }
    $brush.Dispose()
    # Full tile; a little inset on the full-bleed Store logo, which is cropped.
    $span = if ($rounded) { 1.0 } else { 0.86 }
    $markSize = $s * $span
    Draw-Mark $g ([single](($s - $markSize) / 2)) ([single]$markSize) $simple
    $g.Dispose()
    $bmp
}

function Get-Scaled([int]$size) {
    # Draw large and scale down so small sizes stay smooth.
    $big = New-IconBitmap ([math]::Max($size * 4, 256)) $true ($size -le 24)
    $small = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($small)
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.PixelOffsetMode = 'HighQuality'
    $g.DrawImage($big, 0, 0, $size, $size)
    $g.Dispose(); $big.Dispose()
    $small
}

function Get-PngBytes($bmp) {
    $ms = [IO.MemoryStream]::new()
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    , $ms.ToArray()
}

$out = $PSScriptRoot
$png = [System.Drawing.Imaging.ImageFormat]::Png

$logo = New-IconBitmap 1080 $false
$logo.Save((Join-Path $out 'store-logo.png'), $png); $logo.Dispose()
foreach ($preview in @(@(256, 'icon-preview.png'), @(32, 'icon-preview-32.png'))) {
    $bmp = Get-Scaled $preview[0]
    $bmp.Save((Join-Path $out $preview[1]), $png); $bmp.Dispose()
}

# The window's own icon (title bar and taskbar), compiled into the exe as raw
# RGBA: 64 x 64, four bytes a pixel.
$win = Get-Scaled 64
$rgba = [byte[]]::new(64 * 64 * 4)
for ($y = 0; $y -lt 64; $y++) {
    for ($x = 0; $x -lt 64; $x++) {
        $c = $win.GetPixel($x, $y); $i = ($y * 64 + $x) * 4
        $rgba[$i] = $c.R; $rgba[$i + 1] = $c.G; $rgba[$i + 2] = $c.B; $rgba[$i + 3] = $c.A
    }
}
$win.Dispose()
[IO.File]::WriteAllBytes((Join-Path $out 'icon-64.rgba'), $rgba)

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($size in $sizes) {
    $bmp = Get-Scaled $size
    $bytes = Get-PngBytes $bmp
    $bmp.Dispose()
    , $bytes
}
$stream = [IO.MemoryStream]::new()
$w = [IO.BinaryWriter]::new($stream)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($bytes in $images) { $w.Write($bytes) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $out 'app.ico'), $stream.ToArray())
Write-Host "Wrote app.ico, store-logo.png, icon-preview.png and icon-preview-32.png to $out"
