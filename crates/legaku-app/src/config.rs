//! Tempat yang dipindai dan disimpan. Mode contoh memakai folder buatan, bukan berkas asli.

use legaku_core::disk::Disk;
use legaku_core::os;
use legaku_core::scan::Options;
use legaku_core::trash::{Bin, FolderBin};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Nama berkas yang panjang di mode contoh, untuk memastikan tampilannya tetap rapi.
pub const LONG_NAME: &str =
    "Rekaman layar rapat mingguan tim produk dan pemasaran bersama semua cabang, 14 Desember 2026 pukul 09.30 (salinan terakhir).mov";

#[derive(Clone)]
pub struct Config {
    pub home: PathBuf,
    pub scan: Options,
    pub bin: Arc<dyn Bin>,
    /// Tempat Legaku menyimpan catatannya sendiri.
    pub data: PathBuf,
    pub demo: bool,
}

impl Config {
    /// `LEGAKU_CONTOH=/folder` menyalakan mode contoh di folder itu.
    pub fn load() -> anyhow::Result<Self> {
        if let Some(root) = std::env::var_os("LEGAKU_CONTOH") {
            return Self::demo(&PathBuf::from(root));
        }
        let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let home = std::env::var_os(variable).ok_or_else(|| anyhow::anyhow!("folder rumah tidak ditemukan"))?;
        let home = os::canonical(Path::new(&home))?;
        // Di Mac, volume data memuat semua berkas pengguna. Memindainya langsung mencegah folder
        // yang muncul di dua alamat terhitung dua kali.
        let mac = Path::new("/System/Volumes/Data");
        let scan = if mac.is_dir() {
            Options { shown_root: "/".into(), ..Options::new(mac) }
        } else if cfg!(windows) {
            Options::new(home.ancestors().last().unwrap_or(&home))
        } else {
            Options::new(&home)
        };
        #[cfg(any(target_os = "macos", windows))]
        let bin: Arc<dyn Bin> = Arc::new(legaku_core::trash::SystemBin);
        #[cfg(not(any(target_os = "macos", windows)))]
        let bin: Arc<dyn Bin> = Arc::new(FolderBin(home.join(".local/share/legaku-sampah")));
        let data = home.join(if cfg!(windows) { r"AppData\Local\Legaku" } else { "Library/Application Support/Legaku" });
        Ok(Self { data, home, scan, bin, demo: false })
    }

    fn demo(root: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(root)?;
        let root = os::canonical(root)?;
        let home = root.join("rumah");
        let config = Self {
            scan: Options::new(&home),
            bin: Arc::new(FolderBin(demo_bin(&home))),
            data: root.join("data"),
            home: home.clone(),
            demo: true,
        };
        if !home.exists() {
            let percent = std::env::var("LEGAKU_PERSEN").ok().and_then(|p| p.parse().ok()).unwrap_or(25);
            legaku_core::sample::home(&home, percent)?;
            legaku_core::sample::file(&config.long_named(), 60_000_000, 20)?;
            legaku_core::sample::trail(&home, &config.trail(), crate::app::now())?;
        }
        Ok(config)
    }

    pub fn long_named(&self) -> PathBuf {
        self.home.join("Documents").join("Nama panjang").join(LONG_NAME)
    }
    pub fn demo_bin(&self) -> PathBuf {
        demo_bin(&self.home)
    }
    pub fn history(&self) -> PathBuf {
        self.data.join("riwayat.jsonl")
    }
    pub fn trail(&self) -> PathBuf {
        self.data.join("jejak")
    }
    pub fn last_result(&self) -> PathBuf {
        self.data.join("hasil-terakhir")
    }
    pub fn settings(&self) -> PathBuf {
        self.data.join("pengaturan.json")
    }

    pub fn disk(&self, scanned: u64) -> Disk {
        if self.demo {
            let (total, purgeable) = (121_000_000_000, if cfg!(windows) { 0 } else { 6_200_000_000 });
            return Disk { total, free: total.saturating_sub(scanned + 58_000_000_000), purgeable };
        }
        Disk::read(&self.home).unwrap_or_default()
    }

    /// Perubahan yang lebih kecil dari ini tidak dilaporkan.
    pub fn min_change(&self) -> u64 {
        if self.demo { 10_000_000 } else { 100_000_000 }
    }

    pub fn has_access(&self) -> bool {
        if self.demo {
            // Untuk mencoba layar permintaan izin tanpa mengubah pengaturan Mac.
            return std::env::var_os("LEGAKU_TANPA_IZIN").is_none();
        }
        legaku_core::system::has_full_disk_access()
    }
}

/// Tong Sampah buatan di mode contoh.
fn demo_bin(home: &Path) -> PathBuf {
    home.join(if cfg!(windows) { "$Recycle.Bin" } else { ".Trash" })
}
