use crate::app::{Legaku, now};
use crate::theme::Theme;
use crate::ui::{Look, button, card, heading, icon, note};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::tree::{NodeId, ROOT, Tree, flag};
use legaku_core::treemap::{self, Rect};
use std::path::Path;

/// Kotak yang lebih banyak dari ini terlalu kecil untuk dibaca.
const MAX_BOXES: usize = 40;
const GAP: f32 = 3.;

struct Tile {
    /// Kosong untuk gabungan berkas kecil dan sisa.
    id: Option<NodeId>,
    name: SharedString,
    size: u64,
    folder: bool,
}

fn visible_children(tree: &Tree, folder: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    tree.children(folder).iter().copied().filter(|&c| !tree.node(c).has(flag::REMOVED))
}

/// Nama yang dikenal pengguna. Folder Tong Sampah aslinya bernama ".Trash".
fn shown_name(tree: &Tree, id: NodeId) -> String {
    let name = tree.name(id).to_string_lossy();
    if name == ".Trash" { "Tong Sampah".into() } else { name.into_owned() }
}

fn is_package(tree: &Tree, id: NodeId) -> bool {
    Path::new(tree.name(id)).extension().is_some_and(|e| {
        ["app", "photoslibrary", "musiclibrary", "tvlibrary", "fcpbundle", "imovielibrary"].iter().any(|p| e.eq_ignore_ascii_case(p))
    })
}

fn node_icon(tree: &Tree, id: NodeId) -> &'static str {
    let n = tree.node(id);
    if tree.name(id) == ".Trash" {
        "trash-2"
    } else if n.has(flag::DENIED) {
        "lock"
    } else if n.has(flag::CLOUD) {
        "cloud"
    } else if is_package(tree, id) {
        "package"
    } else if n.is_dir() {
        "folder"
    } else {
        "file"
    }
}

