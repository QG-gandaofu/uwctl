# Checks the lock-key announcement of the newest uwctl-tray without the
# mouse: Caps Lock down (toggle), a screenshot, Caps Lock up (toggle back),
# a screenshot, and the window list at each moment.
#   pwsh -NoProfile -File osd-check.ps1 -Prefix osd
param([string]$Prefix = "osd")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class O3 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int n);
  public static string Visible(uint pid) {
    var o = new StringBuilder();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) { var sb = new StringBuilder(64); GetClassName(h, sb, 64); RECT r; GetWindowRect(h, out r);
        o.AppendFormat("{0} at {1},{2} {3}x{4}; ", sb, r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top); }
      return true; }, IntPtr.Zero);
    return o.ToString();
  }
}
"@
[void][O3]::SetThreadDpiAwarenessContext([IntPtr](-4))
$p = Get-Process uwctl-tray | Sort-Object StartTime -Descending | Select-Object -First 1
function Caps { (([O3]::GetAsyncKeyState(0x14) -band 1) -eq 1) }
function Shot([string]$name) {
  $bmp = [Drawing.Bitmap]::new(520, 160); $g = [Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(700, 880, 0, 0, [Drawing.Size]::new(520, 160))
  $out = Join-Path (Split-Path $PSScriptRoot) "logs\$Prefix-$name.png"
  $bmp.Save($out, [Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()
}
"pid $($p.Id); Caps Lock on: $(Caps)"
$was = Caps
[O3]::keybd_event(0x14, 0x3A, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 450
Shot "on"
"after Caps Lock down: on $(Caps); visible: $([O3]::Visible([uint32]$p.Id))"
[O3]::keybd_event(0x14, 0x3A, 2, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 450
Shot "off"
"after Caps Lock up: on $(Caps); visible: $([O3]::Visible([uint32]$p.Id))"
Start-Sleep -Milliseconds 1700
"1.7 s later: visible: $([O3]::Visible([uint32]$p.Id))"
if ((Caps) -ne $was) { [O3]::keybd_event(0x14, 0x3A, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [O3]::keybd_event(0x14, 0x3A, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200; "restored: on $(Caps)" }
