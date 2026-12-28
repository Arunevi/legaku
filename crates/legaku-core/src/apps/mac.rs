//! Aplikasi Mac: paket `.app` di folder Aplikasi.

use super::*;
use crate::tree::flag;

struct Info {
    id: String,
    version: Option<String>,
}

/// Semua aplikasi di folder Aplikasi, dari yang terbesar beserta datanya.
pub fn list(tree: &Tree, guard: &Guard) -> Vec<App> {
    let mut found = Vec::new();
    for dir in guard.app_folders() {
        let Some(dir) = tree.find(dir) else { continue };
        for &c in tree.children(dir) {
            if is_bundle(tree, c) {
                found.push(c);
            } else if tree.node(c).is_dir() {
                // Sebagian aplikasi menaruh dirinya satu folder lebih dalam.
                found.extend(tree.children(c).iter().copied().filter(|&g| is_bundle(tree, g)));
            }
        }
    }
    let mut apps: Vec<App> = found.into_iter().filter_map(|node| read(tree, guard, node)).collect();
    apps.sort_by(|a, b| b.total().cmp(&a.total()).then_with(|| a.name.cmp(&b.name)));
    apps
}

fn is_bundle(tree: &Tree, id: NodeId) -> bool {
    let n = tree.node(id);
    n.is_dir() && !n.has(flag::REMOVED) && Path::new(tree.name(id)).extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
}

fn read(tree: &Tree, guard: &Guard, node: NodeId) -> Option<App> {
    let path = tree.path(node);
    let info = info(&path)?;
    let allowed = guard.check_app(&path, &info.id).and_then(|()| untouchable(tree, node).map_or(Ok(()), Err));
    let mut app = App {
        name: path.file_stem()?.to_string_lossy().into_owned(),
        id: info.id,
        publisher: None,
        version: info.version,
        node: Some(node),
        size: tree.node(node).reclaimable(),
        last_used: last_used(&path),
        installed: None,
        allowed,
        leftovers: Vec::new(),
        uninstaller: None,
        icon: Some(path.clone()),
        path: Some(path),
    };
    if app.allowed.is_ok() {
        app.leftovers = leftovers(tree, guard.home(), &app);
    }
    Some(app)
}

/// Bagian yang dikunci macOS atau tidak bisa dilihat membuat aplikasinya tidak bisa dicopot.
fn untouchable(tree: &Tree, id: NodeId) -> Option<Refusal> {
    let n = tree.node(id);
    if n.has(flag::LOCKED | flag::HOLDS_LOCKED) {
        Some(Refusal::Locked)
    } else if n.has(flag::DENIED) {
        Some(Refusal::Unseen)
    } else {
        None
    }
}

/// Bundle ID yang wajar: "com.contoh.Aplikasi". Bentuk lain tidak dipakai untuk menyusun alamat.
fn proper_id(id: &str) -> bool {
    id.contains('.')
        && !id.contains("..")
        && !id.starts_with('.')
        && !id.ends_with('.')
        && id.len() >= 5
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
}

/// Alamat yang mungkin dipakai aplikasi ini di dalam `Library`.
pub fn places(home: &Path, app: &App) -> Vec<Place> {
    let library = home.join("Library");
    let mut out = Vec::new();
    let mut add = |path: String, kind: Kind, sure: bool| out.push(Place { path: library.join(path), kind, sure });
    let id = &app.id;
    // Data aplikasi buatan Apple sering dipakai bersama layanan macOS, jadi tidak pernah disentuh.
    if !proper_id(id) || id.to_ascii_lowercase().starts_with("com.apple.") {
        return out;
    }
    add(format!("Application Support/{id}"), Kind::Data, true);
    add(format!("Containers/{id}"), Kind::Data, true);
    add(format!("WebKit/{id}"), Kind::Data, true);
    add(format!("HTTPStorages/{id}"), Kind::Data, true);
    add(format!("HTTPStorages/{id}.binarycookies"), Kind::Data, true);
    add(format!("Cookies/{id}.binarycookies"), Kind::Data, true);
    add(format!("Preferences/{id}.plist"), Kind::Settings, true);
    add(format!("Saved Application State/{id}.savedState"), Kind::Settings, true);
    add(format!("Application Scripts/{id}"), Kind::Settings, true);
    add(format!("LaunchAgents/{id}.plist"), Kind::Settings, true);
    add(format!("Caches/{id}"), Kind::Cache, true);
    add(format!("Caches/{id}.ShipIt"), Kind::Cache, true);
    add(format!("Logs/{id}"), Kind::Logs, true);
    if distinct_name(&app.name) {
        let name = &app.name;
        add(format!("Application Support/{name}"), Kind::Data, false);
        add(format!("Caches/{name}"), Kind::Cache, false);
        add(format!("Logs/{name}"), Kind::Logs, false);
    }
    // Kalau nama dan identitasnya sama, satu alamat cukup disebut sekali.
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.path.clone()));
    out
}

