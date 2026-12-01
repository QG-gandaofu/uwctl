# Phase 0 probe: READ-ONLY register access through uwctl.
# Run elevated (see launch-probe.ps1). This script never writes to the EC:
# the uwctl build it uses has no write path at all.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$log = Join-Path $OutDir "probe.log"
Start-Transcript -Path $log -Append | Out-Null
"elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"exe: $Exe  (sha256 " + (Get-FileHash $Exe -Algorithm SHA256).Hash + ")"

function Run([string]$name, [string[]]$UwArgs) {
  ""
  "=== uwctl $($UwArgs -join ' ') ==="
  $out = Join-Path $OutDir "$name.txt"
  & $Exe @UwArgs --timing --out $out
  "exit code: $LASTEXITCODE"
}

Run "instances-probe"    @("instances", "--probe")
Run "id"                 @("id")
Run "status"             @("status")
Run "dump-0x0700-0x07FF" @("raw", "dump", "0x700", "0x7FF", "--format", "pairs")
Run "dump-0x0400-0x04FF" @("raw", "dump", "0x400", "0x4FF", "--format", "pairs")
Run "dump-0x0F00-0x0F7F" @("raw", "dump", "0xF00", "0xF7F", "--format", "pairs")
Run "high-addresses"     @("raw", "dump", "0x1800", "0x180F", "--format", "pairs")
""
"probe finished"
Stop-Transcript | Out-Null
