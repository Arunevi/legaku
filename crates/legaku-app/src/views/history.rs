use crate::app::Legaku;
use crate::app::now;
use crate::menu::Menu;
use crate::theme::Theme;
use crate::ui::{Look, button, card, heading, note, page, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::history::{History, State};
use legaku_core::words::{self, fill};

/// Catatan yang lebih lama tetap tersimpan, hanya tidak ditampilkan.
const SHOWN: usize = 200;

impl Legaku {
    pub fn render_history(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let records = self.history.records();
        let in_bin = if cfg!(windows) { "Di Recycle Bin" } else { "Di Tong Sampah" };
        page("riwayat")
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("Riwayat", &t))
                    .child(button("buka-sampah", fill("Buka {sampah}"), Some("trash-2"), Look::Normal, true, &t).on_click(cx.listener(|this, _, _, cx| this.open_trash(cx)))),
            )
            .child(note(fill("Semua yang pernah kamu pindahkan lewat Legaku. Selama {sampah} belum dikosongkan, semuanya bisa kembali ke tempat asalnya."), &t))
            .map(|d| {
                if records.is_empty() {
                    return d.child(card(&t).p(px(36.)).flex().flex_col().items_center().gap(px(12.)).child(tile("history", 44., t.text3, t.track)).child(note("Belum ada yang dipindahkan.", &t)));
                }
                d.child(card(&t).p(px(6.)).flex().flex_col().children(records.iter().enumerate().rev().take(SHOWN).map(|(i, r)| {
                    let place = self.friendly(&r.path);
                    let title = if r.title == place { name_of(&r.path) } else { r.title.clone() };
                    let state = self.states.get(i).copied().unwrap_or(State::Emptied);
                    let (label, color) = match state {
                        State::InTrash => (in_bin, t.text2),
                        State::Restored => ("Sudah dikembalikan", t.accent),
                        State::Emptied => ("Sudah dikosongkan", t.text3),
                    };

                    div()
                        .id(("riwayat-baris", i))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(9.))
                        .hover(move |s| s.bg(t.hover))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(title))
                                .child(div().truncate().text_size(px(12.)).text_color(t.text3).child(place)),
                        )
                        .child(div().w(px(90.)).flex_none().text_size(px(12.)).text_color(t.text3).child(fmt::ago(r.time, now())))
                        .child(div().w(px(130.)).flex_none().text_size(px(12.)).text_color(color).child(label))
                        .child(div().w(px(70.)).flex_none().text_right().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(r.size)))
                        .child(div().w(px(124.)).flex_none().flex().justify_end().when(state == State::InTrash, |d| {
                            d.child(button(("kembalikan", i), "Kembalikan", Some("undo-2"), Look::Normal, true, &t).h(px(28.)).on_click(cx.listener(move |this, _, _, cx| this.restore(i, cx))))
                        }))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.record_menu(i, e.position, cx)))
                })))
            })
    }

    fn record_menu(&mut self, index: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(r) = self.history.records().get(index).cloned() else { return };
        let state = History::state(&r);
        let mut menu = Menu::new(r.title.clone(), at);
        if state == State::InTrash {
            menu = menu.item("Kembalikan ke tempat asalnya", "undo-2", move |this, _, cx| this.restore(index, cx));
        }
        let place = match state {
            State::InTrash => Some(r.trashed.clone()),
            State::Restored => Some(r.path.clone()),
            State::Emptied => None,
        };
        if let Some(place) = place {
            menu = menu.item(format!("Lihat di {}", words::FILES), "folder-open", move |_, _, cx| cx.reveal_path(&place));
        }
        let path = r.path.display().to_string();
        menu = menu.line().item("Salin alamat asalnya", "clipboard-copy", move |this, _, cx| this.copy_text(path.clone(), "Alamatnya", cx));
        self.open_menu(menu, cx);
    }
}

/// Salinan berkas dicatat dengan alamatnya, jadi di daftar cukup namanya supaya tidak tertulis dua kali.
fn name_of(path: &std::path::Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}
