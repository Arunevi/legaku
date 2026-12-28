//! Bagian-bagian kecil yang dipakai di semua layar.

use crate::theme::Theme;
use gpui::{prelude::*, *};

pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg().path(SharedString::from(format!("icons/{name}.svg"))).size(px(size)).flex_none().text_color(color)
}

/// Ikon di dalam kotak lembut berwarna.
pub fn tile(name: &str, size: f32, color: Hsla, bg: Hsla) -> Div {
    div().size(px(size)).flex_none().flex().items_center().justify_center().rounded(px(size * 0.28)).bg(bg).child(icon(
        name,
        size * 0.52,
        color,
    ))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Primary,
    Normal,
    Quiet,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon_name: Option<&str>,
    look: Look,
    enabled: bool,
    t: &Theme,
) -> Stateful<Div> {
    let label = label.into();
    let (bg, fg, border) = match look {
        Look::Primary => (t.accent, t.on_accent, t.accent),
        Look::Normal => (t.raised, t.text, t.border),
        Look::Quiet => (transparent_black(), t.text2, transparent_black()),
    };
    let (hover, ring) = (if look == Look::Primary { t.accent_hover } else { t.hover }, t.accent);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .h(px(32.))
        .px(px(if look == Look::Quiet { 10. } else { 14. }))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .rounded(px(8.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .whitespace_nowrap()
        .when_some(icon_name, |d, name| d.child(icon(name, 15., fg)))
        .child(label)
        .map(|d| {
            if enabled {
                d.focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(|s| s.opacity(0.85))
                    .focus_visible(move |s| s.border_color(ring))
            } else {
                d.opacity(0.45)
            }
        })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Check {
    Off,
    Some,
    On,
}

pub fn checkbox(state: Check, t: &Theme) -> Div {
    let on = state != Check::Off;
    div()
        .size(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(if on { t.accent } else { t.text3 })
        .when(on, |d| d.bg(t.accent).child(icon(if state == Check::On { "check" } else { "minus" }, 13., t.on_accent)))
}

pub fn card(t: &Theme) -> Div {
    div().rounded(px(14.)).bg(t.surface).border_1().border_color(t.border)
}

pub fn heading(text: impl Into<SharedString>, t: &Theme) -> Div {
    div().text_size(px(22.)).line_height(px(28.)).font_weight(FontWeight::BOLD).text_color(t.text).child(text.into())
}

pub fn note(text: impl Into<SharedString>, t: &Theme) -> Div {
    div().text_size(px(13.)).line_height(px(19.)).text_color(t.text2).child(text.into())
}

/// Angka besar dengan satuan yang lebih kecil, misalnya "42,3 GB".
pub fn big_size(bytes: u64, size: f32, color: Hsla) -> Div {
    let (value, unit) = legaku_core::fmt::bytes_parts(bytes);
    div()
        .flex()
        .items_baseline()
        .gap(px(size * 0.14))
        .text_color(color)
        .child(div().text_size(px(size)).line_height(px(size * 1.12)).font_weight(FontWeight::BOLD).child(value))
        .child(div().text_size(px(size * 0.5)).line_height(px(size * 1.12)).font_weight(FontWeight::SEMIBOLD).child(unit))
}

/// Bilah tindakan di bawah layar: ringkasan pilihan di kiri, tombolnya di kanan.
pub fn action_bar(title: String, text: String, button: Stateful<Div>, t: &Theme) -> Div {
    div()
        .flex_none()
        .h(px(68.))
        .px(px(32.))
        .flex()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(t.border)
        .bg(t.surface)
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(12.)).text_color(t.text3).child(text)),
        )
        .child(button.h(px(38.)))
}

/// Memotong nama yang panjang di tengah, supaya awal dan jenis berkasnya tetap terbaca.
pub fn shorten(name: &str, max: usize) -> String {
    let count = name.chars().count();
    if count <= max {
        return name.to_owned();
    }
    let (head, tail) = (max * 2 / 3, max - max * 2 / 3 - 1);
    name.chars().take(head).chain(['…']).chain(name.chars().skip(count - tail)).collect()
}

/// Isi layar yang bisa digulir, dengan jarak tepi yang sama di semua layar.
pub fn page(id: &'static str) -> Stateful<Div> {
    div().id(id).size_full().overflow_y_scroll().px(px(32.)).pt(px(28.)).pb(px(32.)).flex().flex_col().gap(px(18.))
}
