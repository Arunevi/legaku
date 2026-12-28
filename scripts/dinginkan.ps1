# Mengosongkan cache berkas Windows, supaya pengukuran berikutnya membaca dari disk. Butuh admin.
$ErrorActionPreference = "Stop"
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Cache {
  [StructLayout(LayoutKind.Sequential, Pack = 4)] struct Hak { public int Jumlah; public long Nomor; public int Sifat; }
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr p, int a, out IntPtr t);
  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool LookupPrivilegeValue(string s, string n, out long l);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool AdjustTokenPrivileges(IntPtr t, bool d, ref Hak h, int n, IntPtr a, IntPtr b);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetSystemFileCacheSize(IntPtr min, IntPtr max, int f);
  [DllImport("ntdll.dll")] static extern int NtSetSystemInformation(int c, ref int v, int n);
  static void Nyalakan(string nama) {
    IntPtr t; Hak h = new Hak { Jumlah = 1, Sifat = 2 };
    if (!OpenProcessToken(GetCurrentProcess(), 0x28, out t) || !LookupPrivilegeValue(null, nama, out h.Nomor)
        || !AdjustTokenPrivileges(t, false, ref h, 0, IntPtr.Zero, IntPtr.Zero) || Marshal.GetLastWin32Error() != 0)
      throw new Exception("hak " + nama + " tidak bisa dinyalakan");
  }
  public static void Kosongkan() {
    Nyalakan("SeProfileSingleProcessPrivilege"); Nyalakan("SeIncreaseQuotaPrivilege");
    if (!SetSystemFileCacheSize(new IntPtr(-1), new IntPtr(-1), 0)) throw new Exception("cache berkas tidak bisa dikosongkan");
    foreach (int perintah in new[] { 2, 3, 4 }) {
      int p = perintah, hasil = NtSetSystemInformation(80, ref p, 4);
      if (hasil != 0) throw new Exception("perintah " + p + " ditolak: " + hasil.ToString("X"));
    }
  }
}
"@
[Cache]::Kosongkan()
