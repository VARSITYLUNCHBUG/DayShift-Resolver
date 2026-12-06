# Draws the README and wiki banner from the same mark as the app icon. The result is checked in, so
# a normal build doesn't need this.
#   powershell -ExecutionPolicy Bypass -File scripts\make-brand.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$fonts = Join-Path $root 'assets\fonts'
$out = Join-Path $root 'docs\wiki\images'
New-Item -ItemType Directory -Force $out | Out-Null

$collection = New-Object System.Drawing.Text.PrivateFontCollection
foreach ($file in 'BarlowCondensed-SemiBold.ttf', 'Figtree-Regular.ttf', 'Figtree-SemiBold.ttf') {
    $collection.AddFontFile((Join-Path $fonts $file))
}
$heading = New-Object System.Drawing.Font($collection.Families[0].Name, 60)
$body = New-Object System.Drawing.Font($collection.Families[1].Name, 24)
$small = New-Object System.Drawing.Font($collection.Families[1].Name, 17)

$width = 1200
$height = 300
$bitmap = New-Object System.Drawing.Bitmap($width, $height)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
$graphics.Clear([System.Drawing.Color]::FromArgb(17, 16, 25))

function Paint([string]$hex) {
    [System.Drawing.ColorTranslator]::FromHtml($hex)
}
$brand = Paint '#ff8dc3'
$text = Paint '#f3efe6'
$muted = Paint '#a8a2b5'

# Three skewed stripes, matching the header and the icon.
$stripeWidth = 26
$gap = 18
$top = 78
$tall = 150
$lean = 32
foreach ($index in 0..2) {
    $left = 80 + $index * ($stripeWidth + $gap)
    $points = @(
        (New-Object System.Drawing.PointF([float]($left + $lean), [float]$top)),
        (New-Object System.Drawing.PointF([float]($left + $lean + $stripeWidth), [float]$top)),
        (New-Object System.Drawing.PointF([float]($left + $stripeWidth), [float]($top + $tall))),
        (New-Object System.Drawing.PointF([float]$left, [float]($top + $tall)))
    )
    $colour = if ($index -eq 1) { $text } else { $brand }
    $brush = New-Object System.Drawing.SolidBrush($colour)
    $graphics.FillPolygon($brush, $points)
    $brush.Dispose()
}

$textBrush = New-Object System.Drawing.SolidBrush($text)
$mutedBrush = New-Object System.Drawing.SolidBrush($muted)
$brandBrush = New-Object System.Drawing.SolidBrush($brand)
$graphics.DrawString('DAYSHIFT RESOLVER', $heading, $textBrush, 236, 84)
$graphics.DrawString('Pick a server. Block the rest.', $body, $mutedBrush, 242, 188)
$graphics.DrawString('Free and open source for Windows 10 and 11.', $small, $mutedBrush, 242, 228)

$path = Join-Path $out 'banner.png'
$bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
$brandBrush.Dispose()
$textBrush.Dispose()
$mutedBrush.Dispose()
$graphics.Dispose()
$bitmap.Dispose()
$heading.Dispose()
$body.Dispose()
$small.Dispose()
$collection.Dispose()
"wrote $path"


