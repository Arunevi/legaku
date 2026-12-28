//! Catatan semua yang pernah dipindahkan, supaya bisa dikembalikan.

use crate::os;
use crate::trash::{Bin, Moved};
use crate::words;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    pub time: i64,
    /// Nama yang dikenal pengguna, misalnya "Cache Google Chrome".
    pub title: String,
    pub path: PathBuf,
    pub trashed: PathBuf,
    pub size: u64,
    pub inode: u64,
    #[serde(default)]
    pub restored: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    InTrash,
    Restored,
    /// Sudah tidak ada di Tong Sampah, artinya sudah dikosongkan.
    Emptied,
}

/// Berkas teks, satu baris JSON per catatan. Hanya ditambah, kecuali saat status berubah.
pub struct History {
    file: PathBuf,
    records: Vec<Record>,
}

impl History {
    pub fn open(file: PathBuf) -> Self {
        let records = fs::File::open(&file)
            .map(|f| io::BufReader::new(f).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect())
            .unwrap_or_default();
        Self { file, records }
    }

    /// Dari yang paling lama.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn add(&mut self, title: &str, moved: &Moved, time: i64) -> io::Result<()> {
        let record = Record {
            time,
            title: title.to_owned(),
            path: moved.target.path.clone(),
            trashed: moved.trashed.clone(),
            size: moved.target.size,
            inode: moved.target.inode,
            restored: false,
        };
        let line = serde_json::to_string(&record)?;
        // Tetap diingat selama aplikasi terbuka walaupun disk menolak menulis.
        self.records.push(record);
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&self.file)?;
        writeln!(f, "{line}")?;
        f.sync_data()
    }

    pub fn state(record: &Record) -> State {
        if record.restored {
            return State::Restored;
        }
        match os::meta(&record.trashed) {
            Ok(m) if m.inode == record.inode => State::InTrash,
            // Tanpa izin penuh, macOS bisa menolak mengintip Tong Sampah. Itu bukan berarti kosong.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => State::InTrash,
            _ => State::Emptied,
        }
    }

    /// Mengembalikan barang ke tempat asalnya. Tidak pernah menimpa sesuatu yang sudah ada di sana.
    pub fn restore(&mut self, index: usize, bin: &dyn Bin) -> Result<PathBuf, String> {
        let record = self.records.get_mut(index).ok_or("Catatannya tidak ditemukan.")?;
        match Self::state(record) {
            State::Restored => return Err("Ini sudah dikembalikan.".into()),
            State::Emptied => return Err(words::fill("Ini sudah tidak ada di {sampah}, jadi tidak bisa dikembalikan.")),
            State::InTrash => {}
        }
        if let Some(parent) = record.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Folder asalnya tidak bisa dibuat: {e}"))?;
        }
        os::rename_new(&record.trashed, &record.path).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => words::fill("Di tempat asalnya sudah ada yang bernama sama. Ambil lewat {sampah} di {berkas}."),
            _ => format!("{} menolak mengembalikannya: {e}", words::SYSTEM),
        })?;
        bin.restored(&record.trashed);
        record.restored = true;
        let path = record.path.clone();
        self.save().map_err(|e| format!("Sudah dikembalikan, tetapi riwayatnya gagal disimpan: {e}"))?;
        Ok(path)
    }

    fn save(&self) -> io::Result<()> {
        let temp = self.file.with_extension("baru");
        write_lines(&temp, &self.records)?;
        fs::rename(&temp, &self.file)
    }
}

fn write_lines(to: &Path, records: &[Record]) -> io::Result<()> {
    let mut f = io::BufWriter::new(fs::File::create(to)?);
    for r in records {
        serde_json::to_writer(&mut f, r)?;
        f.write_all(b"\n")?;
    }
    f.into_inner().map_err(|e| e.into_error())?.sync_data()
}
