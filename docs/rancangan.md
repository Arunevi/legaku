# Rancangan Legaku

## Yang dijanjikan ke pengguna

1. Legaku tidak pernah menghapus permanen. Semua masuk Tong Sampah atau Recycle Bin, dan yang mengosongkannya selalu pengguna sendiri.
2. Setiap saran punya alasan dan akibatnya, dalam bahasa sehari-hari.
3. Yang tercentang otomatis hanya berkas yang dibuat ulang sendiri oleh aplikasinya.
4. Isi berkas hanya dibaca saat pengguna mencari berkas kembar, dan tidak ada yang dikirim ke internet.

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
- **Bisa dikembalikan.** Setiap pemindahan dicatat di `~/Library/Application Support/Legaku/riwayat.jsonl` (Windows: `%LOCALAPPDATA%\Legaku`). Mengembalikan tidak pernah menimpa berkas lain.

Dua fitur boleh menyentuh tempat yang biasanya ditolak, masing-masing lewat pintu pemeriksaannya sendiri:

- **Copot aplikasi** hanya untuk aplikasi pihak ketiga di folder Applications, dan sisanya hanya di tempat yang namanya persis milik aplikasi itu. Aplikasi bawaan sistem, aplikasi yang sedang terbuka, dan data yang dipakai bersama aplikasi lain ditolak.
- **Berkas kembar** membandingkan isi kedua berkas dari awal sampai akhir sekali lagi tepat sebelum salinannya dipindahkan. Kalau yang disimpan sudah hilang atau berubah, pemindahannya batal.

## Berkas kembar, dari yang murah ke yang mahal

1. Kelompokkan menurut ukuran. Ini sudah diketahui dari pemindaian, jadi tidak ada yang dibaca.
2. Baca sedikit di awal, tengah, dan akhir berkas yang ukurannya sama.
3. Baca seluruh isinya hanya untuk yang masih sama.

Yang dicari hanya berkas mulai 1 MB di folder pribadi. Hard link dan salinan APFS yang berbagi blok tidak dihitung kembar, karena memindahkannya tidak melegakan apa pun.

## Yang bertambah

Setiap selesai memindai, ukuran folder disimpan sebagai jejak kecil di komputer sendiri. Layar ini membandingkan jejak lama dengan hasil terbaru. Yang disimpan hanya nama folder dan ukurannya.

Hasil pindai terakhir juga disimpan, jadi saat dibuka lagi angkanya langsung tampil dan pemindaian baru berjalan di belakangnya. Sebelum hasil baru itu selesai, tidak ada yang bisa dipindahkan.

## Windows

- **Memindai** memakai `NtOpenFile` relatif ke folder induknya dan `GetFileInformationByHandleEx`, yang memberi nama, ukuran di disk, dan nomor berkas sekaligus. Junction dan symlink tidak diikuti.
- **Memindahkan** memakai `IFileOperation`. Windows menghapus permanen kalau Recycle Bin dimatikan atau barangnya melebihi jatahnya, dan membuang isi lama kalau jatahnya habis. Karena itu Legaku menghitung sendiri ruangnya dan menolak lebih dulu, lalu menyuruh pengguna mengosongkan atau memperbesar Recycle Bin.
- **Mencopot** menjalankan pencopot resmi milik aplikasinya. Setelah itu barulah sisa datanya ditawarkan untuk dipindahkan. Aplikasi dari Microsoft Store dicopot lewat Pengaturan.
- **OneDrive** dan layanan awan lain hanya bisa dilihat ukurannya, tidak bisa dipindahkan dari Legaku.

## Menghitung ukuran dengan jujur

- Yang dihitung adalah ruang disk yang terpakai, bukan panjang berkas, jadi berkas berongga dan terkompresi tidak dibesar-besarkan.
- Hard link dihitung sekali. Salinan APFS yang memakai blok yang sama dikurangi dari angka "akan lega".
- Yang dipindai adalah `/System/Volumes/Data`, supaya folder yang muncul di dua alamat (firmlink) tidak terhitung dua kali.
- Berkas iCloud yang belum diunduh tidak dibuka, supaya memindai tidak memicu unduhan.

## Pilihan teknologi

- **Rust seluruhnya, tampilan memakai GPUI** (kerangka dari editor Zed). Dibanding Tauri: tidak ada webview dan tidak ada JavaScript, jadi lebih hemat memori dan tidak ada jembatan antara mesin dan tampilan. Dibanding egui: huruf dan tata letaknya lebih halus di Mac. Dibanding AppKit langsung: tampilannya bisa dicoba di Linux. Kekurangannya, GPUI belum versi 1.0, jadi versinya dikunci.
- **`getattrlistbulk`** (Mac) membaca ratusan nama beserta ukurannya dalam satu panggilan, dibagi ke banyak pekerja tanpa kunci bersama.
- **Pohon padat.** Hanya folder dan berkas mulai 1 MB yang disimpan satu per satu. Sisanya dijumlahkan ke foldernya.

## Mencoba tanpa menyentuh berkas asli

```sh
LEGAKU_CONTOH=/tmp/contoh cargo run -p legaku
```

Ini membuat folder rumah buatan (sekitar 8 GB) dan memakai folder biasa sebagai Tong Sampah. Tambahkan `LEGAKU_PERSEN=5` supaya lebih kecil.

Dialog dan peringatan yang jarang muncul bisa dibuka dengan `LEGAKU_KEADAAN=pindah`, dan ukuran jendelanya diatur dengan `LEGAKU_UKURAN=920x620`. Daftar lengkapnya ada di `scripts/gambar.txt`. Pesan commit yang memuat `[gambar uji]` menyimpan gambar semuanya dari Mac dan Windows.
