//! Hal-hal yang perlu ditanyakan ke sistem: aplikasi yang terbuka, izin, ikon, dan membuka berkas.

#[cfg(windows)]
mod windows;

use std::io;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct RunningApp {
    /// Bundle ID di Mac, nama programnya di Windows.
    pub bundle_id: String,
    pub name: String,
    pub path: String,
}

/// Aplikasi yang sedang terbuka pada satu saat.
#[derive(Clone, Debug, Default)]
pub struct Apps(pub Vec<RunningApp>);

impl Apps {
    /// Nama aplikasi kalau sedang terbuka. `owner` boleh berupa bundle ID, awalan bundle ID yang
    /// diakhiri titik, atau nama folder aplikasinya. Kalau ragu lebih baik dianggap terbuka,
    /// karena akibatnya hanya cache-nya tidak ikut dibersihkan.
    pub fn running(&self, owner: &str) -> Option<String> {
        let owner = owner.to_lowercase();
        let matches = |a: &&RunningApp| {
            let (id, name) = (a.bundle_id.to_lowercase(), a.name.to_lowercase());
            if owner.ends_with('.') {
                id.starts_with(&owner)
            } else if owner.contains('.') {
                id == owner
            } else {
                // "Adobe" cocok dengan "Adobe Photoshop", tetapi "Arc" tidak cocok dengan "Archive Utility".
                id == owner || name == owner || name.strip_prefix(&owner).is_some_and(|rest| rest.starts_with(' '))
            }
        };
        self.0.iter().find(matches).map(|a| if a.name.is_empty() { owner.clone() } else { a.name.clone() })
    }

    #[cfg(target_os = "macos")]
    pub fn now() -> Self {
        objc2::rc::autoreleasepool(|_| {
            let apps = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
            Self(
                apps.iter()
                    .map(|a| RunningApp {
                        bundle_id: a.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default(),
                        name: a.localizedName().map(|s| s.to_string()).unwrap_or_default(),
                        path: a.bundleURL().and_then(|u| u.path()).map(|s| s.to_string()).unwrap_or_default(),
                    })
                    .collect(),
            )
        })
    }

    #[cfg(windows)]
    pub fn now() -> Self {
        windows::running()
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn now() -> Self {
        Self::default()
    }
}

/// Nama aplikasi yang terpasang untuk sebuah bundle ID.
#[cfg(target_os = "macos")]
pub fn installed_name(bundle_id: &str) -> Option<String> {
    use objc2_foundation::NSString;
    objc2::rc::autoreleasepool(|_| {
        let url = objc2_app_kit::NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
        let path = url.path()?.to_string();
        Some(Path::new(&path).file_stem()?.to_str()?.to_owned())
    })
}

#[cfg(not(target_os = "macos"))]
pub fn installed_name(_: &str) -> Option<String> {
    None
}

/// Ikon asli aplikasi pemilik cache, dalam PNG. `owner` sama seperti di [`Apps::running`].
#[cfg(target_os = "macos")]
pub fn app_icon(owner: &str) -> Option<Vec<u8>> {
    use objc2_foundation::NSString;
    objc2::rc::autoreleasepool(|_| {
        let url = objc2_app_kit::NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(owner))?;
        icon_of(Path::new(&url.path()?.to_string()))
    })
}

/// Ikon berkas atau aplikasi di alamat itu, dalam PNG.
#[cfg(target_os = "macos")]
pub fn icon_of(path: &Path) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSRect, NSSize, NSString};
    objc2::rc::autoreleasepool(|_| {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
        // Dua kali ukuran tampil, supaya tajam di layar Retina.
        let mut wanted = NSRect::new(Default::default(), NSSize::new(72.0, 72.0));
        // SAFETY: penunjuk ke `wanted` hidup selama panggilan.
        let picture = unsafe { image.CGImageForProposedRect_context_hints(&mut wanted, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &picture);
        // SAFETY: kamus kosong selalu sah.
        let png = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(png.to_vec())
    })
}

#[cfg(windows)]
pub fn app_icon(owner: &str) -> Option<Vec<u8>> {
    windows::icon(&windows::program(owner)?)
}

#[cfg(windows)]
pub fn icon_of(path: &Path) -> Option<Vec<u8>> {
    windows::icon(path)
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn app_icon(_: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn icon_of(_: &Path) -> Option<Vec<u8>> {
    None
}

/// Apakah Akses Disk Penuh sudah diberikan. Berkas ini hanya bisa dibuka dengan izin itu.
#[cfg(target_os = "macos")]
pub fn has_full_disk_access() -> bool {
    std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

/// Windows tidak punya izin seperti itu; folder pribadi selalu bisa dibaca pemiliknya.
#[cfg(not(target_os = "macos"))]
pub fn has_full_disk_access() -> bool {
    true
}

/// Folder Desktop dan Dokumen ikut disimpan di iCloud. Di Windows, folder OneDrive selalu ditolak
/// penjaga, jadi tidak perlu peringatan.
pub fn desktop_in_icloud(home: &Path) -> bool {
    let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs");
    ["Desktop", "Documents"].iter().any(|d| drive.join(d).symlink_metadata().is_ok())
}

/// Pengguna meminta sistemnya mengurangi gerakan.
pub fn reduce_motion() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
    #[cfg(windows)]
    {
        windows::reduce_motion()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        false
    }
}

/// Membuka berkas, folder, atau alamat pengaturan dengan aplikasi bawaannya.
pub fn open(target: impl AsRef<std::ffi::OsStr>) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::open(target.as_ref(), None)
    }
    #[cfg(not(windows))]
    {
        run(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }, [target.as_ref()])
    }
}

/// Melihat isi berkas sebentar tanpa membuka aplikasinya. Hanya ada di Mac (Quick Look).
#[cfg(target_os = "macos")]
pub fn preview(path: &Path) -> io::Result<()> {
    run("qlmanage", ["-p".as_ref(), path.as_os_str()])
}

/// Jendela keterangan bawaan sistem: Properties di Windows, Info di Finder.
pub fn properties(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::open(path.as_os_str(), Some("properties"))
    }
    #[cfg(not(windows))]
    {
        run("open", ["-R".as_ref(), path.as_os_str()])
    }
}

/// Membuka Terminal di sebuah folder.
pub fn terminal(folder: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        run("open", ["-a".as_ref(), "Terminal".as_ref(), folder.as_os_str()])
    }
    #[cfg(windows)]
    {
        let modern = std::process::Command::new("wt.exe").arg("-d").arg(folder).spawn();
        modern
            .or_else(|_| std::process::Command::new("cmd.exe").arg("/c").arg("start").arg("powershell.exe").current_dir(folder).spawn())?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        run("xdg-open", [folder.as_os_str()])
    }
}

#[cfg(not(windows))]
fn run<'a>(program: &str, arguments: impl IntoIterator<Item = &'a std::ffi::OsStr>) -> io::Result<()> {
    let mut child = std::process::Command::new(program)
        .args(arguments)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    // Ditunggu di belakang, supaya tidak meninggalkan proses mati.
    std::thread::spawn(move || child.wait());
    Ok(())
}
