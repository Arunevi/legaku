//! Gerakan yang dipakai di seluruh aplikasi, supaya semuanya terasa dari satu tempat.
//! Semuanya otomatis diam kalau pengguna meminta sistemnya mengurangi gerakan.

use gpui::{prelude::*, *};
use std::time::Duration;

/// Untuk yang pindah tempat: cepat sampai, tanpa memantul.
pub const SNAPPY: SpringConfig = SpringConfig::new(520., 44., 1.);
/// Untuk batang dan angka: lebih tenang, supaya terbaca.
pub const GENTLE: SpringConfig = SpringConfig::new(120., 22., 1.);

pub fn quick(ms: u64) -> Animation {
    Animation::new(Duration::from_millis(ms)).with_easing(ease_out_quint())
}

/// Muncul sambil naik sedikit.
pub fn rise<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>, ms: u64, distance: f32) -> AnimationElement<E> {
    element.with_animation(id, quick(ms), move |d, t| d.opacity(t).relative().top(px(distance * (1. - t))))
}

/// Baris ke-`i` di sebuah daftar, muncul sedikit lebih lambat dari baris di atasnya.
pub fn stagger<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>, i: usize) -> AnimationElement<E> {
    let wait = (i.min(12) * 22) as f32;
    let total = 240. + wait;
    let start = wait / total;
    let animation = Animation::new(Duration::from_millis(total as u64)).with_easing(|t| t);
    element.with_animation(id, animation, move |d, t| {
        let t = ease_out_quint()(((t - start) / (1. - start)).clamp(0., 1.));
        d.opacity(t).relative().top(px(8. * (1. - t)))
    })
}

/// Batang yang memanjang ke ukuran barunya. `share` antara 0 dan 1 dari lebar induknya.
pub fn bar(element: Div, id: impl Into<ElementId>, share: f32) -> impl IntoElement {
    let target = if share.is_finite() { share.clamp(0., 1.) } else { 0. };
    element.with_spring(id, SpringAnimation::new(GENTLE).to(target).from(0.), |d, w| d.w(relative(w.clamp(0., 1.))))
}

pub fn spinner(size: f32, color: Hsla) -> impl IntoElement {
    // 30 gambar per detik sudah halus untuk putaran sekecil ini, dan jauh lebih hemat baterai.
    crate::ui::icon("loader-circle", size, color).with_animation(
        "putar",
        Animation::new(Duration::from_millis(1100)).repeat().with_max_fps(30.),
        |d, t| d.with_transformation(Transformation::rotate(percentage(t))),
    )
}
