# What is on top at a screen point, and does a click there reach it?
#   pwsh -NoProfile -File probe-point.ps1 -X 836 -Y 560 [-Click]
param([Parameter(Mandatory = $true)][int]$X, [Parameter(Mandatory = $true)][int]$Y, [switch]$Click)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] p, int size);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int n);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
}
"@
[void][P]::SetThreadDpiAwarenessContext([IntPtr](-4))
function Describe([IntPtr]$h) {
  if ($h -eq [IntPtr]::Zero) { return "none" }
  $sb = [Text.StringBuilder]::new(128); [void][P]::GetClassName($h, $sb, 128)
  $t = [Text.StringBuilder]::new(128); [void][P]::GetWindowTextW($h, $t, 128)
  $procId = [uint32]0; [void][P]::GetWindowThreadProcessId($h, [ref]$procId)
  $r = [P+RECT]::new(); [void][P]::GetWindowRect($h, [ref]$r)
  $name = (Get-Process -Id $procId -ErrorAction SilentlyContinue).ProcessName
  "{0} [{1}] pid {2} ({3}) rect {4},{5} {6}x{7}" -f $sb.ToString(), $t.ToString(), $procId, $name, $r.Left, $r.Top, ($r.Right - $r.Left), ($r.Bottom - $r.Top)
}
$pt = [P+POINT]::new(); $pt.X = $X; $pt.Y = $Y
$under = [P]::WindowFromPoint($pt)
"window at $X,$Y : $(Describe $under)"
"its root        : $(Describe ([P]::GetAncestor($under, 2)))"
"foreground      : $(Describe ([P]::GetForegroundWindow()))"
if ($Click) {
  $w = [P]::GetSystemMetrics(78); $h = [P]::GetSystemMetrics(79)
  $m = [P+MOUSEINPUT]::new(); $m.dx = [int]($X * 65535 / ($w - 1)); $m.dy = [int]($Y * 65535 / ($h - 1)); $m.dwFlags = 0x0001 -bor 0x8000
  $i = [P+INPUT]::new(); $i.type = 0; $i.mi = $m
  $moved = [P]::SendInput(1, @($i), [Runtime.InteropServices.Marshal]::SizeOf([type][P+INPUT]))
  Start-Sleep -Milliseconds 200
  $at = [P+POINT]::new(); [void][P]::GetCursorPos([ref]$at)
  $d = [P+INPUT]::new(); $d.type = 0; $d.mi.dwFlags = 0x0002; $down = [P]::SendInput(1, @($d), [Runtime.InteropServices.Marshal]::SizeOf([type][P+INPUT]))
  Start-Sleep -Milliseconds 60
  $u = [P+INPUT]::new(); $u.type = 0; $u.mi.dwFlags = 0x0004; $up = [P]::SendInput(1, @($u), [Runtime.InteropServices.Marshal]::SizeOf([type][P+INPUT]))
  "clicked: move events inserted $moved, cursor at $($at.X),$($at.Y); down $down, up $up"
}
