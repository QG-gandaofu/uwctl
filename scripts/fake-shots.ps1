# Screenshots of the fake-mode panel at given moments, counted from the
# start of the newest uwctl-tray, without touching the mouse:
#   pwsh -NoProfile -File fake-shots.ps1 -Prefix dark -At 4.5,8,34.5,38

param(
  [Parameter(Mandatory = $true)][string]$Prefix,
  [string]$At = "4.5,8,12.5,17",
  [switch]$WaitForNew
)
$times = $At.Split(",") | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) }
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class F {
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int n);
}
"@
[void][F]::SetThreadDpiAwarenessContext([IntPtr](-4))
$w = [F]::GetSystemMetrics(78); $h = [F]::GetSystemMetrics(79)
# with -WaitForNew: start this first, then the panel; the moments are counted
# from the start of the panel that appears
if ($WaitForNew) {
  $before = @(Get-Process uwctl-tray -ErrorAction SilentlyContinue | ForEach-Object Id)
  $deadline = (Get-Date).AddSeconds(40)
  do { Start-Sleep -Milliseconds 200; $p = Get-Process uwctl-tray -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id } | Select-Object -First 1 } while (-not $p -and (Get-Date) -lt $deadline)
  if (-not $p) { throw "no new uwctl-tray within 40 s" }
} else {
  $p = Get-Process uwctl-tray | Sort-Object StartTime -Descending | Select-Object -First 1
}
function Shot([string]$name) {
  $bmp = [Drawing.Bitmap]::new($w, $h); $g = [Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(0, 0, 0, 0, [Drawing.Size]::new($w, $h))
  $crop = [Drawing.Rectangle]::new(660, 330, 600, 340)
  $part = $bmp.Clone($crop, $bmp.PixelFormat)
  $out = Join-Path $root "logs\$Prefix-$name.png"
  $part.Save($out, [Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose(); $part.Dispose()
  "  {0:HH:mm:ss.f}  screenshot {1}" -f (Get-Date), $out
}
"pid $($p.Id), started {0:HH:mm:ss.f}" -f $p.StartTime
$n = 0
foreach ($t in $times) {
  $n++
  $target = $p.StartTime.AddSeconds($t)
  $left = ($target - (Get-Date)).TotalMilliseconds
  if ($left -gt 0) { Start-Sleep -Milliseconds ([int]$left) }
  Shot ("{0}-t{1}" -f $n, $t)
}
