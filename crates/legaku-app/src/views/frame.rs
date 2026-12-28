//! Bingkai jendela di Windows dan pemberitahuan singkat di bawah layar.

use crate::app::Legaku;
use crate::motion;
use crate::theme::Theme;
use crate::ui::icon;
use gpui::{prelude::*, *};

/// Di Mac tombol jendelanya digambar macOS. Di Linux ini hanya untuk melihat hasilnya.
fn own_buttons() -> bool {
    cfg!(windows) || cfg!(target_os = "linux") && std::env::var_os("LEGAKU_BINGKAI").is_some()
}

impl Legaku {
    pub fn render_titlebar(&self, t: &Theme, window: &Window, _: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !own_buttons() {
            return None;
        }
        let t = *t;
        let full = window.is_maximized();
        let button = |id: &'static str, name: &'static str, label: &'static str, area: WindowControlArea, close: bool| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .window_control_area(area)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(move |s| s.bg(if close { rgb(0xC42B1C).into() } else { t.hover }))
                .child(icon(name, 14., t.text2))
        };
        Some(
            div()
                .flex_none()
                .h(px(34.))
                .w_full()
                .flex()
                .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
                .child(button("kecilkan", "minus", "Kecilkan jendela", WindowControlArea::Min, false))
                .child(button(
                    "besarkan",
                    if full { "copy" } else { "square" },
                    if full { "Kembalikan ukuran jendela" } else { "Penuhkan jendela" },
                    WindowControlArea::Max,
                    false,
                ))
                .child(button("tutup", "x", "Tutup jendela", WindowControlArea::Close, true)),
        )
    }

    pub fn render_toast(&self, t: &Theme) -> Option<impl IntoElement + use<>> {
        let t = *t;
        let toast = self.toast.as_ref()?;
        let body = div()
            .max_w(px(520.))
            .px(px(16.))
            .py(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(12.))
            .bg(t.raised)
            .border_1()
            .border_color(t.border)
            .shadow_lg()
            .child(icon(toast.icon, 16., t.accent))
            .child(div().min_w_0().line_height(px(18.)).child(toast.text.clone()));
        Some(
            deferred(div().absolute().left_0().right_0().bottom(px(86.)).flex().justify_center().child(motion::rise(
                body,
                ("kabar", toast.count),
                220,
                14.,
            )))
            .with_priority(2),
        )
    }
}
