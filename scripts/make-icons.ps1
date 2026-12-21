param([string]$OutDir = '')

Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'

function Add-RoundedRect($path, [single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
  $d = $r * 2
  $path.AddArc($x, $y, $d, $d, 180, 90)
  $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
  $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
  $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
  $path.CloseFigure()
}

function New-ClipboardBitmap([int]$size) {
  $scale = [single]($size / 64.0)
  $ink = [System.Drawing.Color]::FromArgb(255, 44, 44, 50)
  $paper = [System.Drawing.Color]::FromArgb(255, 226, 226, 232)
  $accent = [System.Drawing.Color]::FromArgb(255, 59, 130, 246)

  $bmp = [System.Drawing.Bitmap]::new($size, $size)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.Clear([System.Drawing.Color]::Transparent)

  $outline = [single](3.2 * $scale)

  # 板身
  $body = [System.Drawing.Drawing2D.GraphicsPath]::new()
  Add-RoundedRect $body (12 * $scale) (9 * $scale) (40 * $scale) (46 * $scale) (6 * $scale)
  $g.FillPath([System.Drawing.SolidBrush]::new($paper), $body)
  $g.DrawPath([System.Drawing.Pen]::new($ink, $outline), $body)

  # 顶部夹子
  $clip = [System.Drawing.Drawing2D.GraphicsPath]::new()
  Add-RoundedRect $clip (22 * $scale) (4 * $scale) (20 * $scale) (12 * $scale) (3.5 * $scale)
  $g.FillPath([System.Drawing.SolidBrush]::new($accent), $clip)
  $g.DrawPath([System.Drawing.Pen]::new($ink, $outline), $clip)

  # 文本行
  $pen = [System.Drawing.Pen]::new($ink, [single](2.6 * $scale))
  $pen.SetLineCap([System.Drawing.Drawing2D.LineCap]::Round, [System.Drawing.Drawing2D.LineCap]::Round, [System.Drawing.Drawing2D.DashCap]::Flat)
  foreach ($row in 26, 34, 42) {
    $endX = if ($row -eq 42) { 38 } else { 45 }
    $g.DrawLine($pen, (19 * $scale), ($row * $scale), ($endX * $scale), ($row * $scale))
  }

  $g.Dispose()
  return $bmp
}

function Save-Png($bmp, $path) {
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
}

function New-Ico($pngBytes, $path) {
  $ms = [System.IO.MemoryStream]::new()
  $writer = [System.IO.BinaryWriter]::new($ms)
  $writer.Write([uint16]0)
  $writer.Write([uint16]1)
  $writer.Write([uint16]1)
  $writer.Write([byte]0)
  $writer.Write([byte]0)
  $writer.Write([byte]0)
  $writer.Write([byte]0)
  $writer.Write([uint16]1)
  $writer.Write([uint16]32)
  $writer.Write([uint32]$pngBytes.Length)
  $writer.Write([uint32]22)
  $writer.Write($pngBytes)
  $writer.Flush()
  [System.IO.File]::WriteAllBytes($path, $ms.ToArray())
  $writer.Dispose()
  $ms.Dispose()
}

if ([string]::IsNullOrWhiteSpace($OutDir)) {
  $resolved = Join-Path (Split-Path -Parent $PSScriptRoot) 'assets'
} else {
  $resolved = $OutDir
}
New-Item -ItemType Directory -Force -Path $resolved | Out-Null

$tray = New-ClipboardBitmap 64
Save-Png $tray (Join-Path $resolved 'tray.png')
$tray.Dispose()

$app = New-ClipboardBitmap 256
$appPath = Join-Path $resolved 'icon.png'
Save-Png $app $appPath
$app.Dispose()

New-Ico ([System.IO.File]::ReadAllBytes($appPath)) (Join-Path $resolved 'icon.ico')
Write-Output ('icons written to ' + $resolved)
