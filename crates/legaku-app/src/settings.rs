//! Pilihan pengguna yang disimpan antar-pemakaian.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    /// Saran yang diminta tidak ditampilkan lagi: tanda pengenalnya dan judulnya.
    #[serde(default)]
    pub hidden: BTreeMap<String, String>,
    #[serde(skip)]
    file: PathBuf,
}

impl Settings {
    pub fn load(file: &Path) -> Self {
        let read = std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok()).unwrap_or_default();
        Self { file: file.to_owned(), ..read }
    }

    pub fn save(&self) {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let temp = self.file.with_extension("baru");
            std::fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
            std::fs::rename(&temp, &self.file)
        };
        if let Err(e) = write() {
            eprintln!("Pilihan tidak bisa disimpan: {e}");
        }
    }
}
