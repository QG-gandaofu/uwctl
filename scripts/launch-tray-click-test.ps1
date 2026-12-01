# Starts tray-click-test.ps1 elevated with pwsh 7 and WAITS for it. One UAC
# prompt. The test moves the mouse a few times; it only clicks the tray icon
# and inside the panel.
$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "tray-click-test.ps1"
foreach ($shell in "pwsh.exe", "powershell.exe") {
  try {
    $p = Start-Process -FilePath $shell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
      "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"")
    "elevated ($shell) click test exit code: " + $p.ExitCode
    break
  } catch {
    "LAUNCH FAILED ($shell): " + $_.Exception.Message
    if ($_.Exception.Message -match "canceled by the user|cancelled by the user|取消") { break }
  }
}
