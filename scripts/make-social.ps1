# Draws the repository social preview (1280x640) from the DayShift mark. The result is checked in,
# because GitHub asks for a file upload rather than reading it from the repo.
#   powershell -ExecutionPolicy Bypass -File scripts\make-social.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$fonts = Join-Path $root 'assets\fonts'
$out = Join-Path $root 'docs\social-preview.png'

$collection = New-Object System.Drawing.Text.PrivateFontCollection
foreach ($file in 'BarlowCondensed-SemiBold.ttf', 'Figtree-Regular.ttf', 'Figtree-SemiBold.ttf') {
    $collection.AddFontFile((Join-Path $fonts $file))
}
$heading = New-Object System.Drawing.Font($collection.Families[0].Name, 60)
$body = New-Object System.Drawing.Font($collection.Families[1].Name, 28)
$small = New-Object System.Drawing.Font($collection.Families[1].Name, 18)
$tiny = New-Object System.Drawing.Font($collection.Families[1].Name, 15)

$width = 1280
$height = 640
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
$line = Paint '#322e44'

# A quiet frame, so the card still reads as a deliberate tile in a timeline.
$frame = New-Object System.Drawing.Pen($line, 1)
$graphics.DrawRectangle($frame, 31, 31, $width - 63, $height - 63)

# The same three skewed stripes as the app icon.
$stripeWidth = 30
$gap = 22
$top = 112
$tall = 190
$lean = 40
foreach ($index in 0..2) {
    $left = 96 + $index * ($stripeWidth + $gap)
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

$graphics.DrawString('DAYSHIFT RESOLVER', $heading, $textBrush, 292, 128)
$graphics.DrawString('Pick a server. Block the rest.', $body, $textBrush, 296, 258)
$graphics.DrawString(
    'Every other Steam relay is blocked until you pick again or restart.',
    $small,
    $mutedBrush,
    296,
    312
)
$graphics.DrawString(
    'Free and open source  |  Windows 10 and 11  |  No installer',
    $small,
    $mutedBrush,
    96,
    548
)
$url = 'github.com/VARSITYLUNCHBUG/dl-conn-rs'
$urlWidth = $graphics.MeasureString($url, $tiny).Width
$graphics.DrawString($url, $tiny, $mutedBrush, 1160 - $urlWidth, 550)
$graphics.FillRectangle($brandBrush, 96, 514, 64, 3)

$bitmap.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$textBrush.Dispose()
$mutedBrush.Dispose()
$brandBrush.Dispose()
$frame.Dispose()
$graphics.Dispose()
$bitmap.Dispose()
$heading.Dispose()
$body.Dispose()
$small.Dispose()
$tiny.Dispose()
$collection.Dispose()
"wrote $out"


