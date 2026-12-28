# Memasang Legaku tanpa jendela, membukanya dengan data contoh, lalu mencopotnya lagi. Hanya untuk CI.
param([string]$Pemasang)
$ErrorActionPreference = "Stop"
$pasang = Start-Process -FilePath $Pemasang -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -PassThru -Wait
if ($pasang.ExitCode -ne 0) { throw "Pemasang berhenti dengan kode $($pasang.ExitCode)" }
$folder = Join-Path $env:LOCALAPPDATA "Programs\Legaku"
$program = Join-Path $folder "legaku.exe"
(Get-Item $program).VersionInfo | Format-List ProductName, ProductVersion, FileVersion
if (-not (Test-Path (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Legaku.lnk"))) { throw "Pintasan di menu Start tidak ada" }
$env:LEGAKU_CONTOH = Join-Path $env:RUNNER_TEMP "contoh-pemasang"
$env:LEGAKU_PERSEN = "5"
$proses = Start-Process -FilePath $program -PassThru
for ($i = 0; $i -lt 60 -and -not $proses.HasExited -and $proses.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 500; $proses.Refresh() }
Start-Sleep -Seconds 5
if ($proses.HasExited -or $proses.MainWindowHandle -eq 0) { throw "Legaku tidak terbuka, kode $($proses.ExitCode)" }
"Terbuka dengan judul: $($proses.MainWindowTitle)"
$proses.Kill(); $proses.WaitForExit()
Start-Process -FilePath (Join-Path $folder "unins000.exe") -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait
for ($i = 0; $i -lt 40 -and (Test-Path $program); $i++) { Start-Sleep -Milliseconds 500 }
if (Test-Path $program) { throw "Masih ada sisa setelah dicopot" }
"Terpasang, terbuka, dan tercopot bersih."
