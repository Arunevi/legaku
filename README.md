# Legaku

Aplikasi Mac untuk melihat apa yang memenuhi penyimpanan, lengkap dengan saran apa yang aman dihapus dan alasannya.

<p>
  <img src="docs/gambar/terang-ringkasan.png" width="49%" alt="Layar Ringkasan">
  <img src="docs/gambar/gelap-jelajahi.png" width="49%" alt="Layar Jelajahi">
</p>

- **Ringkasan:** sisa ruang dan apa yang memakainya.
- **Bersihkan:** saran dalam tiga golongan, yaitu aman dihapus, perlu dilihat, dan diurus lewat aplikasinya.
- **Jelajahi:** peta ukuran semua folder.
- **Riwayat:** semua yang pernah dipindahkan, dan tombol untuk mengembalikannya.

Legaku tidak pernah menghapus permanen. Semuanya masuk ke Tong Sampah dulu.

## Merakit sendiri

Butuh Mac dengan macOS 13 ke atas, Xcode, dan Rust.

```sh
./scripts/rakit.sh
```

Hasilnya ada di folder `dist`. Aplikasinya belum memakai sertifikat Apple Developer, jadi saat pertama dibuka macOS akan menahannya. Buka **Pengaturan Sistem > Privasi & Keamanan**, lalu pilih **Tetap Buka**.

Tes mesinnya:

```sh
cargo test -p legaku-core
```

Alasan di balik rancangannya ada di [docs/rancangan.md](docs/rancangan.md).

Ditulis dengan Rust dan [GPUI](https://github.com/zed-industries/gpui). Ikon dari [Lucide](https://lucide.dev).