impl Legaku {
    pub fn render_explore(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let Some(found) = &self.found else { return div() };
        let tree = &found.tree;
        let total = tree.node(self.folder).size;
        div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(32.))
            .pt(px(28.))
            .pb(px(20.))
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(heading("Jelajahi", &t))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(total))),
            )
            .child(self.breadcrumbs(tree, &t, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(16.))
                    .child(div().flex_1().min_w_0().h_full().child(self.treemap(tree, &t, cx)))
                    .child(card(&t).w(px(330.)).flex_none().h_full().overflow_hidden().child(self.file_list(tree, &t, cx))),
            )
            .child(self.selection_bar(tree, &t, cx))
    }

    fn breadcrumbs(&self, tree: &Tree, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let mut chain = vec![self.folder];
        while let Some(&last) = chain.last()
            && last != ROOT
        {
            chain.push(tree.node(last).parent);
        }
        chain.reverse();
        // Jalur yang panjang dipotong di tengah supaya awal dan akhirnya tetap terlihat.
        let skip = chain.len().saturating_sub(6);
        let last = chain.len() - 1;
        div().flex().items_center().gap(px(2.)).h(px(26.)).overflow_hidden().children(
            chain.into_iter().enumerate().filter(move |(i, _)| *i == 0 || *i > skip).map(|(i, id)| {
                let name = if id == ROOT && tree.shown_root() == Path::new("/") { "Mac ini".to_owned() } else { shown_name(tree, id) };
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .when(i > 0, |d| d.child(icon("chevron-right", 13., t.text3)))
                    .when(i > 0 && i == skip + 1 && skip > 0, |d| {
                        d.child(div().text_color(t.text3).child("…")).child(icon("chevron-right", 13., t.text3))
                    })
                    .child(
                        div()
                            .id(("jalur", id as usize))
                            .role(Role::Link)
                            .aria_label(name.clone())
                            .focusable()
                            .tab_index(0)
                            .px(px(7.))
                            .py(px(3.))
                            .max_w(px(190.))
                            .truncate()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_color(if i == last { t.text } else { t.text2 })
                            .when(i == last, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .hover(move |s| s.bg(t.hover))
                            .focus_visible(move |s| s.bg(t.hover))
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| this.open_folder(id, cx))),
                    )
            }),
        )
    }

    fn tiles(&self, tree: &Tree) -> Vec<Tile> {
        let mut tiles: Vec<Tile> = visible_children(tree, self.folder)
            .filter(|&c| tree.node(c).size > 0)
            .take(MAX_BOXES)
            .map(|c| Tile { id: Some(c), name: shown_name(tree, c).into(), size: tree.node(c).size, folder: tree.node(c).is_dir() })
            .collect();
        let shown: u64 = tiles.iter().map(|b| b.size).sum();
        let rest = tree.node(self.folder).size.saturating_sub(shown);
        if rest > 0 {
            let at = tiles.partition_point(|b| b.size >= rest);
            tiles.insert(at, Tile { id: None, name: "Berkas kecil dan lainnya".into(), size: rest, folder: false });
        }
        tiles
    }

    fn treemap(&self, tree: &Tree, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let tiles = self.tiles(tree);
        if tiles.is_empty() {
            return card(&t)
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(note(
                    if tree.node(self.folder).has(flag::DENIED) {
                        "macOS belum mengizinkan Legaku melihat folder ini."
                    } else {
                        "Folder ini kosong."
                    },
                    &t,
                ))
                .into_any_element();
        }
        let view = cx.entity().downgrade();
        let selected = self.focus_node.as_ref().map(|(id, _)| *id);
        let total = tree.node(self.folder).size.max(1);
        container_query(move |area, _, _| {
            let sizes: Vec<u64> = tiles.iter().map(|b| b.size).collect();
            let boxes = treemap::layout(&sizes, Rect { x: 0., y: 0., w: area.width.into(), h: area.height.into() });
            let count = tiles.len();
            // Kotak setipis garis hanya mengganggu; barangnya tetap ada di daftar sebelahnya.
            let drawn = tiles.into_iter().zip(boxes).enumerate().filter(|(_, (_, r))| r.w > GAP + 3. && r.h > GAP + 3.);
            div().relative().size_full().children(drawn.map(move |(i, (b, r))| {
                let (w, h) = ((r.w - GAP).max(1.), (r.h - GAP).max(1.));
                // Yang terbesar paling pekat; berkas dan sisa memakai warna netral.
                let strength = 1. - (i as f32 / count.max(6) as f32) * 0.62;
                let (bg, fg) = if b.folder {
                    (t.accent.opacity(if t.dark { 0.42 * strength } else { 0.30 * strength + 0.04 }), t.text)
                } else {
                    (t.text3.opacity(if t.dark { 0.26 } else { 0.20 }), t.text)
                };
                let chosen = b.id.is_some() && b.id == selected;
                let percent = b.size as f64 * 100. / total as f64;
                let tip: SharedString = format!("{}\n{}, {:.0}% dari folder ini", b.name, fmt::bytes(b.size), percent).into();
                let (view, id, folder) = (view.clone(), b.id, b.folder);
                div()
                    .id(("kotak", i))
                    .absolute()
                    .left(px(r.x))
                    .top(px(r.y))
                    .w(px(w))
                    .h(px(h))
                    .rounded(px((w.min(h) * 0.12).min(9.)))
                    .overflow_hidden()
                    .bg(bg)
                    .border_2()
                    .border_color(if chosen { t.accent } else { transparent_black() })
                    .text_color(fg)
                    .when(w > 62. && h > 34., |d| {
                        d.px(px(9.))
                            .py(px(7.))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(if w > 180. && h > 90. { 15. } else { 12. }))
                                    .child(b.name.clone()),
                            )
                            .when(h > 52., |d| {
                                d.child(
                                    div()
                                        .truncate()
                                        .text_size(px(if w > 180. && h > 90. { 13. } else { 11. }))
                                        .text_color(t.text2)
                                        .child(fmt::bytes(b.size)),
                                )
                            })
                    })
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                    .when_some(id, |d, id| {
                        d.cursor_pointer().hover(move |s| s.border_color(t.accent.opacity(0.6))).on_click(move |event, _, cx| {
                            let twice = event.click_count() > 1;
                            view.update(cx, |this, cx| if folder && twice { this.open_folder(id, cx) } else { this.select_node(id, cx) })
                                .ok();
                        })
                    })
            }))
        })
        .into_any_element()
    }

    fn file_list(&self, tree: &Tree, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let ids: Vec<NodeId> = visible_children(tree, self.folder).collect();
        let (small, small_size) = tree.small_files(self.folder);
        let rows = ids.len() + (small > 0) as usize;
        uniform_list(
            "isi-folder",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let Some(found) = &this.found else { return Vec::new() };
                let tree = &found.tree;
                range
                    .map(|i| {
                        let Some(&id) = ids.get(i) else {
                            return div()
                                .id("kecil")
                                .w_full()
                                .h(px(38.))
                                .px(px(14.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .text_color(t.text3)
                                .child(icon("file", 16., t.text3))
                                .child(div().flex_1().truncate().child(format!("{} berkas kecil", fmt::count(small as u64))))
                                .child(fmt::bytes(small_size));
                        };
                        let n = tree.node(id);
                        let on = this.focus_node.as_ref().is_some_and(|(s, _)| *s == id);
                        let folder = n.is_dir();
                        let name = shown_name(tree, id);
                        div()
                            .id(("isi", id as usize))
                            .role(Role::ListItem)
                            .aria_label(format!("{name}, {}", fmt::bytes(n.size)))
                            .w_full()
                            .h(px(38.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .cursor_pointer()
                            .map(|d| if on { d.bg(t.accent_soft) } else { d.hover(move |s| s.bg(t.hover)) })
                            .child(icon(node_icon(tree, id), 16., if folder { t.accent } else { t.text3 }))
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(div().flex_none().text_color(t.text2).child(fmt::bytes(n.size)))
                            .child(
                                div().id(("masuk", id as usize)).size(px(22.)).flex().items_center().justify_center().rounded(px(6.)).when(
                                    folder,
                                    |d| {
                                        d.hover(move |s| s.bg(t.hover)).child(icon("chevron-right", 14., t.text3)).on_click(cx.listener(
                                            move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.open_folder(id, cx);
                                            },
                                        ))
                                    },
                                ),
                            )
                            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                if folder && event.click_count() > 1 { this.open_folder(id, cx) } else { this.select_node(id, cx) }
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.list)
        .size_full()
        .py(px(6.))
    }

    fn selection_bar(&self, tree: &Tree, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let bar = card(&t).flex_none().h(px(68.)).px(px(18.)).flex().items_center().gap(px(14.));
        let Some((id, allowed)) = &self.focus_node else {
            return bar
                .child(icon("info", 17., t.text3))
                .child(note("Klik sekali untuk memilih, klik dua kali untuk masuk ke foldernya.", &t));
        };
        let id = *id;
        let n = tree.node(id);
        let mut about = fmt::bytes(n.size);
        if n.is_dir() {
            about += &format!(", {} berkas", fmt::count(n.files as u64));
        }
        if n.mtime > 0 {
            about += &format!(", terakhir berubah {}", fmt::ago(n.mtime, now()));
        }
        let (line, color) = match allowed {
            Ok(()) => (about, t.text2),
            Err(why) => (why.to_string(), t.warn),
        };
        bar.child(icon(node_icon(tree, id), 20., t.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(shown_name(tree, id)))
                    .child(div().truncate().text_color(color).child(line)),
            )
            .child(
                button("finder", "Lihat di Finder", None, Look::Normal, true, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(id, cx))),
            )
            .when(allowed.is_ok(), |d| {
                d.child(
                    button("buang", "Pindahkan ke Tong Sampah", Some("trash-2"), Look::Normal, true, &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.ask_remove_node(id, cx))),
                )
            })
    }
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        div()
            .font_family(crate::FONT)
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .bg(t.raised)
            .border_1()
            .border_color(t.border)
            .shadow_md()
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(t.text)
            .child(self.0.clone())
    }
}
