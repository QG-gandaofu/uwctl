# A bare WinForms window that writes down every mouse event it receives,
# then gets a synthetic click from this same script. Tells whether
# injected mouse input reaches windows at all on this desktop.
param([Parameter(Mandatory = $true)][string]$Out)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Remove-Item $Out -ErrorAction SilentlyContinue
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class M {
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] p, int size);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int n);
  [DllImport("user32.dll")] public static extern IntPtr GetCapture();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
"@
$f = [Windows.Forms.Form]::new()
$f.Text = "mouse probe"; $f.Width = 300; $f.Height = 200
$f.TopMost = $true; $f.StartPosition = "CenterScreen"
$note = { param($s, $e) [IO.File]::AppendAllText($Out, ("{0} at {1},{2}" -f $e.GetType().Name.Replace("EventArgs", ""), $e.X, $e.Y) + [Environment]::NewLine) }
$f.Add_MouseDown($note); $f.Add_MouseUp($note); $f.Add_MouseClick($note); $f.Add_Click($note)
$f.Add_MouseMove({ param($s, $e) if ($e.Button -ne [Windows.Forms.MouseButtons]::None) { [IO.File]::AppendAllText($Out, ("move pressed " + $e.Button) + [Environment]::NewLine) } })
$t = [Windows.Forms.Timer]::new(); $t.Interval = 4000
$clicker = [Windows.Forms.Timer]::new(); $clicker.Interval = 1500
$clicked = $false
$clicker.Add_Tick({
  if ($clicked) { return }
  $clicked = $true
  [void][M]::SetThreadDpiAwarenessContext([IntPtr](-4))
  $w = [M]::GetSystemMetrics(78); $h = [M]::GetSystemMetrics(79)
  $x = [int]($w / 2); $y = [int]($h / 2 - 20)
  $m = [M+MOUSEINPUT]::new(); $m.dx = [int]($x * 65535 / ($w - 1)); $m.dy = [int]($y * 65535 / ($h - 1)); $m.dwFlags = 0x0001 -bor 0x8000
  $i = [M+INPUT]::new(); $i.type = 0; $i.mi = $m; [void][M]::SendInput(1, @($i), [Runtime.InteropServices.Marshal]::SizeOf([type][M+INPUT]))
  Start-Sleep -Milliseconds 150
  $d = [M+INPUT]::new(); $d.type = 0; $d.mi.dwFlags = 0x0002; [void][M]::SendInput(1, @($d), 40)
  Start-Sleep -Milliseconds 60
  $u = [M+INPUT]::new(); $u.type = 0; $u.mi.dwFlags = 0x0004; [void][M]::SendInput(1, @($u), 40)
  $cap = [M]::GetCapture(); $capPid = [uint32]0
  if ($cap -ne [IntPtr]::Zero) { [void][M]::GetWindowThreadProcessId($cap, [ref]$capPid) }
  [IO.File]::AppendAllText($Out, ("sent click at {0},{1}; mouse captured by hwnd {2} pid {3}" -f $x, $y, $cap, $capPid) + [Environment]::NewLine)
})
$f.Add_Shown({ $f.Activate(); $t.Start(); $clicker.Start() })
$t.Add_Tick({ $f.Close() })
[void]$f.ShowDialog()
Get-Content $Out -ErrorAction SilentlyContinue
