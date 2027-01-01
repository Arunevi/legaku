#![cfg_attr(windows, windows_subsystem = "windows")]
//! Tampilan Legaku. Semua keputusan soal berkas ada di `legaku-core`; di sini hanya layar.

mod app;
mod assets;
mod config;
mod contoh;
mod found;
mod menu;
mod motion;
mod settings;
mod theme;
mod ui;
mod views;

use app::{Legaku, Screen};
use gpui::{prelude::*, *};
use theme::Theme;

actions!(
    legaku,
    [
        Quit,
        CloseWindow,
        Rescan,
        Escape,
        NextField,
        PreviousField,
        GoSummary,
        GoClean,
        GoExplore,
        GoCopies,
        GoApps,
        GoGrowth,
        GoHistory,
        GoUp,
        MenuUp,
        MenuDown,
        MenuEnter
    ]
);

/// Di Linux (hanya untuk pengembangan) dipakai Inter, yang bentuknya paling dekat.
pub const FONT: &str = if cfg!(target_os = "macos") {
    ".SystemUIFont"
} else if cfg!(windows) {
    "Segoe UI"
} else {
    "Inter"
};

/// Tombol utama sistemnya: Command di Mac, Ctrl di Windows.
macro_rules! main_key {
    ($key:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

fn main() {
    let config = match config::Config::load() {
        Ok(config) => config,
        Err(e) => {
            eprintln!("Legaku tidak bisa dibuka: {e}");
            std::process::exit(1);
        }
    };
    gpui_platform::application().with_assets(assets::Assets).run(move |cx: &mut App| {
        cx.set_global(forced_theme().unwrap_or_else(|| Theme::for_appearance(cx.window_appearance())));
        cx.set_reduce_motion(legaku_core::system::reduce_motion());
        cx.bind_keys([
            KeyBinding::new(main_key!("q"), Quit, None),
            KeyBinding::new(main_key!("w"), CloseWindow, None),
            KeyBinding::new(main_key!("r"), Rescan, None),
            KeyBinding::new("escape", Escape, None),
            KeyBinding::new("tab", NextField, None),
            KeyBinding::new("shift-tab", PreviousField, None),
            KeyBinding::new(main_key!("1"), GoSummary, None),
            KeyBinding::new(main_key!("2"), GoClean, None),
            KeyBinding::new(main_key!("3"), GoExplore, None),
            KeyBinding::new(main_key!("4"), GoCopies, None),
            KeyBinding::new(main_key!("5"), GoApps, None),
            KeyBinding::new(main_key!("6"), GoGrowth, None),
            KeyBinding::new(main_key!("7"), GoHistory, None),
            KeyBinding::new(main_key!("up"), GoUp, None),
            KeyBinding::new("backspace", GoUp, None),
            KeyBinding::new("f5", Rescan, None),
            KeyBinding::new("up", MenuUp, Some("Menu")),
            KeyBinding::new("down", MenuDown, Some("Menu")),
            KeyBinding::new("enter", MenuEnter, Some("Menu")),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus([
            Menu::new("Legaku").items([
                MenuItem::os_submenu("Layanan", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Keluar dari Legaku", Quit),
            ]),
            Menu::new("Lihat").items([
                MenuItem::action(Screen::Summary.title(), GoSummary),
                MenuItem::action(Screen::Clean.title(), GoClean),
                MenuItem::action(Screen::Explore.title(), GoExplore),
                MenuItem::action(Screen::Copies.title(), GoCopies),
                MenuItem::action(Screen::Apps.title(), GoApps),
                MenuItem::action(Screen::Growth.title(), GoGrowth),
                MenuItem::action(Screen::History.title(), GoHistory),
                MenuItem::separator(),
                MenuItem::action("Pindai ulang", Rescan),
            ]),
            Menu::new("Jendela").items([MenuItem::action("Tutup jendela", CloseWindow)]),
        ]);

        let bounds = Bounds::centered(None, forced_size().unwrap_or(size(px(1120.), px(760.))), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(920.), px(620.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Legaku".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(18.), px(18.))),
            }),
            window_background: if cfg!(target_os = "macos") {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            },
            app_id: Some("com.arunevi.legaku".into()),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            window
                .observe_window_appearance(|window, cx| {
                    if forced_theme().is_none() {
                        cx.set_global(Theme::for_appearance(window.appearance()));
                        window.refresh();
                    }
                })
                .detach();
            let view = cx.new(|cx| Legaku::new(config, window, cx));
            // Tombol tutup jendela juga menunggu pemindahan yang sedang berjalan.
            let busy = view.downgrade();
            window.on_window_should_close(cx, move |_, cx| !busy.read_with(cx, |this, _| this.busy()).unwrap_or(false));
            view
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                eprintln!("Jendela Legaku tidak bisa dibuka: {e}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Hanya untuk mengambil gambar tampilan dalam dua warna.
fn forced_theme() -> Option<Theme> {
    match std::env::var("LEGAKU_WARNA").ok()?.as_str() {
        "gelap" => Some(Theme::dark()),
        "terang" => Some(Theme::light()),
        _ => None,
    }
}

/// Hanya untuk mengambil gambar tampilan di ukuran lain, misalnya `LEGAKU_UKURAN=920x620`.
fn forced_size() -> Option<Size<Pixels>> {
    let wanted = std::env::var("LEGAKU_UKURAN").ok()?;
    let (w, h) = wanted.split_once('x')?;
    Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
}
