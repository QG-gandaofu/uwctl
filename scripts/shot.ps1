# Saves a screenshot of the user's desktop (or a part of it) as PNG.
#   pwsh -NoProfile -File shot.ps1 -Out E:\uwctl\logs\shot.png [-X 0 -Y 0 -W 800 -H 600]
param(
  [Parameter(Mandatory = $true)][string]$Out,
  [int]$X = -1, [int]$Y = -1, [int]$W = -1, [int]$H = -1
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
$bounds = [Windows.Forms.SystemInformation]::VirtualScreen
if ($X -lt 0) { $X = $bounds.X; $Y = $bounds.Y; $W = $bounds.Width; $H = $bounds.Height }
$bmp = [Drawing.Bitmap]::new($W, $H)
$g = [Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($X, $Y, 0, 0, [Drawing.Size]::new($W, $H))
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"saved $Out ($W x $H at $X,$Y)"
