//! Menu klik kanan. Bisa dipakai dengan tetikus maupun tombol panah.

use crate::app::Legaku;
use crate::motion;
use crate::theme::Theme;
use crate::ui::icon;
use gpui::{prelude::*, *};
use std::rc::Rc;

type Handler = Rc<dyn Fn(&mut Legaku, &mut Window, &mut Context<Legaku>)>;

pub enum Entry {
    Item {
        label: SharedString,
        icon: &'static str,
        danger: bool,
        run: Handler,
    },
    /// Keterangan kenapa sesuatu tidak ditawarkan.
    Note(SharedString),
    Line,
}

#[derive(Default)]
pub struct Menu {
    pub title: SharedString,
    pub at: Point<Pixels>,
    pub entries: Vec<Entry>,
    pub active: Option<usize>,
}

impl Menu {
    pub fn new(title: impl Into<SharedString>, at: Point<Pixels>) -> Self {
        Self { title: title.into(), at, ..Default::default() }
    }
    pub fn item(
        mut self,
        label: impl Into<SharedString>,
        icon: &'static str,
        run: impl Fn(&mut Legaku, &mut Window, &mut Context<Legaku>) + 'static,
    ) -> Self {
        self.entries.push(Entry::Item { label: label.into(), icon, danger: false, run: Rc::new(run) });
        self
    }
    pub fn danger(
        mut self,
        label: impl Into<SharedString>,
        icon: &'static str,
        run: impl Fn(&mut Legaku, &mut Window, &mut Context<Legaku>) + 'static,
    ) -> Self {
        self.entries.push(Entry::Item { label: label.into(), icon, danger: true, run: Rc::new(run) });
        self
    }
    pub fn note(mut self, text: impl Into<SharedString>) -> Self {
        self.entries.push(Entry::Note(text.into()));
        self
    }
    /// Garis pemisah. Tidak pernah dobel atau di awal.
    pub fn line(mut self) -> Self {
        if !matches!(self.entries.last(), None | Some(Entry::Line)) {
            self.entries.push(Entry::Line);
        }
        self
    }

    /// Pilihan berikutnya ke bawah atau ke atas, melompati garis dan keterangan.
    fn step(&mut self, down: bool) {
        let items: Vec<usize> = (0..self.entries.len()).filter(|&i| matches!(self.entries[i], Entry::Item { .. })).collect();
        if items.is_empty() {
            return;
        }
        let at = self.active.and_then(|a| items.iter().position(|&i| i == a));
        let next = match (at, down) {
            (None, true) => 0,
            (None, false) => items.len() - 1,
            (Some(at), true) => (at + 1) % items.len(),
            (Some(at), false) => (at + items.len() - 1) % items.len(),
        };
        self.active = Some(items[next]);
    }
}

impl Legaku {
    pub fn open_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        if self.dialog.is_none() && !menu.entries.is_empty() {
            self.menu = Some(menu);
            self.menu_count += 1;
            cx.notify();
        }
    }

    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn menu_step(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.step(down);
            cx.notify();
        }
    }

    pub fn menu_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.menu.as_ref().and_then(|m| m.active);
        if let Some(i) = active {
            self.menu_run(i, window, cx);
        }
    }

    fn menu_run(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        if let Some(Entry::Item { run, .. }) = menu.entries.get(i) {
            run(self, window, cx);
        }
        cx.notify();
    }

    pub fn render_menu(&self, t: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let t = *t;
        let menu = self.menu.as_ref()?;
        let rows = menu.entries.iter().enumerate().map(|(i, entry)| match entry {
            Entry::Line => div().h(px(1.)).my(px(5.)).mx(px(8.)).bg(t.border).into_any_element(),
            Entry::Note(text) => div()
                .px(px(10.))
                .py(px(5.))
                .max_w(px(270.))
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(t.text3)
                .child(text.clone())
                .into_any_element(),
            Entry::Item { label, icon: name, danger, .. } => {
                let on = menu.active == Some(i);
                let color = if *danger { t.danger } else { t.text };
                div()
                    .id(("menu", i))
                    .role(Role::MenuItem)
                    .aria_label(label.clone())
                    .h(px(30.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(color)
                    .when(on, |d| d.bg(if *danger { t.danger.opacity(0.14) } else { t.accent.opacity(if t.dark { 0.22 } else { 0.14 }) }))
                    .child(icon(name, 15., if *danger { t.danger } else { t.text2 }))
                    .child(div().flex_1().whitespace_nowrap().child(label.clone()))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(menu) = &mut this.menu
                            && menu.active != Some(i)
                        {
                            menu.active = Some(i);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.menu_run(i, window, cx)))
                    .into_any_element()
            }
        });
        let panel = div()
            .id("menu-klik-kanan")
            .role(Role::Menu)
            .aria_label(menu.title.clone())
            .occlude()
            .min_w(px(220.))
            .max_w(px(330.))
            .p(px(5.))
            .rounded(px(12.))
            .bg(t.raised)
            .border_1()
            .border_color(t.border)
            .shadow_lg()
            .text_size(px(13.))
            .child(
                div()
                    .px(px(10.))
                    .pt(px(5.))
                    .pb(px(6.))
                    .truncate()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text3)
                    .child(menu.title.clone()),
            )
            .children(rows)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
            .with_animation(("menu-muncul", self.menu_count), motion::quick(130), |d, t| d.opacity(t).mt(px(-5. * (1. - t))));
        Some(deferred(anchored().position(menu.at).snap_to_window_with_margin(px(8.)).child(panel)).with_priority(3))
    }
}
