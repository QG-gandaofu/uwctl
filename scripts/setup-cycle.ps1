# Exercises the installer end to end in one elevated session:
#   install  -> state   (files, task, Apps & features, panel running, icon)
#   uninstall, started from the install directory (the way Apps & features does it)
#            -> state   (everything gone, also the temporary copy)
#   install  -> state   (what the machine is left with)
# Run elevated with pwsh 7 (launch-setup-cycle.ps1); no interaction needed.
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Split-Path $PSScriptRoot
$setup = Join-Path $root "packaging\uwctl-setup\target\release\uwctl-setup.exe"
$installed = "C:\Program Files\uwctl\uwctl-setup.exe"
$logDir = Join-Path $root "logs"
Start-Transcript -Path (Join-Path $logDir "setup-cycle.log") -Append | Out-Null
$fail = 0

function State([string]$title) {
  ""
  "=== $title ==="
  & (Join-Path $PSScriptRoot "setup-state.ps1")
}
function Expect([bool]$condition, [string]$what) {
  if ($condition) { "  ok    $what" } else { "  FAIL  $what"; $script:fail++ }
}
function Run([string]$exe, [string]$arguments) {
  # not Start-Process -Wait: that waits for the children too, and the
  # installer's child is the panel, which is meant to keep running
  $p = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -WindowStyle Hidden
  $null = $p.WaitForExit(240000)
  Write-Host "  $exe $arguments -> exit code $($p.ExitCode)"
  return $p.ExitCode
}

"pwsh $($PSVersionTable.PSVersion)  elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$code = Run $setup "--silent"
Expect ($code -eq 0) "installer exit code 0"
State "after the first install"
Expect (Test-Path "C:\Program Files\uwctl\uwctl-tray.exe") "uwctl-tray.exe installed"
Expect (Test-Path "C:\Program Files\uwctl\uwctl.exe") "uwctl.exe installed"
Expect (Test-Path $installed) "the installer was copied next to them"
Expect ([bool](Get-ScheduledTask -TaskName "uwctl-mode" -ErrorAction SilentlyContinue)) "the logon task exists"
Expect (Test-Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\uwctl") "the Apps & features entry exists"
Expect ([bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue)) "the panel is running"
Expect (@(Get-ChildItem "HKCU:\Control Panel\NotifyIconSettings" | Where-Object { (Get-ItemProperty $_.PSPath).ExecutablePath -like "*\uwctl\uwctl-tray.exe" -and (Get-ItemProperty $_.PSPath).IsPromoted -eq 1 }).Count -ge 1) "the tray icon is set to always show (Windows records the path with the Program Files folder GUID)"

""
"=== uninstall, started from the install directory ==="
$code = Run $installed "--uninstall --silent"
Expect ($code -eq 0) "uninstaller exit code 0"
Start-Sleep -Seconds 9
State "after the uninstall"
Expect (-not (Test-Path "C:\Program Files\uwctl")) "the install directory is gone"
Expect (-not [bool](Get-ScheduledTask -TaskName "uwctl-mode" -ErrorAction SilentlyContinue)) "the logon task is gone"
Expect (-not (Test-Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\uwctl")) "the Apps & features entry is gone"
Expect (-not [bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue)) "the panel is not running"
Expect (@(Get-ChildItem (Join-Path $env:LOCALAPPDATA "Temp") -Filter "uwctl-setup-*.exe" -ErrorAction SilentlyContinue).Count -eq 0) "the temporary copy removed itself"

""
"=== the final install ==="
$code = Run $setup "--silent"
Expect ($code -eq 0) "installer exit code 0"
State "after the final install"
Expect ([bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue)) "the panel is running"
$version = (Select-String -Path (Join-Path (Split-Path $PSScriptRoot) "Cargo.toml") -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
Expect ((& "C:\Program Files\uwctl\uwctl.exe" --version) -match [regex]::Escape($version)) "uwctl.exe reports version $version"

""
"RESULT: $(if ($fail) { "FAILED ($fail)" } else { "all checks passed" })"
Stop-Transcript | Out-Null
exit $fail
