# How well does the fan curve cool? Loads every CPU thread for a while in
# one mode and records temperatures and fans, then puts the other mode back.
#   pwsh -NoProfile -File launch-fan-load-test.ps1            (gaming, 150 s, back to office)
#   pwsh -NoProfile -File launch-fan-load-test.ps1 -Seconds 120 -Mode gaming -Back gaming
# Run elevated with pwsh 7 (the launcher does): the EC reads need it.
param(
  [ValidateSet("gaming", "office")][string]$Mode = "gaming",
  [int]$Seconds = 150,
  [ValidateSet("gaming", "office")][string]$Back = "office",
  # run the load with Fan Boost on (fans at 100 %): the control for "would a
  # curve that goes to 100 % cool better than the OEM's 85 %?"
  [switch]$Boost
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Split-Path $PSScriptRoot
$uwctl = "C:\Program Files\uwctl\uwctl.exe"
if (-not (Test-Path $uwctl)) { throw "uwctl.exe is not installed" }
Start-Transcript -Path (Join-Path $root "logs\fan-load-test.log") -Append | Out-Null
"pwsh $($PSVersionTable.PSVersion)  elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

function Switch-Mode([string]$to) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  $out = & $uwctl mode $to --yes 2>&1
  $t.Stop()
  "mode $to : {0}" -f (($out | Where-Object { $_ -match "applied|did not keep|elapsed" }) -join " | ")
}
function Sample {
  $s = & $uwctl status 2>$null
  $cpu = ($s | Where-Object { $_ -match "^CPU\s" }) -replace "\s+", " "
  $gpu = ($s | Where-Object { $_ -match "^GPU\s" }) -replace "\s+", " "
  $m = [regex]::Match($cpu, "^CPU (\d+) .C fan (\d+) rpm duty (\d+) %")
  $g = [regex]::Match($gpu, "^GPU (\d+) .C fan (\d+) rpm duty (\d+) %")
  if (-not $m.Success) { "  (cannot read the status: line was '$cpu')" }
  [pscustomobject]@{
    CpuTemp = [int]$m.Groups[1].Value; CpuRpm = [int]$m.Groups[2].Value; CpuDuty = [int]$m.Groups[3].Value
    GpuTemp = [int]$g.Groups[1].Value; GpuRpm = [int]$g.Groups[2].Value; GpuDuty = [int]$g.Groups[3].Value
  }
}

"### before: idle"
$idle = Sample
"idle  CPU {0} C, fan {1} rpm {2} %   GPU {3} C, fan {4} rpm {5} %" -f $idle.CpuTemp, $idle.CpuRpm, $idle.CpuDuty, $idle.GpuTemp, $idle.GpuRpm, $idle.GpuDuty
"### switching to $Mode"
Switch-Mode $Mode

if ($Boost) {
  "### Fan Boost on"
  $b = [Diagnostics.Stopwatch]::StartNew()
  $null = & $uwctl boost on --yes 2>&1
  "boost on: {0:N1} s" -f $b.Elapsed.TotalSeconds
  Start-Sleep -Seconds 5
  $s = Sample; "with boost, before the load   CPU {0} C   fan {1} rpm {2} %" -f $s.CpuTemp, $s.CpuRpm, $s.CpuDuty
}

"### full load on all $([Environment]::ProcessorCount) threads for $Seconds s"
$loaders = 1..([Environment]::ProcessorCount) | ForEach-Object {
  Start-Process -FilePath "pwsh.exe" -WindowStyle Hidden -PassThru -ArgumentList "-NoProfile", "-Command", "`$end = (Get-Date).AddSeconds($Seconds + 20); `$x = 0.0; while ((Get-Date) -lt `$end) { `$x = [math]::Sqrt(`$x + 1.7) }"
}
$clock = [Diagnostics.Stopwatch]::StartNew()
$samples = @()
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
  $wait = 5 - ($clock.Elapsed.TotalSeconds % 5)
  if ($wait -gt 0) { Start-Sleep -Seconds $wait }
  $s = Sample
  $samples += $s
  "{0,4:N0} s   CPU {1,3} C   fan {2,5} rpm {3,3} %     GPU {4,3} C   fan {5,5} rpm {6,3} %" -f [int]$clock.Elapsed.TotalSeconds, $s.CpuTemp, $s.CpuRpm, $s.CpuDuty, $s.GpuTemp, $s.GpuRpm, $s.GpuDuty
}
$loaders | Stop-Process -Force -ErrorAction SilentlyContinue
$loaders | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue

$valid = @($samples | Where-Object { $_.CpuTemp -gt 0 })
$last = @($valid | Select-Object -Last 12)
$measure = if ($last.Count) { $last } else { $valid }
$stats = $measure | Measure-Object -Property CpuTemp, CpuRpm, CpuDuty -Average -Maximum
"### summary ($Mode curve, $Seconds s of load; the last minute counts as steady state)"
"CPU temperature: peak {0} C; steady state {1:N1} C" -f ($valid | Measure-Object CpuTemp -Maximum).Maximum, ($measure | Measure-Object CpuTemp -Average).Average
"CPU fan:         steady state {0:N0} rpm at {1:N0} % (peak {2} rpm)" -f ($measure | Measure-Object CpuRpm -Average).Average, ($measure | Measure-Object CpuDuty -Average).Average, ($valid | Measure-Object CpuRpm -Maximum).Maximum
"GPU temperature: peak {0} C; steady state {1:N1} C" -f ($valid | Measure-Object GpuTemp -Maximum).Maximum, ($measure | Measure-Object GpuTemp -Average).Average
"seconds until the CPU fan first reached 80 % duty: {0}" -f $(if ($hit = $valid | Where-Object { $_.CpuDuty -ge 80 } | Select-Object -First 1) { [array]::IndexOf($valid, $hit) * 5 } else { "never" })

if ($Boost) {
  "### Fan Boost off"
  $null = & $uwctl boost off --yes 2>&1
}

"### cooling down (60 s, no load)"
$clock.Restart()
while ($clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Seconds 10; $s = Sample; "{0,4:N0} s   CPU {1,3} C   fan {2,5} rpm {3,3} %" -f [int]$clock.Elapsed.TotalSeconds, $s.CpuTemp, $s.CpuRpm, $s.CpuDuty }

"### back to $Back"
Switch-Mode $Back
Stop-Transcript | Out-Null
