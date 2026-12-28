//! Hal-hal yang perlu ditanyakan ke macOS: aplikasi yang terbuka, izin, dan iCloud.

use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct RunningApp {
    pub bundle_id: String,
    pub name: String,
}

/// Aplikasi yang sedang terbuka pada satu saat.
#[derive(Clone, Debug, Default)]
pub struct Apps(pub Vec<RunningApp>);

impl Apps {
    /// Nama aplikasi kalau sedang terbuka. `owner` boleh bundle ID atau nama aplikasi.
    pub fn running(&self, owner: &str) -> Option<String> {
        self.0
            .iter()
            .find(|a| a.bundle_id.eq_ignore_ascii_case(owner) || a.name.eq_ignore_ascii_case(owner))
            .map(|a| if a.name.is_empty() { owner.to_owned() } else { a.name.clone() })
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
                    })
                    .collect(),
            )
        })
    }

    #[cfg(not(target_os = "macos"))]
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

/// Ikon asli sebuah aplikasi terpasang sebagai PNG.
#[cfg(target_os = "macos")]
pub fn app_icon(bundle_id: &str) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSRect, NSSize, NSString};
    objc2::rc::autoreleasepool(|_| {
        let space = NSWorkspace::sharedWorkspace();
        let url = space.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
        let image = space.iconForFile(&*url.path()?);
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

#[cfg(not(target_os = "macos"))]
pub fn app_icon(_: &str) -> Option<Vec<u8>> {
    None
}

/// Apakah Akses Disk Penuh sudah diberikan. Berkas ini hanya bisa dibuka dengan izin itu.
#[cfg(target_os = "macos")]
pub fn has_full_disk_access() -> bool {
    std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

#[cfg(not(target_os = "macos"))]
pub fn has_full_disk_access() -> bool {
    true
}

/// Folder Desktop dan Dokumen ikut disimpan di iCloud.
pub fn desktop_in_icloud(home: &Path) -> bool {
    let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs");
    ["Desktop", "Documents"].iter().any(|d| drive.join(d).symlink_metadata().is_ok())
}
