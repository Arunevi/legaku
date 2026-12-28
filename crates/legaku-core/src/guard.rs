//! Penjaga terakhir sebelum apa pun dipindahkan.
//!
//! Prinsipnya daftar izin, bukan daftar larangan: di luar folder rumah pengguna semuanya ditolak,
//! dan di dalam `Library` serta folder tersembunyi hanya tempat yang sudah dikenal yang boleh.
//! Modul ini tidak percaya pada aturan rekomendasi maupun tampilan; semuanya diperiksa ulang.

use crate::os;
use crate::tree::{NodeId, Tree, flag};
use crate::words;
use std::ffi::OsStr;
use std::fmt;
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
    /// Aplikasi bawaan sistem, atau Legaku sendiri.
    SystemApp,
    /// Aplikasi lain yang masih terpasang memakai data yang sama.
    SharedData,
    /// Komponen yang dipakai bersama banyak aplikasi, misalnya Visual C++ Redistributable.
    Component,
    /// Salinan yang mau disimpan ternyata tidak ada, berubah, atau isinya tidak sama persis.
    NoCopy,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&words::fill(match self {
            Self::BadPath => "Alamat berkasnya tidak jelas, jadi tidak disentuh.",
            Self::OutsideHome => "Ini di luar folder pribadimu dan bisa dipakai sistem.",
            Self::MainFolder => "Ini folder utama {komputer}. Isinya boleh dipilih satu per satu, foldernya jangan.",
            Self::AppData => "Ini data atau pengaturan aplikasi. Kalau hilang, aplikasinya bisa rusak.",
            Self::InTrash => "Ini sudah di {sampah}. Kosongkan lewat {berkas} kalau sudah yakin.",
            Self::Secret => "Ini berisi kunci atau sandi, jadi selalu dilindungi.",
            Self::InsidePackage => "Ini bagian dalam sebuah paket. Mengambil sebagian isinya bisa merusak semuanya.",
            Self::Library => "Ini perpustakaan foto, musik, atau video. Kelola lewat aplikasinya.",
            Self::Cloud => "Ini tersimpan di layanan awan. Menghapusnya di sini juga menghapusnya di perangkat lain.",
            Self::Locked => "{sistem} mengunci ini.",
            Self::Unseen => "Sebagian isinya tidak bisa dilihat, jadi belum bisa dipastikan aman.",
            Self::Gone => "Sudah tidak ada di tempatnya.",
            Self::Changed => "Berubah sejak dipindai. Pindai ulang dulu supaya aman.",
            Self::Link => "Ini hanya penunjuk ke tempat lain.",
            Self::OtherDisk => "Ini ada di disk lain.",
            Self::InUse(app) => return write!(f, "{app} sedang terbuka. Tutup dulu aplikasinya."),
            Self::SystemApp => "Ini aplikasi bawaan {sistem}, jadi tidak bisa dicopot dari sini.",
            Self::SharedData => "Aplikasi lain yang masih terpasang memakai data yang sama.",
            Self::Component => "Dipakai bersama oleh banyak aplikasi lain, jadi sebaiknya tetap terpasang.",
            Self::NoCopy => "Salinan yang mau disimpan sudah berubah atau isinya tidak sama persis, jadi yang ini dibiarkan.",
        }))
    }
}

pub struct Guard {
    home: PathBuf,
    device: u64,
    /// Folder tempat aplikasi Mac dipasang.
    app_folders: Vec<PathBuf>,
}

