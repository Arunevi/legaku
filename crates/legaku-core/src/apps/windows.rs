//! Aplikasi Windows, dari daftar yang sama dengan Setelan > Aplikasi.

use super::*;
use crate::words;
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// Tiga tempat Windows mencatat aplikasi yang terpasang, dengan nama pendeknya.
const SOURCES: &[(&str, &str)] = &[("mesin", UNINSTALL), ("mesin32", UNINSTALL_32), ("pengguna", UNINSTALL)];

fn root(source: &str) -> &'static Key {
    if source == "pengguna" { CURRENT_USER } else { LOCAL_MACHINE }
}

pub fn list(tree: &Tree, guard: &Guard) -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    for (source, place) in SOURCES {
        let Ok(all) = root(source).open(place) else { continue };
        let Ok(keys) = all.keys() else { continue };
        for key in keys {
            let Some(mut app) = all.open(&key).ok().and_then(|k| read(tree, &k)) else { continue };
            app.id = format!("{source}\\{key}");
            // Aplikasi 64 bit kadang tercatat dua kali.
            if !apps.iter().any(|a| a.name == app.name && a.version == app.version) {
                apps.push(app);
            }
        }
    }
    for app in &mut apps {
        if app.name.eq_ignore_ascii_case("Legaku") {
            app.allowed = Err(Refusal::SystemApp);
        } else if is_component(&app.name) {
            app.allowed = Err(Refusal::Component);
        } else {
            app.leftovers = leftovers(tree, guard.home(), app);
        }
    }
    apps.sort_by(|a, b| b.total().cmp(&a.total()).then_with(|| a.name.cmp(&b.name)));
    apps
}

fn read(tree: &Tree, key: &Key) -> Option<App> {
    let text = |name: &str| key.get_string(name).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let number = |name: &str| key.get_u32(name).unwrap_or(0);
    let name = text("DisplayName")?;
    // Komponen, pembaruan, dan yang memang tidak bisa dicopot tidak ditampilkan Windows juga.
    if number("SystemComponent") == 1 || number("NoRemove") == 1 || text("ParentKeyName").is_some() || text("ReleaseType").is_some() {
        return None;
    }
    let uninstaller = text("UninstallString")?;
    let path = text("InstallLocation").map(|p| PathBuf::from(p.trim_matches('"').trim_end_matches('\\'))).filter(|p| p.is_absolute());
    let node = path.as_ref().and_then(|p| tree.find(&os::canonical(p).ok()?));
    // Aplikasi yang mengaku terpasang di folder umum tidak boleh mewarisi ukurannya.
    let node = node.filter(|&n| path.as_ref().is_some_and(|p| p.iter().count() >= 4) && tree.node(n).is_dir());
    Some(App {
        id: String::new(),
        name: plain_name(&name),
        publisher: text("Publisher"),
        version: text("DisplayVersion"),
        size: node.map_or(number("EstimatedSize") as u64 * 1024, |n| tree.node(n).size),
        node,
        path,
        last_used: None,
        installed: text("InstallDate").and_then(|d| date(&d)),
        allowed: Ok(()),
        leftovers: Vec::new(),
        uninstaller: Some(uninstaller),
        icon: text("DisplayIcon").map(|i| PathBuf::from(i.rsplit_once(',').map_or(&*i, |(p, _)| p).trim_matches('"'))),
    })
}

/// Komponen yang membuat aplikasi lain berhenti jalan kalau dicopot.
fn is_component(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("microsoft")
        && ["redistributable", "webview2", "windows desktop runtime", ".net runtime", "windowsappruntime"].iter().any(|c| name.contains(c))
}

/// "Mozilla Firefox (x64 en-US)" menjadi "Mozilla Firefox".
fn plain_name(name: &str) -> String {
    let mut name = name.trim();
    while name.ends_with(')')
        && let Some(at) = name.rfind(" (")
    {
        name = name[..at].trim_end();
    }
    // Nomor versi di belakang nama, misalnya "GIMP 3.0.4" atau "Git version 2.51".
    if let Some((head, tail)) = name.rsplit_once(' ')
        && tail.contains('.')
        && tail.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        name = head.strip_suffix(" version").unwrap_or(head).trim_end();
    }
    name.to_owned()
}

/// "20261224" menjadi detik Unix.
fn date(text: &str) -> Option<i64> {
    if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (text[..4].parse().ok()?, text[4..6].parse().ok()?, text[6..].parse().ok()?);
    // Jumlah hari dari 1970, dengan tahun dianggap mulai bulan Maret.
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (m * 306 + 5) / 10 + d - 1 - 719_468;
    Some(days * 86_400)
}

