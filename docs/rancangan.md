# Rancangan Legaku

## Yang dijanjikan ke pengguna

1. Legaku tidak pernah menghapus permanen. Semua masuk Tong Sampah, dan yang mengosongkannya selalu pengguna sendiri lewat Finder.
2. Setiap saran punya alasan dan akibatnya, dalam bahasa sehari-hari.
3. Yang tercentang otomatis hanya berkas yang dibuat ulang sendiri oleh aplikasinya.
4. Isi berkas tidak dibaca dan tidak ada yang dikirim ke internet.

## Tiga golongan saran

| Golongan | Contoh | Tercentang otomatis | Tombol pindah |
|---|---|---|---|
| Aman dihapus | cache aplikasi, unduhan npm/Homebrew/Cargo, DerivedData, log | ya, kecuali aplikasinya sedang terbuka | ada |
| Perlu dilihat | pemasang lama, berkas besar yang lama tidak diubah, `node_modules`, `target`, model AI, arsip Xcode | tidak pernah | ada |
| Lewat aplikasinya | perpustakaan Foto, cadangan iPhone, Docker, Simulator, Ollama, Tong Sampah | tidak | tidak ada, hanya langkahnya |

## Lapisan pengaman

Semua ada di `legaku-core/src/guard.rs` dan `trash.rs`, terpisah dari aturan saran dan tampilan.

- **Daftar izin.** Di luar folder rumah semuanya ditolak. Di dalam `Library` dan folder tersembunyi hanya tempat yang sudah dikenal yang boleh.
- **Selalu ditolak:** kunci dan sandi, perpustakaan foto/musik/video, bagian dalam paket dan `.git`, iCloud Drive dan layanan awan lain, yang dikunci macOS, disk lain, dan folder yang isinya tidak bisa dilihat.
- **Diperiksa ulang tepat sebelum dipindahkan:** barangnya masih sama (nomor inode, jenis, dan tanggalnya), bukan symlink, tidak ada symlink di jalurnya, dan aplikasi pemiliknya tertutup.
- **Bisa dikembalikan.** Setiap pemindahan dicatat di `~/Library/Application Support/Legaku/riwayat.jsonl`. Mengembalikan tidak pernah menimpa berkas lain.

## Menghitung ukuran dengan jujur

- Yang dihitung adalah ruang disk yang terpakai, bukan panjang berkas, jadi berkas berongga dan terkompresi tidak dibesar-besarkan.
- Hard link dihitung sekali. Salinan APFS yang memakai blok yang sama dikurangi dari angka "akan lega".
- Yang dipindai adalah `/System/Volumes/Data`, supaya folder yang muncul di dua alamat (firmlink) tidak terhitung dua kali.
- Berkas iCloud yang belum diunduh tidak dibuka, supaya memindai tidak memicu unduhan.

## Pilihan teknologi

- **Rust seluruhnya, tampilan memakai GPUI** (kerangka dari editor Zed). Dibanding Tauri: tidak ada webview dan tidak ada JavaScript, jadi lebih hemat memori dan tidak ada jembatan antara mesin dan tampilan. Dibanding egui: huruf dan tata letaknya lebih halus di Mac. Dibanding AppKit langsung: tampilannya bisa dicoba di Linux. Kekurangannya, GPUI belum versi 1.0, jadi versinya dikunci.
- **`getattrlistbulk`** membaca ratusan nama beserta ukurannya dalam satu panggilan, dibagi ke banyak pekerja tanpa kunci bersama.
- **Pohon padat.** Hanya folder dan berkas mulai 1 MB yang disimpan satu per satu. Sisanya dijumlahkan ke foldernya.

## Mencoba tanpa menyentuh berkas asli

```sh
LEGAKU_CONTOH=/tmp/contoh cargo run -p legaku
```

Ini membuat folder rumah buatan (sekitar 8 GB) dan memakai folder biasa sebagai Tong Sampah. Tambahkan `LEGAKU_PERSEN=5` supaya lebih kecil.
