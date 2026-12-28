use crate::app::{Legaku, now};
use crate::found::Growth;
use crate::menu::Menu;
use crate::motion;
use crate::theme::Theme;
use crate::ui::{big_size, card, heading, icon, note, page, tile};
use gpui::{prelude::*, *};
use legaku_core::growth::Change;
use legaku_core::tree::NodeId;
use legaku_core::{fmt, words};

const RANGES: [(i64, &str); 4] = [(1, "Kemarin"), (7, "Seminggu"), (30, "Sebulan"), (365, "Paling lama")];

fn signed(delta: i64) -> String {
    format!("{}{}", if delta < 0 { "−" } else { "+" }, fmt::bytes(delta.unsigned_abs()))
}

impl Legaku {
    pub fn render_growth(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let page = page("bertambah").child(heading("Yang bertambah", &t));
        let Some(g) = &self.growth else { return page };
        let Some(since) = g.since else {
            return page.child(
                card(&t)
                    .p(px(40.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.))
                    .child(tile("trending-up", 56., t.accent, t.accent_soft))
                    .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child("Jejak pertama sudah disimpan"))
                    .child(
                        note("Setiap kali memindai, Legaku mencatat ukuran foldermu di komputer ini. Mulai pemindaian berikutnya, di sini terlihat folder mana yang bertambah.", &t)
                            .max_w(px(430.))
                            .text_center(),
                    ),
            );
        };
        let total: i64 = g.line.last().map_or(0, |l| l.1 as i64) - g.line.iter().find(|l| l.0 == since).map_or(0, |l| l.1 as i64);
        let up: Vec<&Change> = g.changes.iter().filter(|c| c.delta > 0).take(30).collect();
        let mut down: Vec<&Change> = g.changes.iter().filter(|c| c.delta < 0).collect();
        down.reverse();
        down.truncate(10);
        let top = g.changes.iter().map(|c| c.delta.unsigned_abs()).max().unwrap_or(1).max(1);

        page.child(self.ranges(g, &t, cx))
            .child(
                card(&t)
                    .p(px(22.))
                    .flex()
                    .items_center()
                    .gap(px(28.))
                    .child(
                        div()
                            .w(px(230.))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().text_color(t.text2).child(format!("Sejak {}", fmt::ago(since, now()))))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(big_size(total.unsigned_abs(), 34., if total > 0 { t.warn } else { t.accent }))
                                    .child(icon(if total > 0 { "trending-up" } else { "trending-down" }, 22., if total > 0 { t.warn } else { t.accent })),
                            )
                            .child(div().text_size(px(12.)).text_color(t.text3).child(if total > 0 {
                                "lebih banyak ruang yang terpakai"
                            } else {
                                "lebih sedikit ruang yang terpakai"
                            })),
                    )
                    .child(div().flex_1().h(px(96.)).child(line_chart(g, since, &t))),
            )
            .when(g.partial != !self.has_access, |d| {
                d.child(note("Salah satu pemindaiannya dibuat tanpa izin penuh, jadi sebagian selisihnya bisa jadi hanya folder yang tadinya tidak terlihat.", &t).text_color(t.warn))
            })
            .map(|d| {
                if up.is_empty() && down.is_empty() {
                    d.child(
                        card(&t).p(px(36.)).flex().flex_col().items_center().gap(px(12.)).child(tile("check", 44., t.accent, t.accent_soft)).child(note("Tidak ada folder yang berubah banyak.", &t)),
                    )
                } else {
                    d
                }
            })
            .when(!up.is_empty(), |d| d.child(self.changes("Bertambah", 0, &up, top, &t, cx)))
            .when(!down.is_empty(), |d| d.child(self.changes("Berkurang", 1000, &down, top, &t, cx)))
    }

    fn ranges(&self, g: &Growth, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let _ = g;
        div().flex().child(div().flex().gap(px(3.)).p(px(3.)).rounded(px(10.)).bg(t.track).children(RANGES.map(|(days, title)| {
            let on = self.days == days;
            div()
                .id(title)
                .role(Role::Tab)
                .aria_label(title)
                .aria_selected(on)
                .focusable()
                .tab_index(0)
                .h(px(30.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .map(|d| {
                    if on {
                        d.bg(t.thumb).font_weight(FontWeight::SEMIBOLD).shadow_xs()
                    } else {
                        d.text_color(t.text2).hover(move |s| s.text_color(t.text))
                    }
                })
                .focus_visible(move |s| s.border_color(t.accent))
                .child(title)
                .on_click(cx.listener(move |this, _, _, cx| this.show_days(days, cx)))
        })))
    }

    fn changes(
        &self,
        title: &'static str,
        base: usize,
        list: &[&Change],
        top: u64,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = *t;
        div().flex().flex_col().gap(px(10.)).child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title)).child(
            card(&t).p(px(6.)).flex().flex_col().children(list.iter().enumerate().map(|(i, c)| {
                let (node, path) = (c.node, c.path.clone());
                let color = if c.delta > 0 { t.warn } else { t.accent };
                let name = c.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.friendly(&c.path));
                let place = c.path.parent().map(|p| self.friendly(p)).unwrap_or_default();
                let about = self.fresh_text(c).unwrap_or(place);
                let row = div()
                    .id(("berubah", base + i))
                    .role(Role::Button)
                    .aria_label(format!("{name}, {}", signed(c.delta)))
                    .h(px(50.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(9.))
                    .when(node.is_some(), |d| d.cursor_pointer().focusable().tab_index(0))
                    .hover(move |s| s.bg(t.hover))
                    .focus_visible(move |s| s.bg(t.hover))
                    .child(icon(if node.is_some() { "folder" } else { "x" }, 18., t.text3))
                    .child(
                        div()
                            .w(px(300.))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
                                    .when(c.new, |d| {
                                        d.child(
                                            div()
                                                .flex_none()
                                                .px(px(6.))
                                                .rounded_full()
                                                .bg(t.warn_soft)
                                                .text_color(t.warn)
                                                .text_size(px(10.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child("Baru"),
                                        )
                                    }),
                            )
                            .child(div().truncate().text_size(px(11.)).text_color(t.text3).child(about)),
                    )
                    .child(div().flex_1().h(px(6.)).rounded_full().bg(t.track).child(motion::bar(
                        div().h_full().rounded_full().bg(color),
                        ("batang-berubah", base + i),
                        c.delta.unsigned_abs() as f32 / top as f32,
                    )))
                    .child(
                        div()
                            .w(px(110.))
                            .flex_none()
                            .text_right()
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(color).child(signed(c.delta)))
                            .child(div().text_size(px(11.)).text_color(t.text3).child(if node.is_some() {
                                format!("sekarang {}", fmt::bytes(c.size))
                            } else {
                                "sudah tidak ada".into()
                            })),
                    )
                    .when_some(node, |d, node| {
                        d.on_click(cx.listener(move |this, _, _, cx| this.open_folder(node, cx))).on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, _, cx| this.change_menu(node, path.clone(), e.position, cx)),
                        )
                    });
                motion::stagger(div().child(row), ("baris-berubah", base + i), i)
            })),
        )
    }

    /// Berkas baru yang menjelaskan pertambahannya, misalnya "film.mov 2 GB, dan 2 lagi".
    fn fresh_text(&self, c: &Change) -> Option<String> {
        let tree = &self.found.as_ref()?.tree;
        let (first, rest) = c.fresh.split_first().filter(|_| c.delta > 0)?;
        let name = |id: NodeId| tree.name(id).to_string_lossy().into_owned();
        let mut text = format!("{} {}", name(*first), fmt::bytes(tree.node(*first).size));
        if !rest.is_empty() {
            text += &format!(", dan {} berkas baru lagi", rest.len());
        }
        Some(text)
    }

    fn change_menu(&mut self, node: NodeId, path: std::path::PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let Some(change) = self.growth.as_ref().and_then(|g| g.changes.iter().find(|c| c.node == Some(node))) else { return };
        let fresh: Vec<(NodeId, String)> =
            change.fresh.iter().map(|&f| (f, format!("Lihat {}", crate::ui::shorten(&found.tree.name(f).to_string_lossy(), 26)))).collect();
        let mut menu = Menu::new(self.friendly(&path), at)
            .item("Lihat di Jelajahi", "compass", move |this, _, cx| this.open_folder(node, cx))
            .item(format!("Lihat di {}", words::FILES), "folder-open", move |this, _, cx| this.reveal(node, cx))
            .line();
        for (id, label) in fresh {
            menu = menu.item(label, "file", move |this, _, cx| this.show_in_explore(id, cx));
        }
        menu = menu
            .line()
            .item("Salin alamat", "clipboard-copy", move |this, _, cx| this.copy_text(path.display().to_string(), "Alamatnya", cx));
        self.open_menu(menu, cx);
    }
}