/// Alamat yang mungkin dipakai aplikasi ini di dalam `AppData`.
pub fn places(home: &Path, app: &App) -> Vec<Place> {
    let data = home.join("AppData");
    let mut out = Vec::new();
    if !distinct_name(&app.name) {
        return out;
    }
    for folder in ["Local", "Roaming", "LocalLow"] {
        // Pembuat dan nama aplikasinya sama-sama cocok, jadi hampir pasti miliknya.
        if let Some(publisher) = app.publisher.as_deref().filter(|p| !p.contains(['/', '\\', ':']) && !p.starts_with('.')) {
            let short = publisher.split([',', '.']).next().unwrap_or(publisher).trim();
            for maker in [publisher, short] {
                if maker.len() >= 2 {
                    out.push(Place { path: data.join(folder).join(maker).join(&app.name), kind: Kind::Data, sure: true });
                }
            }
        }
        out.push(Place { path: data.join(folder).join(&app.name), kind: Kind::Data, sure: false });
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.path.clone()));
    out
}

pub fn still_installed(app: &App) -> bool {
    let Some((source, key)) = app.id.split_once('\\') else { return true };
    let Some((_, place)) = SOURCES.iter().find(|s| s.0 == source) else { return true };
    root(source).open(place).and_then(|k| k.open(key)).is_ok()
}

/// Nama programnya kalau ada yang masih berjalan dari folder pemasangannya.
pub fn is_running(running: &Apps, app: &App) -> Option<String> {
    let folder = app.path.as_ref()?.to_string_lossy().to_lowercase();
    // Folder umum seperti "C:\Program Files" memuat program milik aplikasi lain.
    if app.path.as_ref()?.iter().count() < 4 {
        return None;
    }
    running
        .0
        .iter()
        .find(|r| r.path.to_lowercase().strip_prefix(&*folder).is_some_and(|rest| rest.starts_with('\\')))
        .map(|r| r.name.clone())
}

/// Menjalankan pencopot resminya. Windows sendiri yang meminta izin admin kalau perlu, dan
/// jendela pencopotnya yang memandu pengguna.
pub fn run_uninstaller(app: &App) -> Result<(), Failure> {
    let command = app.uninstaller.as_deref().unwrap_or("");
    let (program, arguments) = split_command(command).ok_or_else(|| Failure::System("perintah pencopotnya tidak dikenali".into()))?;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (program, arguments) = (wide(&program), wide(&arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: semua teks diakhiri NUL dan hidup selama panggilan.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| Failure::System(format!("{} tidak bisa membuka pencopotnya: {e}", words::SYSTEM)))
}

/// Memisahkan program dan argumennya. Banyak aplikasi lupa memberi tanda kutip di alamatnya.
fn split_command(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let (program, arguments) = rest.split_once('"')?;
        return Some((program.into(), arguments.trim().into()));
    }
    let lower = command.to_ascii_lowercase();
    if lower.starts_with("msiexec") {
        let arguments = command.split_once(' ').map_or("", |(_, a)| a).trim();
        // "/I" membuka pilihan ubah atau perbaiki; "/X" langsung mencopot.
        let arguments = match arguments.get(..2) {
            Some(head) if head.eq_ignore_ascii_case("/i") => format!("/X{}", &arguments[2..]),
            _ => arguments.into(),
        };
        return Some(("msiexec.exe".into(), arguments));
    }
    let end = [".exe", ".cmd", ".bat"]
        .iter()
        .filter_map(|e| {
            lower.match_indices(e).map(|(at, e)| at + e.len()).find(|&end| matches!(lower.as_bytes().get(end), None | Some(b' ')))
        })
        .min()?;
    Some((command[..end].into(), command[end..].trim().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_tanpa_versi() {
        assert_eq!(plain_name("Mozilla Firefox (x64 en-US)"), "Mozilla Firefox");
        assert_eq!(plain_name("Microsoft Visual Studio Code (User)"), "Microsoft Visual Studio Code");
        assert_eq!(plain_name("GIMP 3.0.4"), "GIMP");
        assert_eq!(plain_name("Git version 2.51.0"), "Git");
        assert_eq!(plain_name("7-Zip 25.01 (x64)"), "7-Zip");
        assert_eq!(plain_name("Office 2024"), "Office 2024");
    }

    #[test]
    fn komponen_bersama() {
        assert!(is_component("Microsoft Visual C++ 2022 X64 Redistributable"));
        assert!(is_component("Microsoft Edge WebView2 Runtime"));
        assert!(!is_component("Microsoft Visual Studio Code"));
        assert!(!is_component("Mozilla Firefox"));
    }

    #[test]
    fn perintah_pencopot() {
        let split = |s: &str| split_command(s).unwrap();
        assert_eq!(split(r#""C:\A B\un.exe" /S"#), (r"C:\A B\un.exe".into(), "/S".into()));
        assert_eq!(split(r"C:\A B\un.exe /S"), (r"C:\A B\un.exe".into(), "/S".into()));
        assert_eq!(split("MsiExec.exe /I{AB-12}"), ("msiexec.exe".into(), "/X{AB-12}".into()));
        assert_eq!(split("MsiExec.exe /X{AB-12}"), ("msiexec.exe".into(), "/X{AB-12}".into()));
        assert_eq!(split_command("rundll32 aneh"), None);
    }

    #[test]
    fn tanggal_pemasangan() {
        assert_eq!(date("19700101"), Some(0));
        assert_eq!(date("20240229"), Some(19_782 * 86_400));
        assert_eq!(date("kemarin!"), None);
    }
}
