# Runs fan-load-test.ps1 elevated with pwsh 7 and WAITS for it. One UAC
# prompt; about five minutes; the fans will be loud.
#   pwsh -NoProfile -File launch-fan-load-test.ps1 [-Seconds 150] [-Mode gaming] [-Back office]
param(
  [ValidateSet("gaming", "office")][string]$Mode = "gaming",
  [int]$Seconds = 150,
  [ValidateSet("gaming", "office")][string]$Back = "office",
  [switch]$Boost
)
$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "fan-load-test.ps1"
try {
  $arguments = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"", "-Mode", $Mode, "-Seconds", "$Seconds", "-Back", $Back)
  if ($Boost) { $arguments += "-Boost" }
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList $arguments
  "elevated fan load test exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
