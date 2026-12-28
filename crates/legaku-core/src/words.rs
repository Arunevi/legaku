//! Sebutan yang berbeda di tiap sistem, supaya kalimatnya selalu memakai kata yang dikenal pengguna.

/// Tempat barang yang dibuang.
pub const BIN: &str = if cfg!(windows) { "Recycle Bin" } else { "Tong Sampah" };
/// Aplikasi pengelola berkas bawaan.
pub const FILES: &str = if cfg!(windows) { "File Explorer" } else { "Finder" };
/// Komputernya.
pub const COMPUTER: &str = if cfg!(windows) { "PC" } else { "Mac" };
pub const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "macOS" };

/// Mengganti `{sampah}`, `{berkas}`, `{komputer}`, dan `{sistem}` di dalam kalimat.
pub fn fill(text: &str) -> String {
    text.replace("{sampah}", BIN).replace("{berkas}", FILES).replace("{komputer}", COMPUTER).replace("{sistem}", SYSTEM)
}
