# Registers the logon task that starts the tray panel with administrator
# rights, and starts it once as a test. Run elevated with pwsh 7
# (launch-install.ps1).
#
#   uwctl-mode   30 s after logon, highest privileges:
#                dist\uwctl-tray.exe --log logs\tray.log
#                (the panel applies the gaming mode when it starts)
#
# dist\uwctl.exe, the command-line tool, is copied along so both run from the
# same build.
param(
  [ValidateSet("gaming", "office")][string]$Mode = "gaming",
  # remove the task instead of (re)registering it
  [switch]$Remove
)
$ErrorActionPreference = "Stop"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Split-Path $PSScriptRoot
$taskName = "uwctl-mode"
$built = Join-Path $root "target\release"
$distDir = Join-Path $root "dist"
$distTray = Join-Path $distDir "uwctl-tray.exe"
$distCli = Join-Path $distDir "uwctl.exe"
$logDir = Join-Path $root "logs"
$trayLog = Join-Path $logDir "tray.log"
New-Item -ItemType Directory -Path $logDir, $distDir -Force | Out-Null
Start-Transcript -Path (Join-Path $logDir "install.log") -Append | Out-Null
$code = 0
try {
  "pwsh $($PSVersionTable.PSVersion)  elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

  if ($Remove) {
    Get-Process uwctl-tray -ErrorAction SilentlyContinue | Stop-Process -Force
    if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
      Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
      "removed task $taskName"
    } else {
      "task $taskName is not registered"
    }
  } else {
    foreach ($name in "uwctl-tray.exe", "uwctl.exe") {
      $built_exe = Join-Path $built $name
      if (-not (Test-Path $built_exe)) { throw "build first: $built_exe not found" }
    }
    # both must be able to write: the dry run must know the mode command
    $dry = & (Join-Path $built "uwctl.exe") mode $Mode 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or $dry -notmatch "dry run: nothing was written") {
      throw "target\release\uwctl.exe cannot write (read-only build?). Rebuild with: cargo build --release --workspace --features uwctl/writes"
    }
    Get-Process uwctl-tray -ErrorAction SilentlyContinue | Stop-Process -Force
    # the exe stays locked until the process is really gone
    $gone = (Get-Date).AddSeconds(10)
    while ((Get-Process uwctl-tray -ErrorAction SilentlyContinue) -and (Get-Date) -lt $gone) { Start-Sleep -Milliseconds 250 }
    if (Get-Process uwctl-tray -ErrorAction SilentlyContinue) { throw "uwctl-tray did not exit; stop it and run again" }
    Copy-Item (Join-Path $built "uwctl-tray.exe") $distTray -Force
    Copy-Item (Join-Path $built "uwctl.exe") $distCli -Force
    "installed $distTray  (sha256 " + (Get-FileHash $distTray -Algorithm SHA256).Hash + ")"
    "installed $distCli  (sha256 " + (Get-FileHash $distCli -Algorithm SHA256).Hash + ")"

    $me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $me
    $trigger.Delay = "PT30S"
    $action = New-ScheduledTaskAction -Execute $distTray -Argument "--mode $Mode --log `"$trayLog`"" -WorkingDirectory $distDir
    $principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero)
    $description = "uwctl tray panel: applies the $Mode mode and offers modes, Fan Boost, temperatures and fans; starts 30 s after logon as administrator"
    Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Description $description -Force | Out-Null
    $t = Get-ScheduledTask -TaskName $taskName
    if (-not $t.Actions[0].Arguments) { throw "the task was registered without its arguments" }
    "registered: {0}  state {1}  run level {2}  at logon of {3}, delay {4}" -f $taskName, $t.State, $t.Principal.RunLevel, $t.Principal.UserId, $t.Triggers[0].Delay
    "  action: $($t.Actions[0].Execute) $($t.Actions[0].Arguments)"

    "### self-test: the task is started now (the panel stays running afterwards)"
    $before = @(Get-Content $trayLog -ErrorAction SilentlyContinue).Count
    Start-ScheduledTask -TaskName $taskName
    $deadline = (Get-Date).AddSeconds(90)
    do {
      Start-Sleep -Seconds 2
      $lines = @(Get-Content $trayLog -ErrorAction SilentlyContinue)
      $new = @($lines | Select-Object -Skip $before)
      $running = [bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue)
      $read = @($new | Where-Object { $_ -match "reading:|cannot|Unreachable" }).Count -gt 0
    } while (-not $read -and $running -and (Get-Date) -lt $deadline)
    "uwctl-tray running: $running"
    "--- new lines in tray.log ---"
    $new
    # Windows puts a new icon into the hidden overflow area until the user
    # drags it out; the panel is opened by clicking the icon, so keep it on the taskbar
    $icon = Get-ChildItem "HKCU:\Control Panel\NotifyIconSettings" -ErrorAction SilentlyContinue | Where-Object { (Get-ItemProperty $_.PSPath).ExecutablePath -eq $distTray -and (Get-ItemProperty $_.PSPath).IsPromoted -ne 1 }
    if ($icon) {
      foreach ($k in $icon) { Set-ItemProperty $k.PSPath -Name IsPromoted -Value 1 -Type DWord }
      "tray icon set to always show; the panel is restarted so Explorer applies it"
      Get-Process uwctl-tray -ErrorAction SilentlyContinue | Stop-Process -Force
      for ($i = 0; $i -lt 40 -and (Get-Process uwctl-tray -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
      Start-ScheduledTask -TaskName $taskName
      Start-Sleep -Seconds 5
      "uwctl-tray running: $([bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue))"
    }
    if (-not $read) { $code = 1 }
  }
} catch {
  "FAILED: $($_.Exception.Message)"
  $code = 1
} finally {
  Stop-Transcript | Out-Null
}
exit $code
