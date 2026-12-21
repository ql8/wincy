param([string]$Source = '', [string]$OutDir = '')

Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($Source)) {
  $Source = Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'assets') 'icon.png'
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
  $OutDir = Join-Path (Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'tauri') 'src-tauri') 'icons'
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$src = [System.Drawing.Image]::FromFile($Source)
function Save-Size([int]$size, [string]$name) {
  $bmp = [System.Drawing.Bitmap]::new($size, $size)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.Clear([System.Drawing.Color]::Transparent)
  $g.DrawImage($src, 0, 0, $size, $size)
  $g.Dispose()
  $bmp.Save((Join-Path $OutDir $name), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}

Save-Size 32 '32x32.png'
Save-Size 128 '128x128.png'
Save-Size 256 '[email protected]'
Save-Size 512 'icon.png'
$src.Dispose()

$icoSource = Join-Path (Split-Path -Parent $PSScriptRoot) 'assets' 'icon.ico'
if (Test-Path $icoSource) {
  Copy-Item $icoSource (Join-Path $OutDir 'icon.ico') -Force
}
Write-Output ('tauri icons written to ' + $OutDir)