/// Folder rumah bawaan sistem.
const MAIN_FOLDERS: &[&str] = if cfg!(windows) {
    &["AppData", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Public", "Start Menu", "3D Objects"]
} else {
    &["Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures", "Public", "Sites"]
};

/// Folder bawaan Windows yang isinya milik aplikasi atau pengaturan, bukan berkas biasa.
const HOME_SETTINGS: &[&str] = if cfg!(windows) {
    &["Contacts", "Favorites", "Links", "Saved Games", "Searches", "Application Data", "Local Settings", "MicrosoftEdgeBackups"]
} else {
    &[]
};

/// Folder layanan awan yang letaknya langsung di folder rumah, dikenali dari awal namanya.
const CLOUD_FOLDERS: &[&str] = &["OneDrive", "Dropbox", "iCloudDrive", "iCloudPhotos", "Google Drive"];

/// Paket yang isinya satu kesatuan.
const LIBRARIES: &[&str] =
    &["photoslibrary", "photolibrary", "aplibrary", "musiclibrary", "tvlibrary", "imovielibrary", "fcpbundle", "logicx", "band"];
const PACKAGES: &[&str] =
    &["app", "sparsebundle", "backupbundle", "utm", "pvm", "vmwarevm", "vbox", "bundle", "framework", "pkg", "xcarchive"];

/// Folder tempat aplikasi menyimpan datanya.
const APP_DATA: &str = if cfg!(windows) { "AppData" } else { "Library" };

/// Tempat di dalam folder data aplikasi yang isinya boleh dipindahkan. `*` berarti satu nama apa saja.
/// Yang boleh hanya sesuatu di bawah pola ini, bukan foldernya sendiri.
const INSIDE_ALLOWED: &[&[&str]] = if cfg!(windows) {
    &[
        &["Local", "Temp"],
        &["Local", "CrashDumps"],
        &["Local", "D3DSCache"],
        &["Local", "NVIDIA", "DXCache"],
        &["Local", "NVIDIA", "GLCache"],
        &["Local", "Microsoft", "Windows", "INetCache"],
        &["Local", "Microsoft", "Windows", "WER", "ReportArchive"],
    ]
} else {
    &[
        &["Caches"],
        &["Logs"],
        &["Containers", "*", "Data", "Library", "Caches"],
        &["Developer", "Xcode", "DerivedData"],
        &["Developer", "Xcode", "Archives"],
        &["Developer", "Xcode", "iOS DeviceSupport"],
        &["Developer", "Xcode", "watchOS DeviceSupport"],
        &["Developer", "Xcode", "tvOS DeviceSupport"],
        &["Developer", "CoreSimulator", "Caches"],
    ]
};

/// Folder di dalam data aplikasi yang boleh dipindahkan utuh, beserta isinya.
const WHOLE_ALLOWED: &[&[&str]] = if cfg!(windows) {
    &[
        &["Local", "npm-cache", "_cacache"],
        &["Local", "pip", "Cache"],
        &["Local", "Yarn", "Cache"],
        &["Local", "pnpm-cache"],
        &["Local", "go-build"],
        &["Local", "uv", "cache"],
        &["Local", "electron", "Cache"],
        &["Local", "ms-playwright"],
        &["Local", "NuGet", "v3-cache"],
        &["Local", "Mozilla", "Firefox", "Profiles", "*", "cache2"],
        &["Local", "Google", "Chrome", "User Data", "*", "Cache"],
        &["Local", "Google", "Chrome", "User Data", "*", "Code Cache"],
        &["Local", "Google", "Chrome", "User Data", "*", "GPUCache"],
        &["Local", "Microsoft", "Edge", "User Data", "*", "Cache"],
        &["Local", "Microsoft", "Edge", "User Data", "*", "Code Cache"],
        &["Local", "Microsoft", "Edge", "User Data", "*", "GPUCache"],
        &["Local", "BraveSoftware", "Brave-Browser", "User Data", "*", "Cache"],
        &["Local", "BraveSoftware", "Brave-Browser", "User Data", "*", "Code Cache"],
        &["Local", "BraveSoftware", "Brave-Browser", "User Data", "*", "GPUCache"],
        &["Local", "Spotify", "Storage"],
        &["Local", "Spotify", "Data"],
    ]
} else {
    &[]
};

/// Folder cache di dalam folder data sebuah aplikasi.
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
    &[".nuget", "packages"],
    &[".lmstudio", "models"],
    &[".cocoapods", "repos"],
];

const SECRETS: &[&str] = &[".ssh", ".gnupg", ".aws", ".kube", ".password-store", "Keychains"];

