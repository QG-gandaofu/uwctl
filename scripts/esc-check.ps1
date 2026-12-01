# Checks, without elevation, that the panel closes on Escape: finds the visible
# panel of a running uwctl-tray, clicks it once (to give it the focus) and
# sends Escape with its real scan code. Reads the panel's log afterwards.
#   pwsh -NoProfile -File esc-check.ps1 -Log E:\uwctl\logs\tray-esc-test.log
param([Parameter(Mandatory = $true)][string]$Log)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Esc {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] p, int size);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);
  public static IntPtr Panel(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid) { var sb = new StringBuilder(64); GetClassName(h, sb, 64); if (sb.ToString() == "Zed::Window" && IsWindowVisible(h)) found = h; }
      return true; }, IntPtr.Zero);
    return found;
  }
}
"@
[void][Esc]::SetThreadDpiAwarenessContext([IntPtr](-4))
$p = Get-Process uwctl-tray -ErrorAction SilentlyContinue | Sort-Object StartTime -Descending | Select-Object -First 1
if (-not $p) { "uwctl-tray is not running"; exit 1 }
$h = [Esc]::Panel([uint32]$p.Id)
if ($h -eq [IntPtr]::Zero) {
  # open it through its tray button (UI Automation's Invoke, which works for any integrity level)
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $tray = [Windows.Automation.AutomationElement]::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty, "Shell_TrayWnd"))
  $cond = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
  $button = $null
  foreach ($e in $tray.FindAll([Windows.Automation.TreeScope]::Descendants, $cond)) { if ($e.Current.Name -like "uwctl*") { $button = $e; break } }
  if (-not $button) { "no visible panel of pid $($p.Id) and no uwctl tray button"; exit 1 }
  $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  Start-Sleep -Milliseconds 1500
  $h = [Esc]::Panel([uint32]$p.Id)
  if ($h -eq [IntPtr]::Zero) { "the panel did not open from the tray button"; exit 1 }
}
$before = @(Get-Content $Log -ErrorAction SilentlyContinue).Count
$r = [Esc+RECT]::new(); [void][Esc]::GetWindowRect($h, [ref]$r)
"panel of pid $($p.Id) at {0},{1} {2}x{3}" -f $r.Left, $r.Top, ($r.Right - $r.Left), ($r.Bottom - $r.Top)
# one click on the sensor rows (not on a button): gives the window the focus
$m = [Esc+MOUSEINPUT]::new(); $m.dx = [int](($r.Left + 200) * 65535 / 1919); $m.dy = [int](($r.Top + 40) * 65535 / 1079); $m.dwFlags = 0x0001 -bor 0x8000
$i = [Esc+INPUT]::new(); $i.type = 0; $i.mi = $m; [void][Esc]::SendInput(1, @($i), [Runtime.InteropServices.Marshal]::SizeOf([type][Esc+INPUT]))
Start-Sleep -Milliseconds 200
$d = [Esc+INPUT]::new(); $d.type = 0; $d.mi.dwFlags = 0x0002; [void][Esc]::SendInput(1, @($d), [Runtime.InteropServices.Marshal]::SizeOf([type][Esc+INPUT]))
Start-Sleep -Milliseconds 60
$u = [Esc+INPUT]::new(); $u.type = 0; $u.mi.dwFlags = 0x0004; [void][Esc]::SendInput(1, @($u), [Runtime.InteropServices.Marshal]::SizeOf([type][Esc+INPUT]))
Start-Sleep -Milliseconds 600
$scan = [byte][Esc]::MapVirtualKeyW(0x1B, 0)
[Esc]::keybd_event(0x1B, $scan, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [Esc]::keybd_event(0x1B, $scan, 2, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 700
"visible after Escape (expected False): $([Esc]::IsWindowVisible($h))"
"--- new log lines ---"
Get-Content $Log | Select-Object -Skip $before
