# Starts install-logon-task.ps1 elevated with pwsh 7 and WAITS for it. One UAC
# prompt; the window is hidden. Passes -Mode and -Remove through. If pwsh 7
# cannot be elevated (and the prompt was not simply declined), the same script
# runs under Windows PowerShell.
param(
  [ValidateSet("gaming", "office")][string]$Mode = "gaming",
  [switch]$Remove
)
$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "install-logon-task.ps1"
$extra = @("-Mode", $Mode)
if ($Remove) { $extra += "-Remove" }
foreach ($shell in "pwsh.exe", "powershell.exe") {
  try {
    $p = Start-Process -FilePath $shell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList (@(
      "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"") + $extra)
    "elevated ($shell) install session exit code: " + $p.ExitCode
    break
  } catch {
    "LAUNCH FAILED ($shell): " + $_.Exception.Message
    if ($_.Exception.Message -match "canceled by the user|cancelled by the user|取消") { break }
  }
}