/// Ruang terpakai dari waktu ke waktu, dengan titik pada jejak yang dibandingkan.
fn line_chart(g: &Growth, since: i64, t: &Theme) -> impl IntoElement + use<> {
    let (t, points) = (*t, g.line.clone());
    let draw = move |bounds: Bounds<Pixels>, shown: f32, window: &mut Window| {
        let (first, last) = (points[0].0, points[points.len() - 1].0);
        let low = points.iter().map(|p| p.1).min().unwrap_or(0) as f32;
        let high = points.iter().map(|p| p.1).max().unwrap_or(1) as f32;
        let span = (high - low).max(1.);
        let (w, h) = (bounds.size.width - px(12.), bounds.size.height - px(16.));
        let at = |p: &(i64, u64)| {
            let x = (p.0 - first) as f32 / (last - first).max(1) as f32;
            let y = 1. - (p.1 as f32 - low) / span * shown;
            point(bounds.origin.x + px(6.) + w * x, bounds.origin.y + px(8.) + h * y)
        };
        let mut area = PathBuilder::fill();
        let mut line = PathBuilder::stroke(px(2.));
        let floor = bounds.origin.y + bounds.size.height;
        area.move_to(point(at(&points[0]).x, floor));
        for (i, p) in points.iter().enumerate() {
            area.line_to(at(p));
            if i == 0 { line.move_to(at(p)) } else { line.line_to(at(p)) }
        }
        area.line_to(point(at(&points[points.len() - 1]).x, floor));
        area.close();
        if let Ok(area) = area.build() {
            window.paint_path(area, t.accent.opacity(0.10));
        }
        if let Ok(line) = line.build() {
            window.paint_path(line, t.accent);
        }
        for p in points.iter().filter(|p| p.0 == since || p.0 == last) {
            let c = at(p);
            let dot = |r: f32| Bounds::new(point(c.x - px(r), c.y - px(r)), size(px(2. * r), px(2. * r)));
            window.paint_quad(gpui::fill(dot(5.), t.surface).corner_radii(px(5.)));
            window.paint_quad(gpui::fill(dot(3.5), t.accent).corner_radii(px(3.5)));
        }
    };
    if g.line.len() < 2 {
        return div().into_any_element();
    }
    let draw = std::rc::Rc::new(draw);
    div()
        .size_full()
        .with_animation(("garis", g.line.len()), motion::quick(500), move |d, shown| {
            let draw = draw.clone();
            d.child(canvas(|_, _, _| {}, move |bounds, _, window, _| draw(bounds, shown, window)).size_full())
        })
        .into_any_element()
}
