# Mengambil gambar jendela Legaku dengan folder rumah buatan. Hanya jalan di Windows.
# Pemakaian: scripts/gambar-windows.ps1 <legaku.exe> <folder hasil>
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
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out Kotak k, int n);
}
"@
# Layar bawaan mesin CI kecil sekali, jadi jendelanya terpotong.
try { Set-DisplayResolution -Width 1600 -Height 1000 -Force -ErrorAction Stop } catch { try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { "Ukuran layar tidak bisa diubah: $_" } }
[Jendela]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force $Hasil | Out-Null
$kerja = Join-Path $env:RUNNER_TEMP "legaku-gambar"
$env:LEGAKU_CONTOH = Join-Path $kerja "contoh"
if (-not $env:LEGAKU_PERSEN) { $env:LEGAKU_PERSEN = "20" }
New-Item -ItemType Directory -Force $kerja | Out-Null

$daftar = @(@("terang", "Ringkasan"), @("terang", "Copot aplikasi"), @("gelap", "Jelajahi"), @("terang", "Berkas kembar"), @("gelap", "Yang bertambah"), @("terang", "Bersihkan"))
foreach ($satu in $daftar) {
  $env:LEGAKU_WARNA = $satu[0]; $env:LEGAKU_LAYAR = $satu[1]
  $catatan = Join-Path $kerja "galat.txt"
  $proses = Start-Process -FilePath $Program -PassThru -RedirectStandardError $catatan
  for ($i = 0; $i -lt 120 -and -not $proses.HasExited -and $proses.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 500; $proses.Refresh() }
  Start-Sleep -Seconds 6
  Get-Content $catatan | Select-Object -First 10
  if ($proses.HasExited -or $proses.MainWindowHandle -eq 0) { throw "Jendela $($satu[1]) tidak muncul, kode $($proses.ExitCode)" }
  $h = $proses.MainWindowHandle
  [Jendela]::ShowWindow($h, 9) | Out-Null
  [Jendela]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 700
  $k = New-Object Jendela+Kotak
  [Jendela]::DwmGetWindowAttribute($h, 9, [ref]$k, 16) | Out-Null
  $w = $k.Kanan - $k.Kiri; $t = $k.Bawah - $k.Atas
  $gambar = New-Object System.Drawing.Bitmap $w, $t
  $g = [System.Drawing.Graphics]::FromImage($gambar)
  $g.CopyFromScreen($k.Kiri, $k.Atas, 0, 0, $gambar.Size)
  $nama = "windows-$($satu[0])-$($satu[1].ToLower().Replace(' ', '-')).png"
  $gambar.Save((Join-Path $Hasil $nama))
  $proses.Refresh()
  "$nama ${w}x$t memori $([math]::Round($proses.WorkingSet64 / 1MB)) MB, prosesor $([math]::Round($proses.TotalProcessorTime.TotalSeconds, 1)) dtk"
  $proses.Kill(); $proses.WaitForExit()
}
