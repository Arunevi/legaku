//! Pertanyaan ke Windows.

use super::{Apps, RunningApp};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{SHDefExtractIconW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

/// Semua program yang sedang berjalan.
pub fn running() -> Apps {
    let mut found = Vec::new();
    // SAFETY: potretnya ditutup di akhir, dan ukuran strukturnya diisi seperti yang diminta.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Apps::default() };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more.is_ok() {
            let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let file = String::from_utf16_lossy(&entry.szExeFile[..end]);
            let stem = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(&file);
            found.push(RunningApp {
                bundle_id: stem.into(),
                name: known_title(stem),
                path: program_path(entry.th32ProcessID).unwrap_or_default(),
            });
            more = Process32NextW(snapshot, &mut entry);
        }
        let _ = CloseHandle(snapshot);
    }
    Apps(found)
}

fn program_path(id: u32) -> Option<String> {
    // SAFETY: pegangannya ditutup sebelum kembali, dan buffernya milik kita.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

/// Nama yang dikenal pengguna untuk program yang nama berkasnya kurang jelas.
fn known_title(program: &str) -> String {
    let known = [
        ("chrome", "Google Chrome"),
        ("msedge", "Microsoft Edge"),
        ("brave", "Brave"),
        ("firefox", "Firefox"),
        ("code", "Visual Studio Code"),
        ("slack", "Slack"),
        ("spotify", "Spotify"),
    ];
    known.iter().find(|k| k.0.eq_ignore_ascii_case(program)).map_or(program, |k| k.1).to_owned()
}

/// Letak program menurut Windows, misalnya "chrome" menjadi "C:\Program Files\...\chrome.exe".
pub fn program(name: &str) -> Option<PathBuf> {
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}.exe");
    let found = [CURRENT_USER, LOCAL_MACHINE].iter().find_map(|root| root.open(&key).ok()?.get_string("").ok())?;
    Some(PathBuf::from(found.trim_matches('"')))
}

/// Ikon sebuah program atau berkas .ico sebagai PNG.
pub fn icon(path: &Path) -> Option<Vec<u8>> {
    const SIZE: i32 = 64;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: semua objek GDI dilepas di akhir, dan ukuran buffer sesuai dengan yang diminta.
    unsafe {
        let mut icon = HICON::default();
        SHDefExtractIconW(PCWSTR(name.as_ptr()), 0, 0, Some(&mut icon), None, SIZE as u32).ok().ok()?;
        if icon.is_invalid() {
            return None;
        }
        let screen = GetDC(None);
        let canvas = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(canvas), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let pixels = bitmap.ok().and_then(|bitmap| {
            let old = SelectObject(canvas, bitmap.into());
            let drawn = DrawIconEx(canvas, 0, 0, icon, SIZE, SIZE, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            let copy = std::slice::from_raw_parts(bits.cast::<u8>(), (SIZE * SIZE * 4) as usize).to_vec();
            SelectObject(canvas, old);
            let _ = DeleteObject(bitmap.into());
            drawn.ok().map(|()| copy)
        });
        let _ = DeleteDC(canvas);
        ReleaseDC(None, screen);
        let _ = DestroyIcon(icon);
        to_png(pixels?, SIZE as u32)
    }
}

/// Dari BGRA dengan alfa yang sudah dikalikan ke PNG.
fn to_png(mut pixels: Vec<u8>, size: u32) -> Option<Vec<u8>> {
    let opaque = pixels.chunks_exact(4).all(|p| p[3] == 0);
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        if opaque {
            // Ikon lama tidak punya alfa sama sekali.
            p[3] = 255;
        } else if p[3] > 0 {
            for c in 0..3 {
                p[c] = (p[c] as u32 * 255 / p[3] as u32).min(255) as u8;
            }
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&pixels).ok()?;
    Some(out)
}

pub fn reduce_motion() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows menulis satu BOOL ke tempat yang kita sediakan.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default()) };
    asked.is_ok() && !on.as_bool()
}

/// Membuka sesuatu dengan aplikasi bawaannya, atau dengan kata kerja lain seperti "properties".
pub fn open(target: &std::ffi::OsStr, verb: Option<&str>) -> std::io::Result<()> {
    let target = HSTRING::from(target);
    let verb = verb.map(HSTRING::from);
    // SAFETY: semua teks hidup selama panggilan.
    let result = unsafe {
        ShellExecuteW(None::<HWND>, verb.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())), &target, w!(""), None, SW_SHOWNORMAL)
    };
    if result.0 as usize > 32 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}
