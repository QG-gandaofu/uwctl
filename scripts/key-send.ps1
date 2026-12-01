# Sends synthetic keys to whatever window is in the foreground. Each key goes
# out with its real scan code (MapVirtualKey): with scan code 0 Windows may
# deliver a different key, and a remapper such as PowerToys Keyboard Manager
# turns the key into whatever it is mapped to.
param([int[]]$Keys = @(0x4B, 0x09, 0x1B, 0x1B, 0x70, 0x1B))
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class K {
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n);
}
"@
$sb = [Text.StringBuilder]::new(128)
[void][K]::GetWindowTextW([K]::GetForegroundWindow(), $sb, 128)
"foreground window: [$($sb.ToString())]"
foreach ($k in $Keys) {
  $scan = [byte][K]::MapVirtualKeyW([uint32]$k, 0)   # MAPVK_VK_TO_VSC
  [K]::keybd_event([byte]$k, $scan, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 40
  [K]::keybd_event([byte]$k, $scan, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 250
  "sent 0x{0:X2} with scan code 0x{1:X2}" -f $k, $scan
}
