use crate::app::Legaku;
use crate::app::now;
use crate::theme::Theme;
use crate::ui::{Look, button, card, heading, icon, note, page, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::history::{History, State};

/// Catatan yang lebih lama tetap tersimpan, hanya tidak ditampilkan.
const SHOWN: usize = 200;

impl Legaku {
    pub fn render_history(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let records = self.history.records();
        page("riwayat")
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("Riwayat", &t))
                    .child(button("buka-sampah", "Buka Tong Sampah", Some("trash-2"), Look::Normal, true, &t).on_click(cx.listener(|this, _, _, _| this.open_trash()))),
            )
            .child(note("Semua yang pernah kamu pindahkan lewat Legaku. Selama Tong Sampah belum dikosongkan, semuanya bisa kembali ke tempat asalnya.", &t))
            .children(self.notice.clone().map(|n| div().flex().items_center().gap(px(10.)).px(px(14.)).py(px(10.)).rounded(px(10.)).bg(t.info_soft).child(icon("info", 16., t.info)).child(div().flex_1().child(n))))
            .map(|d| {
                if records.is_empty() {
                    return d.child(card(&t).p(px(36.)).flex().flex_col().items_center().gap(px(12.)).child(tile("history", 44., t.text3, t.track)).child(note("Belum ada yang dipindahkan.", &t)));
                }
                d.child(card(&t).p(px(6.)).flex().flex_col().children(records.iter().enumerate().rev().take(SHOWN).map(|(i, r)| {
                    let state = History::state(r);
                    let (label, color) = match state {
                        State::InTrash => ("Di Tong Sampah", t.text2),
                        State::Restored => ("Sudah dikembalikan", t.accent),
                        State::Emptied => ("Sudah dikosongkan", t.text3),
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .px(px(12.))
                        .py(px(9.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(r.title.clone()))
                                .child(div().truncate().text_size(px(12.)).text_color(t.text3).child(self.friendly(&r.path))),
                        )
                        .child(div().w(px(90.)).flex_none().text_size(px(12.)).text_color(t.text3).child(fmt::ago(r.time, now())))
                        .child(div().w(px(130.)).flex_none().text_size(px(12.)).text_color(color).child(label))
                        .child(div().w(px(70.)).flex_none().text_right().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(r.size)))
                        .child(div().w(px(124.)).flex_none().flex().justify_end().when(state == State::InTrash, |d| {
                            d.child(button(("kembalikan", i), "Kembalikan", Some("undo-2"), Look::Normal, true, &t).h(px(28.)).on_click(cx.listener(move |this, _, _, cx| this.restore(i, cx))))
                        }))
                })))
            })
    }
}
