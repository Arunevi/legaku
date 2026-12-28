//! Tampilan Legaku. Semua keputusan soal berkas ada di `legaku-core`; di sini hanya layar.

mod app;
mod assets;
mod config;
mod theme;
mod ui;
mod views;

use app::{Legaku, Screen};
use gpui::{prelude::*, *};
use theme::Theme;

actions!(legaku, [Quit, CloseWindow, Rescan, Escape, NextField, PreviousField, GoSummary, GoClean, GoExplore, GoHistory]);

/// Di Linux (hanya untuk pengembangan) dipakai Inter, yang bentuknya paling dekat.
pub const FONT: &str = if cfg!(target_os = "macos") { ".SystemUIFont" } else { "Inter" };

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
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-r", Rescan, None),
            KeyBinding::new("escape", Escape, None),
            KeyBinding::new("tab", NextField, None),
            KeyBinding::new("shift-tab", PreviousField, None),
            KeyBinding::new("cmd-1", GoSummary, None),
            KeyBinding::new("cmd-2", GoClean, None),
            KeyBinding::new("cmd-3", GoExplore, None),
            KeyBinding::new("cmd-4", GoHistory, None),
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
                MenuItem::action(Screen::History.title(), GoHistory),
                MenuItem::separator(),
                MenuItem::action("Pindai ulang", Rescan),
            ]),
            Menu::new("Jendela").items([MenuItem::action("Tutup jendela", CloseWindow)]),
        ]);

        let bounds = Bounds::centered(None, size(px(1120.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(920.), px(620.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Legaku".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(18.), px(18.))),
            }),
            window_background: WindowBackgroundAppearance::Blurred,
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
            cx.new(|cx| Legaku::new(config, window, cx))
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
