//! Penjaga terakhir sebelum apa pun dipindahkan.
//!
//! Prinsipnya daftar izin, bukan daftar larangan: di luar folder rumah pengguna semuanya ditolak,
//! dan di dalam `Library` serta folder tersembunyi hanya tempat yang sudah dikenal yang boleh.
//! Modul ini tidak percaya pada aturan rekomendasi maupun tampilan; semuanya diperiksa ulang.

use crate::tree::{NodeId, Tree, flag};
use std::ffi::OsStr;
use std::fmt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Satu berkas atau folder yang akan dipindahkan, persis seperti saat dipindai.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub inode: u64,
    pub is_dir: bool,
    pub size: u64,
    /// Untuk berkas: waktu perubahan saat dipindai.
    pub mtime: i64,
}

impl Target {
    pub fn from_tree(tree: &Tree, id: NodeId) -> Self {
        let n = tree.node(id);
        Self { path: tree.path(id), inode: n.inode, is_dir: n.is_dir(), size: n.reclaimable(), mtime: n.mtime }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Alamatnya bukan alamat lengkap yang bersih.
    BadPath,
    OutsideHome,
    /// Folder utama seperti Dokumen atau Library.
    MainFolder,
    /// Data atau pengaturan aplikasi.
    AppData,
    /// Sudah berada di Tong Sampah.
    InTrash,
    /// Kunci, sandi, dan sejenisnya.
    Secret,
    /// Bagian dalam sebuah paket, misalnya perpustakaan foto atau aplikasi.
    InsidePackage,
    Library,
    Cloud,
    Locked,
    /// Ada bagian yang tidak bisa dibaca, jadi isinya tidak diketahui.
    Unseen,
    Gone,
    Changed,
    Link,
    OtherDisk,
    InUse(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadPath => "Alamat berkasnya tidak jelas, jadi tidak disentuh.",
            Self::OutsideHome => "Ini di luar folder pribadimu dan bisa dipakai sistem.",
            Self::MainFolder => "Ini folder utama Mac. Isinya boleh dipilih satu per satu, foldernya jangan.",
            Self::AppData => "Ini data atau pengaturan aplikasi. Kalau hilang, aplikasinya bisa rusak.",
            Self::InTrash => "Ini sudah di Tong Sampah. Kosongkan lewat Finder kalau sudah yakin.",
            Self::Secret => "Ini berisi kunci atau sandi, jadi selalu dilindungi.",
            Self::InsidePackage => "Ini bagian dalam sebuah paket. Mengambil sebagian isinya bisa merusak semuanya.",
            Self::Library => "Ini perpustakaan foto, musik, atau video. Kelola lewat aplikasinya.",
            Self::Cloud => "Ini tersimpan di iCloud atau layanan awan. Menghapusnya di sini juga menghapusnya di perangkat lain.",
            Self::Locked => "macOS mengunci ini.",
            Self::Unseen => "Sebagian isinya tidak bisa dilihat, jadi belum bisa dipastikan aman.",
            Self::Gone => "Sudah tidak ada di tempatnya.",
            Self::Changed => "Berubah sejak dipindai. Pindai ulang dulu supaya aman.",
            Self::Link => "Ini hanya penunjuk ke tempat lain.",
            Self::OtherDisk => "Ini ada di disk lain.",
            Self::InUse(app) => return write!(f, "{app} sedang terbuka. Tutup dulu aplikasinya."),
        })
    }
}

pub struct Guard {
    home: PathBuf,
    device: u64,
}

/// Folder rumah bawaan macOS.
const MAIN_FOLDERS: &[&str] =
    &["Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures", "Public", "Sites"];

/// Paket yang isinya satu kesatuan.
const LIBRARIES: &[&str] =
    &["photoslibrary", "photolibrary", "aplibrary", "musiclibrary", "tvlibrary", "imovielibrary", "fcpbundle", "logicx", "band"];
const PACKAGES: &[&str] =
    &["app", "sparsebundle", "backupbundle", "utm", "pvm", "vmwarevm", "vbox", "bundle", "framework", "pkg", "xcarchive"];

/// Tempat di dalam `Library` yang isinya boleh dipindahkan. `*` berarti satu nama apa saja.
/// Yang boleh hanya sesuatu di bawah pola ini, bukan foldernya sendiri.
const LIBRARY_ALLOWED: &[&[&str]] = &[
    &["Caches"],
    &["Logs"],
    &["Containers", "*", "Data", "Library", "Caches"],
    &["Developer", "Xcode", "DerivedData"],
    &["Developer", "Xcode", "Archives"],
    &["Developer", "Xcode", "iOS DeviceSupport"],
    &["Developer", "Xcode", "watchOS DeviceSupport"],
    &["Developer", "Xcode", "tvOS DeviceSupport"],
    &["Developer", "CoreSimulator", "Caches"],
];

/// Folder cache di dalam `Library/Application Support/<aplikasi>`.
pub const APP_CACHE_NAMES: &[&str] =
    &["Cache", "Code Cache", "GPUCache", "CachedData", "CachedExtensionVSIXs", "DawnCache", "GrShaderCache", "ShaderCache"];

/// Folder tersembunyi yang boleh dipindahkan utuh.
const HIDDEN_ALLOWED: &[&[&str]] = &[
    &[".npm", "_cacache"],
    &[".cache", "*"],
    &[".gradle", "caches"],
    &[".cargo", "registry", "cache"],
    &[".cargo", "registry", "src"],
    &[".cargo", "git"],
    &[".yarn", "berry"],
    &[".bun", "install", "cache"],
    &[".m2", "repository"],
    &[".lmstudio", "models"],
    &[".cocoapods", "repos"],
];

