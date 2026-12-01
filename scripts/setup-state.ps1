# What the installer should have left on the machine (or removed).
#   pwsh -NoProfile -File setup-state.ps1
$dir = "C:\Program Files\uwctl"
"--- files ---"
foreach ($name in "uwctl-tray.exe", "uwctl.exe", "uwctl-setup.exe") {
  $path = Join-Path $dir $name
  if (Test-Path $path) { "{0,-18} {1,10:N0} bytes" -f $name, (Get-Item $path).Length } else { "{0,-18} missing" -f $name }
}
"install directory exists: {0}" -f (Test-Path $dir)
"data directory exists:  {0} ({1})" -f (Test-Path "C:\ProgramData\uwctl"), ((Get-ChildItem "C:\ProgramData\uwctl" -ErrorAction SilentlyContinue | ForEach-Object Name) -join ", ")
"--- logon task ---"
$t = Get-ScheduledTask -TaskName "uwctl-mode" -ErrorAction SilentlyContinue
if ($t) { "exists: action [{0} {1}]  run level {2}  delay {3}" -f $t.Actions[0].Execute, $t.Actions[0].Arguments, $t.Principal.RunLevel, $t.Triggers[0].Delay } else { "missing" }
"--- Apps & features entry ---"
$k = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\uwctl"
if (Test-Path $k) { $p = Get-ItemProperty $k; "exists: {0} {1}  uninstall [{2}]" -f $p.DisplayName, $p.DisplayVersion, $p.UninstallString } else { "missing" }
"--- panel ---"
Get-CimInstance Win32_Process | Where-Object Name -eq "uwctl-tray.exe" | ForEach-Object { "running pid {0}: {1}" -f $_.ProcessId, $_.CommandLine }
if (-not (Get-Process uwctl-tray -ErrorAction SilentlyContinue)) { "not running" }
$icons = Get-ChildItem "HKCU:\Control Panel\NotifyIconSettings" -ErrorAction SilentlyContinue | Where-Object { (Get-ItemProperty $_.PSPath).ExecutablePath -like "*uwctl-tray.exe" }
foreach ($i in $icons) { "tray icon entry {0}: promoted {1}" -f $i.PSChildName, (Get-ItemProperty $i.PSPath).IsPromoted }
