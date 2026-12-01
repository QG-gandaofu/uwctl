# Starts uwctl-tray elevated for a test run and WAITS for it. One UAC prompt.
#   pwsh -NoProfile -File launch-tray-test.ps1 [-Extra "--show","--demo"]
# The panel shows itself, switches office and back by itself (see --demo in
# app.rs) and quits after --quit-after seconds.
param(
  [string[]]$Extra = @("--show", "--demo"),
  [int]$QuitAfter = 75
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl-tray.exe"
$log = Join-Path $root "logs\tray-elevated.log"
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
$arguments = @($Extra) + @("--quit-after", "$QuitAfter", "--log", $log)
try {
  $p = Start-Process -FilePath $exe -Verb RunAs -ArgumentList $arguments -PassThru
  $null = $p.WaitForExit(200000)
  "elevated uwctl-tray exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