pub fn still_installed(app: &App) -> bool {
    app.path.as_ref().is_some_and(|p| os::meta(p).is_ok())
}

/// Nama aplikasinya kalau sedang terbuka.
pub fn is_running(running: &Apps, app: &App) -> Option<String> {
    running.running(&app.id)
}

/// Memindahkan paket aplikasinya ke Tong Sampah. Datanya menyusul lewat [`move_leftover`].
pub fn move_app(guard: &Guard, bin: &dyn Bin, running: &Apps, app: &App) -> Result<Moved, Failure> {
    let refuse = |r| Err(Failure::Refused(r));
    let Some(path) = &app.path else { return refuse(Refusal::Gone) };
    if let Some(name) = is_running(running, app) {
        return refuse(Refusal::InUse(name));
    }
    guard.check_app(path, &app.id).map_err(Failure::Refused)?;
    let meta = os::meta(path).map_err(|_| Failure::Refused(Refusal::Gone))?;
    // Yang ada di alamat itu harus masih aplikasi yang sama dengan yang dilihat pengguna.
    if !meta.is_dir || meta.is_link || info(path).is_none_or(|i| i.id != app.id) {
        return refuse(Refusal::Changed);
    }
    let target = Target { path: path.clone(), inode: meta.inode, is_dir: true, size: app.size, mtime: meta.mtime };
    guard.check_same(&target).map_err(Failure::Refused)?;
    let trashed = bin.put(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => Failure::System(NEEDS_FINDER.into()),
        _ => Failure::System(e.to_string()),
    })?;
    Ok(Moved { target, trashed })
}

const NEEDS_FINDER: &str = "aplikasi ini butuh kata sandi admin. Seret ke Tong Sampah lewat Finder, lalu ulangi di sini untuk datanya";

#[cfg(target_os = "macos")]
fn info(bundle: &Path) -> Option<Info> {
    use objc2_foundation::{NSDictionary, NSString, NSURL};
    objc2::rc::autoreleasepool(|_| {
        let file = bundle.join("Contents/Info.plist");
        let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
        // SAFETY: hasilnya hanya dibaca, dan setiap nilainya diperiksa jenisnya.
        let plist = unsafe { NSDictionary::<NSString, objc2::runtime::AnyObject>::dictionaryWithContentsOfURL_error(&url) }.ok()?;
        let text = |key: &str| {
            let value = plist.objectForKey(&NSString::from_str(key))?;
            value.downcast::<NSString>().ok().map(|s| s.to_string())
        };
        Some(Info { id: text("CFBundleIdentifier")?, version: text("CFBundleShortVersionString") })
    })
}

/// Hanya untuk tes dan data contoh di Linux: membaca plist berbentuk teks.
#[cfg(not(target_os = "macos"))]
fn info(bundle: &Path) -> Option<Info> {
    let text = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    let value = |key: &str| {
        let rest = text.split_once(&format!("<key>{key}</key>"))?.1;
        Some(rest.split_once("<string>")?.1.split_once("</string>")?.0.to_owned())
    };
    Some(Info { id: value("CFBundleIdentifier")?, version: value("CFBundleShortVersionString") })
}

/// Kapan terakhir dibuka, menurut Spotlight.
#[cfg(target_os = "macos")]
fn last_used(bundle: &Path) -> Option<i64> {
    use objc2::AnyThread;
    use objc2_foundation::{NSDate, NSMetadataItem, NSString, NSURL};
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(bundle.to_str()?));
        let item = NSMetadataItem::initWithURL(NSMetadataItem::alloc(), &url)?;
        let value = item.valueForAttribute(&NSString::from_str("kMDItemLastUsedDate"))?;
        value.downcast::<NSDate>().ok().map(|d| d.timeIntervalSince1970() as i64)
    })
}

#[cfg(not(target_os = "macos"))]
fn last_used(bundle: &Path) -> Option<i64> {
    os::meta(&bundle.join("Contents/Info.plist")).ok().map(|m| m.mtime)
}
