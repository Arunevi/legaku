//! Tempat yang dipindai dan disimpan. Mode contoh memakai folder buatan, bukan berkas asli.

use legaku_core::disk::Disk;
use legaku_core::scan::{Options, default_threads};
use legaku_core::trash::{Bin, FolderBin};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct Config {
    pub home: PathBuf,
    pub scan: Options,
    pub bin: Arc<dyn Bin>,
    pub history: PathBuf,
    pub demo: bool,
}

impl Config {
    /// `LEGAKU_CONTOH=/folder` menyalakan mode contoh di folder itu.
    pub fn load() -> anyhow::Result<Self> {
        if let Some(root) = std::env::var_os("LEGAKU_CONTOH") {
            return Self::demo(&PathBuf::from(root));
        }
        let home =
            PathBuf::from(std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("folder rumah tidak ditemukan"))?).canonicalize()?;
        // Volume data memuat semua berkas pengguna. Memindainya langsung mencegah folder yang
        // muncul di dua alamat terhitung dua kali.
        let data = Path::new("/System/Volumes/Data");
        let scan = if data.is_dir() {
            Options { root: data.into(), shown_root: "/".into(), threads: default_threads() }
        } else {
            Options::new(&home)
        };
        #[cfg(target_os = "macos")]
        let bin: Arc<dyn Bin> = Arc::new(legaku_core::trash::SystemBin);
        #[cfg(not(target_os = "macos"))]
        let bin: Arc<dyn Bin> = Arc::new(FolderBin(home.join(".local/share/legaku-sampah")));
        Ok(Self { history: home.join("Library/Application Support/Legaku/riwayat.jsonl"), home, scan, bin, demo: false })
    }

    fn demo(root: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        let home = root.join("rumah");
        if !home.exists() {
            let percent = std::env::var("LEGAKU_PERSEN").ok().and_then(|p| p.parse().ok()).unwrap_or(25);
            legaku_core::sample::home(&home, percent)?;
        }
        Ok(Self {
            scan: Options::new(&home),
            bin: Arc::new(FolderBin(home.join(".Trash"))),
            history: root.join("riwayat.jsonl"),
            home,
            demo: true,
        })
    }

    pub fn disk(&self, scanned: u64) -> Disk {
        if self.demo {
            let (total, purgeable) = (121_000_000_000, 6_200_000_000);
            return Disk { total, free: total.saturating_sub(scanned + 58_000_000_000), purgeable };
        }
        Disk::read(&self.home).unwrap_or_default()
    }

    pub fn has_access(&self) -> bool {
        if self.demo {
            // Untuk mencoba layar permintaan izin tanpa mengubah pengaturan Mac.
            return std::env::var_os("LEGAKU_TANPA_IZIN").is_none();
        }
        legaku_core::system::has_full_disk_access()
    }
}
