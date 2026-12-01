# Drives the running tray panel with real mouse and keyboard input. Must run
# elevated (launch-tray-click-test.ps1): the panel is an elevated window and
# UIPI keeps non-elevated input away from it. Clicks only ever land on the
# tray icon and inside the panel; the focus-loss test activates ZCode instead
# of clicking elsewhere. Nobody should touch the mouse while it runs.
#
#   1  click the tray icon            -> the panel must open next to it
#   2  click Office                   -> "office mode applied" in tray.log
#   3  click Gaming                   -> "gaming mode applied"
#   4  activate another window        -> the panel must hide
#   5  click the icon, press Esc      -> shown, then hidden
param([int]$SwitchSeconds = 50)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Split-Path $PSScriptRoot
$log = Join-Path $root "logs\tray-click-test.log"
$trayLog = Join-Path $root "logs\tray.log"
Start-Transcript -Path $log -Append | Out-Null

Add-Type -Namespace U -Name Native -MemberDefinition @"
[StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
[StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
[DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
[DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
[DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);
[StructLayout(LayoutKind.Sequential)] public struct GUITHREADINFO { public int cbSize; public uint flags; public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret; public RECT rcCaret; }
[DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint threadId, ref GUITHREADINFO info);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
"@
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing

# Everything below works in physical pixels: this thread is made per-monitor
# dpi-aware (whatever the process's own awareness), UI Automation reports
# physical pixels, and the cursor is moved through absolute SendInput
# coordinates, which do not depend on dpi awareness at all.
$previous = [U.Native]::SetThreadDpiAwarenessContext([IntPtr](-4))
$vx = [U.Native]::GetSystemMetrics(76); $vy = [U.Native]::GetSystemMetrics(77)   # SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN
$vw = [U.Native]::GetSystemMetrics(78); $vh = [U.Native]::GetSystemMetrics(79)   # SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN
"pwsh $($PSVersionTable.PSVersion)  thread dpi context before: $previous  virtual screen ${vw}x${vh} at $vx,$vy"
$MOVE = 0x0001; $ABSOLUTE = 0x8000; $LD = 0x0002; $LU = 0x0004; $VK_ESC = 0x1B; $KEYUP = 2

function Send([U.Native+MOUSEINPUT]$mi) {
  $i = [U.Native+INPUT]::new(); $i.type = 0; $i.mi = $mi
  [void][U.Native]::SendInput(1, @($i), [Runtime.InteropServices.Marshal]::SizeOf([type][U.Native+INPUT]))
}
function MoveTo([int]$x, [int]$y) {
  $m = [U.Native+MOUSEINPUT]::new()
  $m.dx = [int](($x - $vx) * 65535 / ($vw - 1)); $m.dy = [int](($y - $vy) * 65535 / ($vh - 1))
  $m.dwFlags = $MOVE -bor $ABSOLUTE
  Send $m
}
function Click([int]$x, [int]$y) {
  MoveTo $x $y
  Start-Sleep -Milliseconds 250
  $at = [U.Native+POINT]::new(); [void][U.Native]::GetCursorPos([ref]$at)
  if ([Math]::Abs($at.X - $x) -gt 3 -or [Math]::Abs($at.Y - $y) -gt 3) { "note: the cursor is at $($at.X),$($at.Y), not at $x,$y (someone else is moving it?)" }
  $d = [U.Native+MOUSEINPUT]::new(); $d.dwFlags = $LD; Send $d
  Start-Sleep -Milliseconds 60
  $u = [U.Native+MOUSEINPUT]::new(); $u.dwFlags = $LU; Send $u
}
function Key([byte]$vk) {
  # with the key's real scan code: with 0, Windows may deliver another key
  $scan = [byte][U.Native]::MapVirtualKeyW($vk, 0)
  [U.Native]::keybd_event($vk, $scan, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 40
  [U.Native]::keybd_event($vk, $scan, $KEYUP, [UIntPtr]::Zero)
}
function Say([string]$text) { Write-Host $text }
function TrayButton {
  $tray = [Windows.Automation.AutomationElement]::RootElement.FindFirst(
    [Windows.Automation.TreeScope]::Children,
    [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty, "Shell_TrayWnd"))
  if (-not $tray) { return $null }
  $cond = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
  foreach ($e in $tray.FindAll([Windows.Automation.TreeScope]::Descendants, $cond)) {
    if ($e.Current.Name -like "uwctl*") { return $e }
  }
  $null
}
# Clicks the tray icon only when it was found on the taskbar.
function ClickTray {
  $b = TrayButton
  if (-not $b) { return $false }
  $r = $b.Current.BoundingRectangle
  Say ("tray button at {0},{1} {2}x{3}: `"{4}`"" -f [int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height, ($b.Current.Name -split " uwctl")[0])
  Click ([int]($r.X + $r.Width / 2)) ([int]($r.Y + $r.Height / 2))
  $true
}
# The panel window, when it is on screen.
function PanelHandle {
  $p = Get-Process uwctl-tray -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $p -or $p.MainWindowHandle -eq 0) { return [IntPtr]::Zero }
  if (-not [U.Native]::IsWindowVisible($p.MainWindowHandle)) { return [IntPtr]::Zero }
  $p.MainWindowHandle
}
function PanelRect([IntPtr]$h) {
  $rc = [U.Native+RECT]::new()
  [void][U.Native]::GetWindowRect($h, [ref]$rc)
  [pscustomobject]@{ Left = $rc.Left; Top = $rc.Top; Width = $rc.Right - $rc.Left; Height = $rc.Bottom - $rc.Top }
}
# Which window the panel's own thread considers active and focused.
function SayFocus([IntPtr]$h) {
  $procId = [uint32]0
  $tid = [U.Native]::GetWindowThreadProcessId($h, [ref]$procId)
  $g = [U.Native+GUITHREADINFO]::new(); $g.cbSize = [Runtime.InteropServices.Marshal]::SizeOf([type][U.Native+GUITHREADINFO])
  if ([U.Native]::GetGUIThreadInfo($tid, [ref]$g)) {
    Say ("the panel's thread: active window is the panel: {0}, keyboard focus is the panel: {1}" -f ($g.hwndActive -eq $h), ($g.hwndFocus -eq $h))
  }
}
function Shot([string]$name) {
  $bmp = [Drawing.Bitmap]::new($vw, $vh)
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($vx, $vy, 0, 0, [Drawing.Size]::new($vw, $vh))
  $out = Join-Path $root "logs\$name.png"
  $bmp.Save($out, [Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()
  Say "  screenshot $out"
}
function WaitLog([string]$pattern, [int]$seconds) {
  $deadline = (Get-Date).AddSeconds($seconds)
  do {
    Start-Sleep -Seconds 2
    foreach ($line in Get-Content $trayLog) {
      if ($line -match "^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z)" -and $line.Contains($pattern)) {
        if ([datetime]::Parse($matches[1]).ToLocalTime() -ge $script:started) { return $true }
      }
    }
  } while ((Get-Date) -lt $deadline)
  $false
}

$script:started = (Get-Date).AddSeconds(-1)
$cursor = [U.Native+POINT]::new(); [void][U.Native]::GetCursorPos([ref]$cursor)
Say ("start {0:HH:mm:ss}; the cursor was at {1},{2}" -f $script:started, $cursor.X, $cursor.Y)
$fail = 0

Say "### 1: click the tray icon"
if (-not (ClickTray)) { Say "FAIL: no uwctl tray button on the taskbar"; $fail++ }
Start-Sleep -Milliseconds 1500
$h = PanelHandle
if ($h -ne [IntPtr]::Zero) {
  $r = PanelRect $h
  Say ("panel open: at {0},{1} {2}x{3} physical px, foreground: {4}" -f $r.Left, $r.Top, $r.Width, $r.Height, ([U.Native]::GetForegroundWindow() -eq $h))
  SayFocus $h
  Shot "shot-click-1-opened"
} else { Say "FAIL: the panel did not open"; $fail++ }

if ($h -ne [IntPtr]::Zero) {
  Say "### 2: click Office"
  $r = PanelRect $h
  Click ($r.Left + [int]($r.Width * 0.19)) ($r.Top + [int]($r.Height * 0.58))
  Start-Sleep -Seconds 3
  if (WaitLog "office mode applied" $SwitchSeconds) { Say "office mode applied" } else { Say "FAIL: office mode not applied within $SwitchSeconds s"; $fail++ }
  Shot "shot-click-2-office"

  Say "### 3: click Gaming"
  if ((PanelHandle) -eq [IntPtr]::Zero) { Say "note: the panel hid itself; opening it again"; [void](ClickTray); Start-Sleep -Milliseconds 1500 }
  $r = PanelRect $h
  Click ($r.Left + [int]($r.Width * 0.50)) ($r.Top + [int]($r.Height * 0.58))
  Start-Sleep -Seconds 3
  if (WaitLog "gaming mode applied" $SwitchSeconds) { Say "gaming mode applied" } else { Say "FAIL: gaming mode not applied within $SwitchSeconds s"; $fail++ }
  Shot "shot-click-3-gaming"

  Say "### 4: another window takes the focus -> the panel hides"
  $z = Get-Process ZCode -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
  if ($z) { [void][U.Native]::SetForegroundWindow($z.MainWindowHandle); Start-Sleep -Milliseconds 1200 }
  $shown = [U.Native]::IsWindowVisible($h)
  Say "panel visible after the focus left: $shown  (expected False)"
  if ($shown) { $fail++ }

  Say "### 5: open again, then Esc"
  if (-not (ClickTray)) { Say "FAIL: tray button gone"; $fail++ }
  Start-Sleep -Milliseconds 1500
  $shown = [U.Native]::IsWindowVisible($h)
  Say "panel visible after the click: $shown  (expected True)"
  if (-not $shown) { $fail++ }
  SayFocus $h
  Key $VK_ESC
  Start-Sleep -Milliseconds 800
  $shown = [U.Native]::IsWindowVisible($h)
  Say "panel visible after Esc: $shown  (expected False)"
  if ($shown) { $fail++ }
}
MoveTo $cursor.X $cursor.Y
[void][U.Native]::SetThreadDpiAwarenessContext($previous)
Say "--- tray.log since the start of this test ---"
Get-Content $trayLog | ForEach-Object {
  if ($_ -match "^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z)" -and [datetime]::Parse($matches[1]).ToLocalTime() -ge $script:started) { Say "  $_" }
}
Say "RESULT: $(if ($fail) { "FAILED ($fail)" } else { "all steps passed" })"
Stop-Transcript | Out-Null
exit $fail
