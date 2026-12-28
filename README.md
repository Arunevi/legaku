# Legaku

Aplikasi Mac dan Windows untuk melihat apa yang memenuhi penyimpanan, lengkap dengan saran apa yang aman dihapus dan alasannya.

<p>
  <img src="docs/gambar/mac-terang-ringkasan.png" width="49%" alt="Layar Ringkasan di Mac">
  <img src="docs/gambar/mac-gelap-jelajahi.png" width="49%" alt="Layar Jelajahi di Mac">
</p>
<p>
  <img src="docs/gambar/windows-terang-berkas-kembar.png" width="49%" alt="Layar Berkas kembar di Windows">
  <img src="docs/gambar/windows-gelap-yang-bertambah.png" width="49%" alt="Layar Yang bertambah di Windows">
</p>

- **Ringkasan:** sisa ruang dan apa yang memakainya.
- **Bersihkan:** saran dalam tiga golongan, yaitu aman dihapus, perlu dilihat, dan diurus lewat aplikasinya.
- **Jelajahi:** peta ukuran semua folder. Klik kanan apa saja untuk pilihan lainnya.
- **Berkas kembar:** berkas yang isinya sama persis. Satu salinan selalu disimpan.
- **Copot aplikasi:** mencopot aplikasi beserta data dan cache yang ditinggalkannya.
- **Yang bertambah:** folder yang membesar sejak pemindaian sebelumnya.
- **Riwayat:** semua yang pernah dipindahkan, dan tombol untuk mengembalikannya.

Legaku tidak pernah menghapus permanen. Semuanya masuk ke Tong Sampah atau Recycle Bin dulu.

## Memasang

Unduh dari [halaman rilis](https://github.com/Arunevi/legaku/releases/latest).

**Mac** (macOS 13 ke atas, Apple Silicon maupun Intel)

1. Buka berkas `.dmg`, lalu seret Legaku ke Applications.
2. Saat pertama dibuka, macOS akan menahannya karena aplikasinya belum memakai sertifikat Apple Developer. Buka **Pengaturan Sistem > Privasi & Keamanan**, lalu pilih **Tetap Buka** (Open Anyway).
3. Ikuti petunjuk Akses Disk Penuh di layar pertama. Izin ini mungkin perlu diberikan lagi setelah memasang versi baru.

**Windows** (Windows 10 versi 1809 ke atas, 64-bit)

1. Buka berkas `.exe`. Tidak butuh izin admin.
2. Windows bisa menampilkan "Windows protected your PC" karena pemasangnya belum memakai sertifikat. Pilih **More info**, lalu **Run anyway**.

## Merakit sendiri

Butuh Rust, ditambah Xcode di Mac, atau Visual Studio Build Tools dan Inno Setup 6 di Windows.

```sh
./scripts/rakit.sh           # Mac
./scripts/rakit-windows.sh   # Windows, lewat Git Bash
```

Hasilnya ada di folder `dist`.

Tes mesinnya:

```sh
cargo test -p legaku-core
```

Alasan di balik rancangannya ada di [docs/rancangan.md](docs/rancangan.md).

Ditulis dengan Rust dan [GPUI](https://github.com/zed-industries/gpui). Ikon dari [Lucide](https://lucide.dev).
