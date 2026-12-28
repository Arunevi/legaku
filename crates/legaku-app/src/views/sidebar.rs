use crate::app::{Legaku, Screen, now};
use crate::motion;
use crate::theme::Theme;
use crate::ui::icon;
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::rules::Level;

const ROW: f32 = 34.;
const ROW_GAP: f32 = 2.;

impl Legaku {
    pub fn render_sidebar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let safe = self.total(Level::Safe);
        let at = Screen::ALL.iter().position(|&s| s == self.screen).unwrap_or(0);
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
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(ROW_GAP))
                    .child(
                        // Latar pilihan yang aktif bergeser ke baris barunya, bukan berkedip.
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .h(px(ROW))
                            .rounded(px(8.))
                            .bg(t.accent.opacity(if t.dark { 0.18 } else { 0.13 }))
                            .with_spring(
                                "pilihan",
                                SpringAnimation::new(motion::SNAPPY).to(at as f32 * (ROW + ROW_GAP)).with_epsilon(0.2),
                                |d, y| d.top(px(y)),
                            ),
                    )
                    .children(Screen::ALL.map(|screen| {
                        let on = self.screen == screen;
                        let color = if on { t.accent } else { t.text2 };
                        div()
                            .id(screen.title())
                            .role(Role::Tab)
                            .aria_label(screen.title())
                            .aria_selected(on)
                            .focusable()
                            .tab_index(0)
                            .h(px(ROW))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(transparent_black())
                            .focus_visible(move |s| s.border_color(t.accent))
                            .cursor_pointer()
                            .map(|d| if on { d.font_weight(FontWeight::SEMIBOLD) } else { d.hover(move |s| s.bg(t.hover)) })
                            .text_color(if on { t.text } else { t.text2 })
                            .child(icon(screen.icon(), 17., color))
                            .child(div().flex_1().child(screen.title()))
                            .when(screen == Screen::Clean && safe > 0, |d| {
                                d.child(
                                    div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(t.accent).child(fmt::bytes(safe)),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.go(screen, cx)))
                    })),
            )
            .child(div().flex_1())
            .children(self.found.as_ref().map(|found| {
                let used =
                    if found.derived.disk.total > 0 { found.derived.disk.used() as f32 / found.derived.disk.total as f32 } else { 0. };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .px(px(10.))
                    .child(div().text_size(px(12.)).text_color(t.text2).child(format!(
                        "Sisa {} dari {}",
                        fmt::bytes(found.derived.disk.free),
                        fmt::bytes(found.derived.disk.total)
                    )))
                    .child(div().h(px(5.)).rounded_full().bg(t.track).child(motion::bar(
                        div().h_full().rounded_full().bg(if used > 0.92 { t.danger } else { t.accent }),
                        "terpakai",
                        used,
                    )))
                    .child(match &self.scanning {
                        Some(s) => div()
                            .mt(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(t.text3)
                            .child(motion::spinner(12., t.accent))
                            .child(format!("Memindai {:.0}%", s.share() * 100.))
                            .into_any_element(),
                        None => div()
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
                            .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx)))
                            .into_any_element(),
                    })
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
