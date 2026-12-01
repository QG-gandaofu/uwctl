# Phase 0: which EC register is the GPU temperature?
# Samples nvidia-smi and a few EC registers while a short Ollama run loads the
# GPU, then while it cools down. READ-ONLY for the EC. Run elevated (see
# launch-gputemp.ps1). Needs no interaction besides the UAC prompt.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "gputemp.log") -Append | Out-Null
$smi = "C:\Windows\System32\nvidia-smi.exe"
$ollama = Join-Path $env:LOCALAPPDATA "Programs\Ollama\ollama.exe"
$model = "llama3.2:3b"
$regs = @(0x43E, 0x449, 0x44C, 0x44F, 0x450, 0x451, 0x45A)
$t0 = Get-Date

function Sample([string]$phase) {
  $g = ((& $smi --query-gpu=temperature.gpu,utilization.gpu,power.draw --format=csv,noheader) -join "").Trim()
  $vals = (& $Exe raw read ($regs | ForEach-Object { "0x{0:X}" -f $_ }) | ForEach-Object { if ($_ -match '^(0x[0-9A-F]+) = (?:0x([0-9A-F]+)|\?\?)') { if ($matches[2]) { "$($matches[1])=$([Convert]::ToInt32($matches[2], 16))" } else { "$($matches[1])=??" } } }) -join "  "
  "{0,4}s  {1,-5}  {2,-22} {3}" -f [int]((Get-Date) - $t0).TotalSeconds, $phase, $g, $vals
}

"registers sampled: " + (($regs | ForEach-Object { "0x{0:X}" -f $_ }) -join " ")
$wasLoaded = [bool]((& $ollama ps 2>$null) -match [regex]::Escape($model))
"load model: $model (already loaded before the test: $wasLoaded)"
"--- idle, 3 samples 4 s apart ---"
1..3 | ForEach-Object { Sample "idle"; Start-Sleep -Seconds 4 }
"--- loading the GPU with an Ollama run ---"
$load = Start-Process -FilePath $ollama -ArgumentList @("run", $model, "Write a detailed 2000-word essay on the history of laptop cooling systems, with many examples.") -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $OutDir "gputemp-load.out.txt") -RedirectStandardError (Join-Path $OutDir "gputemp-load.err.txt")
$i = 0
while (-not $load.HasExited -and $i -lt 60) { Sample "load"; Start-Sleep -Seconds 2; $i++ }
if (-not $load.HasExited) { "load still running after $i samples: stopping it"; Stop-Process -Id $load.Id -Force }
"--- load finished after $i samples; cooling, 6 samples 5 s apart ---"
1..6 | ForEach-Object { Sample "cool"; Start-Sleep -Seconds 5 }
if (-not $wasLoaded) {
  "unloading $model (it was not loaded before the test)"
  & $ollama stop $model 2>&1 | Out-Null
} else {
  "leaving $model loaded, as it was before the test"
}
""
"finished"
Stop-Transcript | Out-Null