/// Apakah nama ini mungkin ditolak [`Guard::check_tree`]. Dipakai untuk menandai pohon saat dipindai.
pub fn name_needs_care(name: &[u8]) -> bool {
    // Hampir semua nama gugur di dua pemeriksaan murah ini.
    let dot = name.iter().rposition(|&b| b == b'.');
    dot.is_some_and(|at| LIBRARIES.iter().any(|x| name[at + 1..].eq_ignore_ascii_case(x.as_bytes())))
        || SECRETS.iter().any(|x| name.eq_ignore_ascii_case(x.as_bytes()))
}

fn matches(pattern: &[&str], parts: &[&OsStr]) -> bool {
    let same = |p: &str, part: &OsStr| if cfg!(windows) { part.eq_ignore_ascii_case(p) } else { part == p };
    pattern.len() <= parts.len() && pattern.iter().zip(parts).all(|(p, part)| *p == "*" || same(p, part))
}

fn extension_in(name: &OsStr, list: &[&str]) -> bool {
    Path::new(name).extension().is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

impl Guard {
    /// `home` dibuat menjadi alamat asli, supaya symlink tidak bisa mengecoh pemeriksaan.
    pub fn new(home: &Path) -> std::io::Result<Self> {
        let home = os::canonical(home)?;
        let device = os::meta(&home)?.dev;
        let app_folders = if cfg!(windows) { Vec::new() } else { vec![PathBuf::from("/Applications"), home.join("Applications")] };
        Ok(Self { home, device, app_folders })
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn app_folders(&self) -> &[PathBuf] {
        &self.app_folders
    }

    /// Pencopotan aplikasi adalah satu-satunya jalan ke luar folder rumah, jadi syaratnya sempit:
    /// hanya paket `.app` yang langsung berada di folder Aplikasi, atau satu folder di dalamnya.
    pub fn check_app(&self, path: &Path, id: &str) -> Result<(), Refusal> {
        plain_address(path)?;
        let app = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"));
        let parent = path.parent().ok_or(Refusal::BadPath)?;
        let direct = |p: &Path| self.app_folders.iter().any(|f| f == p);
        let nested = !app(parent) && parent.parent().is_some_and(direct);
        if !app(path) || !(direct(parent) || nested) {
            return Err(Refusal::OutsideHome);
        }
        if id.eq_ignore_ascii_case("com.arunevi.legaku") {
            return Err(Refusal::SystemApp);
        }
        Ok(())
    }

    /// Data milik aplikasi yang sudah dicopot. Alamatnya sudah dicocokkan dengan identitas
    /// aplikasinya oleh pemanggil; di sini dipastikan letaknya memang folder data aplikasi, bukan
    /// foldernya sendiri, dan barangnya tidak berubah.
    pub fn check_leftover(&self, target: &Target) -> Result<(), Refusal> {
        plain_address(&target.path)?;
        let rest = target.path.strip_prefix(&self.home).map_err(|_| Refusal::OutsideHome)?;
        let parts: Vec<&OsStr> = rest.iter().collect();
        if parts.len() < 3 || parts.len() > 4 || parts[0] != APP_DATA {
            return Err(Refusal::AppData);
        }
        if parts.iter().any(|p| SECRETS.iter().any(|s| p.eq_ignore_ascii_case(s))) {
            return Err(Refusal::Secret);
        }
        self.check_same(target)
    }

    /// Apakah tempat ini boleh disentuh. Tidak melihat isi disk.
    pub fn check_path(&self, path: &Path) -> Result<(), Refusal> {
        plain_address(path)?;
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

        if CLOUD_FOLDERS.iter().any(|c| starts_with(first, c)) {
            return Err(Refusal::Cloud);
        }
        // Disknya biasanya tidak membedakan huruf besar dan kecil, jadi pemeriksaan ini juga.
        if first.eq_ignore_ascii_case(APP_DATA) {
            return if inner.is_empty() { Err(Refusal::MainFolder) } else { check_app_data(inner) };
        }
        if first.eq_ignore_ascii_case(".Trash") {
            return Err(Refusal::InTrash);
        }
        // `ntuser.dat` dan kawan-kawannya memuat semua pengaturan akun Windows.
        if cfg!(windows) && starts_with(first, "ntuser") || HOME_SETTINGS.iter().any(|m| first.eq_ignore_ascii_case(m)) {
            return Err(Refusal::AppData);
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
        // Tanpa tanda ini sudah pasti tidak ada yang perlu ditolak di dalamnya.
        if !tree.node(id).has(flag::CAREFUL) {
            return Ok(());
        }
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
        self.check_same(target)
    }

    /// Barangnya masih persis yang dipindai, di disk yang sama, dan tidak lewat symlink.
    pub(crate) fn check_same(&self, target: &Target) -> Result<(), Refusal> {
        let meta = os::meta(&target.path).map_err(|_| Refusal::Gone)?;
        if meta.is_link {
            return Err(Refusal::Link);
        }
        if meta.dev != self.device {
            return Err(Refusal::OtherDisk);
        }
        if meta.cloud {
            return Err(Refusal::Cloud);
        }
        let changed = meta.inode != target.inode || meta.is_dir != target.is_dir || (!target.is_dir && meta.mtime != target.mtime);
        if changed {
            return Err(Refusal::Changed);
        }
        // Kalau salah satu folder di atasnya ternyata symlink, alamat aslinya akan berbeda.
        let parent = target.path.parent().ok_or(Refusal::BadPath)?;
        if os::canonical(parent).map_err(|_| Refusal::Gone)? != parent {
            return Err(Refusal::Link);
        }
        // Di Windows satu berkas bisa disebut dengan nama pendeknya, misalnya "LAPORA~1.DOC".
        if cfg!(windows) && os::canonical(&target.path).map_err(|_| Refusal::Gone)? != target.path {
            return Err(Refusal::BadPath);
        }
        Ok(())
    }
}

/// Alamat lengkap yang sudah rapi, tanpa `..` atau bentuk lain yang bisa mengecoh.
fn plain_address(path: &Path) -> Result<(), Refusal> {
    if !path.is_absolute()
            || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
            // `components()` merapikan "a//b" dan "a/./b"; alamat yang belum rapi ditolak.
            || path.components().collect::<PathBuf>().as_os_str() != path.as_os_str()
            || !clean_names(path)
    {
        return Err(Refusal::BadPath);
    }
    Ok(())
}

fn starts_with(name: &OsStr, prefix: &str) -> bool {
    name.as_encoded_bytes().get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn check_app_data(inner: &[&OsStr]) -> Result<(), Refusal> {
    if ["Mobile Documents", "CloudStorage"].iter().any(|c| inner[0].eq_ignore_ascii_case(c)) {
        return Err(Refusal::Cloud);
    }
    let inside = INSIDE_ALLOWED.iter().any(|p| inner.len() > p.len() && matches(p, inner));
    let whole = WHOLE_ALLOWED.iter().any(|p| matches(p, inner));
    let per_app = if cfg!(windows) { inner[0] == "Local" || inner[0] == "Roaming" } else { inner[0] == "Application Support" };
    let app_cache = per_app && (3..=4).contains(&inner.len()) && APP_CACHE_NAMES.iter().any(|n| inner[inner.len() - 1] == *n);
    if inside || whole || app_cache { Ok(()) } else { Err(Refusal::AppData) }
}

/// Di Windows ada nama yang diam-diam berarti berkas lain: awalan `\\?\`, titik atau spasi di ujung,
/// dan titik dua untuk isi tersembunyi (alternate data stream).
#[cfg(windows)]
fn clean_names(path: &Path) -> bool {
    use std::path::Prefix;
    path.components().all(|c| match c {
        Component::Prefix(p) => matches!(p.kind(), Prefix::Disk(_)),
        Component::Normal(name) => {
            let name = name.as_encoded_bytes();
            !name.iter().any(|b| b":*?\"<>|".contains(b) || *b < 0x20) && !matches!(name.last(), Some(b'.' | b' ') | None)
        }
        _ => true,
    })
}

#[cfg(not(windows))]
fn clean_names(_: &Path) -> bool {
    true
}
