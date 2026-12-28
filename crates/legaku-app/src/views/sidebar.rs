use crate::app::{Legaku, Screen, now};
use crate::theme::Theme;
use crate::ui::icon;
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::rules::Level;

impl Legaku {
    pub fn render_sidebar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let safe = self.found.as_ref().map_or(0, |f| f.total(Level::Safe));
        div()
            .w(px(212.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(if cfg!(target_os = "macos") { t.sidebar } else { t.sidebar.alpha(1.) })
            .px(px(12.))
            .pb(px(14.))
            // Ruang untuk tiga tombol jendela macOS, sekaligus tempat menggeser jendela.
            .child(div().h(px(56.)).flex_none().window_control_area(WindowControlArea::Drag))
            .child(div().flex().flex_col().gap(px(2.)).children(Screen::ALL.map(|screen| {
                let on = self.screen == screen;
                let color = if on { t.accent } else { t.text2 };
                div()
                    .id(screen.title())
                    .role(Role::Tab)
                    .aria_label(screen.title())
                    .aria_selected(on)
                    .focusable()
                    .tab_index(0)
                    .h(px(34.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |s| s.border_color(t.accent))
                    .cursor_pointer()
                    .map(|d| {
                        if on {
                            d.bg(t.accent.opacity(if t.dark { 0.18 } else { 0.13 })).font_weight(FontWeight::SEMIBOLD)
                        } else {
                            d.hover(move |s| s.bg(t.hover))
                        }
                    })
                    .text_color(if on { t.text } else { t.text2 })
                    .child(icon(screen.icon(), 17., color))
                    .child(div().flex_1().child(screen.title()))
                    .when(screen == Screen::Clean && safe > 0, |d| {
                        d.child(div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(t.accent).child(fmt::bytes(safe)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.go(screen, cx)))
            })))
            .child(div().flex_1())
            .children(self.found.as_ref().map(|found| {
                let used = if found.disk.total > 0 { found.disk.used() as f32 / found.disk.total as f32 } else { 0. };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .px(px(10.))
                    .child(div().text_size(px(12.)).text_color(t.text2).child(format!(
                        "Sisa {} dari {}",
                        fmt::bytes(found.disk.free),
                        fmt::bytes(found.disk.total)
                    )))
                    .child(div().h(px(5.)).rounded_full().bg(t.track).child(
                        div().h_full().rounded_full().w(relative(used.clamp(0., 1.))).bg(if used > 0.92 { t.danger } else { t.accent }),
                    ))
                    .child(
                        div()
                            .id("pindai-ulang")
                            .role(Role::Button)
                            .aria_label("Pindai ulang")
                            .focusable()
                            .tab_index(0)
                            .mt(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(t.text3)
                            .cursor_pointer()
                            .hover(move |s| s.text_color(t.text))
                            .focus_visible(move |s| s.text_color(t.accent))
                            .child(icon("refresh-cw", 12., t.text3))
                            .child(format!("Dipindai {}", scanned(found.at)))
                            .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx))),
                    )
            }))
    }
}

fn scanned(at: i64) -> String {
    match (now() - at) / 60 {
        ..1 => "baru saja".into(),
        m @ 1..60 => format!("{m} menit lalu"),
        m @ 60..1440 => format!("{} jam lalu", m / 60),
        _ => fmt::ago(at, now()),
    }
}
