# Mengambil gambar jendela Legaku dengan folder rumah buatan. Hanya jalan di Windows.
# Pemakaian: scripts/gambar-windows.ps1 <legaku.exe> <folder hasil>
# Daftarnya ada di scripts/gambar.txt.
param([string]$Program, [string]$Hasil)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Jendela {
  [StructLayout(LayoutKind.Sequential)] public struct Kotak { public int Kiri, Atas, Kanan, Bawah; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out Kotak k, int n);
}
"@
# Layar bawaan mesin CI kecil sekali, jadi jendelanya terpotong.
Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null
[Jendela]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force (Join-Path $Hasil "uji") | Out-Null
$kerja = Join-Path $env:RUNNER_TEMP "legaku-gambar"
$env:LEGAKU_CONTOH = Join-Path $kerja "contoh"
if (-not $env:LEGAKU_PERSEN) { $env:LEGAKU_PERSEN = "20" }
New-Item -ItemType Directory -Force $kerja | Out-Null

$daftar = Get-Content (Join-Path $PSScriptRoot "gambar.txt") | Where-Object { $_ -match "^(semua|windows)\|" }
foreach ($satu in $daftar) {
  $null, $warna, $layar, $keadaan, $ukuran, $nama = $satu.Split("|")
  $env:LEGAKU_WARNA = $warna; $env:LEGAKU_LAYAR = $layar; $env:LEGAKU_KEADAAN = $keadaan; $env:LEGAKU_UKURAN = $ukuran
  $catatan = Join-Path $kerja "galat.txt"
  $proses = Start-Process -FilePath $Program -PassThru -RedirectStandardError $catatan
  for ($i = 0; $i -lt 120 -and -not $proses.HasExited -and $proses.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 500; $proses.Refresh() }
  Start-Sleep -Seconds 6
  Get-Content $catatan | Select-Object -First 10
  if ($proses.HasExited -or $proses.MainWindowHandle -eq 0) { throw "Jendela $nama tidak muncul, kode $($proses.ExitCode)" }
  $h = $proses.MainWindowHandle
  [Jendela]::ShowWindow($h, 9) | Out-Null
  [Jendela]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 700
  $k = New-Object Jendela+Kotak
  [Jendela]::DwmGetWindowAttribute($h, 9, [ref]$k, 16) | Out-Null
  if ($keadaan -eq "petunjuk") {
    # Mendiamkan tetikus di atas satu kotak sampai petunjuknya muncul.
    foreach ($geser in 0, 4) { [Jendela]::SetCursorPos($k.Kiri + 400 + $geser, $k.Atas + 320) | Out-Null; Start-Sleep -Milliseconds 300 }
    Start-Sleep -Seconds 2
  }
  $w = $k.Kanan - $k.Kiri - 2; $t = $k.Bawah - $k.Atas - 2
  $gambar = New-Object System.Drawing.Bitmap $w, $t
  $g = [System.Drawing.Graphics]::FromImage($gambar)
  $g.CopyFromScreen($k.Kiri + 1, $k.Atas + 1, 0, 0, $gambar.Size)
  $gambar.Save((Join-Path $Hasil ($nama -replace "([^/]+)$", 'windows-$1.png')))
  $proses.Refresh()
  "$nama ${w}x$t memori $([math]::Round($proses.WorkingSet64 / 1MB)) MB, prosesor $([math]::Round($proses.TotalProcessorTime.TotalSeconds, 1)) dtk"
  $proses.Kill(); $proses.WaitForExit()
}
