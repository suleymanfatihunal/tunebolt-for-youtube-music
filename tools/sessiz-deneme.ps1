# TuneBolt'u sessiz, ekran disinda ve ayri veri klasoruyle dener. Windows ses karistiricisina dokunmaz.
param([string]$Cizici = '')
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSScriptRoot
$data = Join-Path $here 'deneme-veri'
New-Item -ItemType Directory -Force $data | Out-Null
$load = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
"islemci yuku: %$load"
if ($load -gt 60) { 'Makine mesgul, deneme yapilmadi.'; exit 2 }
$env:TUNEBOLT_TRIAL = '1'
$env:TUNEBOLT_DATA = $data
if ($Cizici) { $env:TUNEBOLT_RENDERER = $Cizici }
$p = Start-Process (Join-Path $here 'TuneBolt.exe') -PassThru
$watch = [Diagnostics.Stopwatch]::StartNew()
$cpu = 0
while (-not $p.HasExited -and $watch.Elapsed.TotalSeconds -lt 100) {
    Start-Sleep 5
    $p.Refresh()
    if ($p.HasExited) { break }
    $pws = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate
    $now = $p.TotalProcessorTime.TotalSeconds
    '{0,3:N0} sn  PWS {1,6:N1} MB  private {2,6:N1} MB  islemci {3,5:N2} sn' -f $watch.Elapsed.TotalSeconds, ($pws / 1MB), ($p.PrivateMemorySize64 / 1MB), ($now - $cpu)
    $cpu = $now
}
if (-not $p.HasExited) { Stop-Process -Id $p.Id; 'sure doldu, kapatildi' } else { "cikis kodu: $($p.ExitCode)" }
Get-Content (Join-Path $data 'tunebolt.log') -Encoding utf8
