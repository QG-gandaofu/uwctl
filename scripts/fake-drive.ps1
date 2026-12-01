# Drives a uwctl-tray started with `--fake --show` (no elevation needed)
# and takes screenshots of what should be seen:
#   1  the panel as opened
#   2  Office clicked: the button marked "under way" (half a second later)
#   3  Office in place (four seconds later)
#   4  Caps Lock switched on: the announcement (and off again afterwards)
#   pwsh -NoProfile -File fake-drive.ps1 -Prefix dark
param([Parameter(Mandatory = $true)][string]$Prefix)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class D {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] p, int size);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int n);
  public static IntPtr[] Windows(uint pid, bool visible) {
    var o = new System.Collections.Generic.List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid) { var sb = new StringBuilder(64); GetClassName(h, sb, 64);
        if (sb.ToString() == "Zed::Window" && (!visible || IsWindowVisible(h))) o.Add(h); }
      return true; }, IntPtr.Zero);
    return o.ToArray();
  }
}
"@
[void][D]::SetThreadDpiAwarenessContext([IntPtr](-4))
$w = [D]::GetSystemMetrics(78); $h = [D]::GetSystemMetrics(79)
$p = Get-Process uwctl-tray | Sort-Object StartTime -Descending | Select-Object -First 1
function Shot([string]$name) {
  $bmp = [Drawing.Bitmap]::new($w, $h); $g = [Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(0, 0, 0, 0, [Drawing.Size]::new($w, $h))
  # only the bottom-right half, where the panel and the announcement are, at full resolution
  $crop = [Drawing.Rectangle]::new([int]($w * 0.45), [int]($h * 0.40), [int]($w * 0.55), [int]($h * 0.58))
  $part = $bmp.Clone($crop, $bmp.PixelFormat)
  $out = Join-Path $root "logs\$Prefix-$name.png"
  $part.Save($out, [Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose(); $part.Dispose()
  "  screenshot $out"
}
function Click([int]$x, [int]$y) {
  $m = [D+MOUSEINPUT]::new(); $m.dx = [int]($x * 65535 / ($w - 1)); $m.dy = [int]($y * 65535 / ($h - 1)); $m.dwFlags = 0x0001 -bor 0x8000
  $i = [D+INPUT]::new(); $i.type = 0; $i.mi = $m; [void][D]::SendInput(1, @($i), [Runtime.InteropServices.Marshal]::SizeOf([type][D+INPUT]))
  Start-Sleep -Milliseconds 150
  $d = [D+INPUT]::new(); $d.type = 0; $d.mi.dwFlags = 0x0002; [void][D]::SendInput(1, @($d), 40)
  Start-Sleep -Milliseconds 60
  $u = [D+INPUT]::new(); $u.type = 0; $u.mi.dwFlags = 0x0004; [void][D]::SendInput(1, @($u), 40)
}
function VisibleCount { @([D]::Windows([uint32]$p.Id, $true)).Count }

"pid $($p.Id)"
$panel = @([D]::Windows([uint32]$p.Id, $true))[0]
$r = [D+RECT]::new(); [void][D]::GetWindowRect($panel, [ref]$r)
"panel at {0},{1} {2}x{3}" -f $r.Left, $r.Top, ($r.Right - $r.Left), ($r.Bottom - $r.Top)
"1: as opened"; Shot "1-open"
"2: Office clicked"
Click ($r.Left + [int](($r.Right - $r.Left) * 0.19)) ($r.Top + [int](($r.Bottom - $r.Top) * 0.62))
Start-Sleep -Milliseconds 700; Shot "2-pending"
Start-Sleep -Milliseconds 3600; "3: office in place"; Shot "3-done"
"4: Caps Lock on (visible windows before: $(VisibleCount))"
$capsWasOn = (([D]::GetAsyncKeyState(0x14) -band 1) -eq 1)
[D]::keybd_event(0x14, 0x3A, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [D]::keybd_event(0x14, 0x3A, 2, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 500; Shot "4-caps"; "visible windows during the announcement: $(VisibleCount)"
Start-Sleep -Milliseconds 1800; "visible windows after it: $(VisibleCount)"
if (-not $capsWasOn) { [D]::keybd_event(0x14, 0x3A, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [D]::keybd_event(0x14, 0x3A, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 1800; "Caps Lock switched back off" }
"Caps Lock on now: $((([D]::GetAsyncKeyState(0x14) -band 1) -eq 1))  (was $capsWasOn)"