const SECRETS: &[&str] = &[".ssh", ".gnupg", ".aws", ".kube", ".password-store", "Keychains"];

fn matches(pattern: &[&str], parts: &[&OsStr]) -> bool {
    pattern.len() <= parts.len() && pattern.iter().zip(parts).all(|(p, part)| *p == "*" || **part == **p)
}

fn extension_in(name: &OsStr, list: &[&str]) -> bool {
    Path::new(name).extension().is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

impl Guard {
    /// `home` dibuat menjadi alamat asli, supaya symlink tidak bisa mengecoh pemeriksaan.
    pub fn new(home: &Path) -> std::io::Result<Self> {
        let home = home.canonicalize()?;
        let device = std::fs::metadata(&home)?.dev();
        Ok(Self { home, device })
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Apakah tempat ini boleh disentuh. Tidak melihat isi disk.
    pub fn check_path(&self, path: &Path) -> Result<(), Refusal> {
        if !path.is_absolute()
            || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
            // `components()` merapikan "a//b" dan "a/./b"; alamat yang belum rapi ditolak.
            || path.components().collect::<PathBuf>().as_os_str() != path.as_os_str()
        {
            return Err(Refusal::BadPath);
        }
        let rest = path.strip_prefix(&self.home).map_err(|_| Refusal::OutsideHome)?;
        let parts: Vec<&OsStr> = rest.iter().collect();
        let Some((&first, inner)) = parts.split_first() else {
            return Err(Refusal::MainFolder);
        };

        if parts.iter().any(|p| SECRETS.iter().any(|s| p.eq_ignore_ascii_case(s))) {
            return Err(Refusal::Secret);
        }
        if parts.iter().any(|p| extension_in(p, LIBRARIES)) {
            return Err(Refusal::Library);
        }
        if parts.iter().any(|p| *p == ".git") || parts[..parts.len() - 1].iter().any(|p| extension_in(p, PACKAGES)) {
            return Err(Refusal::InsidePackage);
        }

        // Disk Mac biasanya tidak membedakan huruf besar dan kecil, jadi pemeriksaan ini juga.
        if first.eq_ignore_ascii_case("Library") {
            if inner.is_empty() {
                return Err(Refusal::MainFolder);
            }
            if ["Mobile Documents", "CloudStorage"].iter().any(|c| inner[0].eq_ignore_ascii_case(c)) {
                return Err(Refusal::Cloud);
            }
            let known = LIBRARY_ALLOWED.iter().any(|p| inner.len() > p.len() && matches(p, inner));
            let app_cache = inner[0] == "Application Support"
                && (3..=4).contains(&inner.len())
                && APP_CACHE_NAMES.iter().any(|n| inner[inner.len() - 1] == *n);
            return if known || app_cache { Ok(()) } else { Err(Refusal::AppData) };
        }
        if first.eq_ignore_ascii_case(".Trash") {
            return Err(Refusal::InTrash);
        }
        if first.as_encoded_bytes().starts_with(b".") {
            return if HIDDEN_ALLOWED.iter().any(|p| matches(p, &parts)) { Ok(()) } else { Err(Refusal::AppData) };
        }
        if inner.is_empty() && MAIN_FOLDERS.iter().any(|m| first.eq_ignore_ascii_case(m)) {
            return Err(Refusal::MainFolder);
        }
        Ok(())
    }

    /// Pemeriksaan tempat ditambah isi menurut hasil pindai: folder yang di dalamnya ada
    /// perpustakaan foto, berkas iCloud, atau bagian yang dikunci juga ditolak.
    pub fn check_tree(&self, tree: &Tree, id: NodeId) -> Result<(), Refusal> {
        self.check_path(&tree.path(id))?;
        let mut stack = vec![id];
        while let Some(at) = stack.pop() {
            let n = tree.node(at);
            if n.has(flag::REMOVED) {
                continue;
            }
            if n.has(flag::MOUNT) {
                return Err(Refusal::OtherDisk);
            }
            if n.has(flag::CLOUD | flag::HOLDS_CLOUD) {
                return Err(Refusal::Cloud);
            }
            if n.has(flag::LOCKED | flag::HOLDS_LOCKED) {
                return Err(Refusal::Locked);
            }
            if n.has(flag::DENIED) {
                return Err(Refusal::Unseen);
            }
            if extension_in(tree.name(at), LIBRARIES) {
                return Err(Refusal::Library);
            }
            if SECRETS.iter().any(|s| tree.name(at).eq_ignore_ascii_case(s)) {
                return Err(Refusal::Secret);
            }
            stack.extend_from_slice(tree.children(at));
        }
        Ok(())
    }

    /// Pemeriksaan penuh tepat sebelum dipindahkan, terhadap keadaan disk saat ini.
    pub fn check_now(&self, target: &Target) -> Result<(), Refusal> {
        self.check_path(&target.path)?;
        let meta = std::fs::symlink_metadata(&target.path).map_err(|_| Refusal::Gone)?;
        if meta.file_type().is_symlink() {
            return Err(Refusal::Link);
        }
        if meta.dev() != self.device {
            return Err(Refusal::OtherDisk);
        }
        let changed = meta.ino() != target.inode || meta.is_dir() != target.is_dir || (!target.is_dir && meta.mtime() != target.mtime);
        if changed {
            return Err(Refusal::Changed);
        }
        // Kalau salah satu folder di atasnya ternyata symlink, alamat aslinya akan berbeda.
        let parent = target.path.parent().ok_or(Refusal::BadPath)?;
        if parent.canonicalize().map_err(|_| Refusal::Gone)? != parent {
            return Err(Refusal::Link);
        }
        Ok(())
    }
}
