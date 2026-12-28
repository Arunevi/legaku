//! Warna terang dan gelap. Semua warna di aplikasi diambil dari sini.

use gpui::{Global, Hsla, WindowAppearance, rgb, rgba};
use legaku_core::overview::Part;
use legaku_core::rules::Level;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub surface: Hsla,
    pub raised: Hsla,
    pub hover: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub text3: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub on_accent: Hsla,
    pub accent_soft: Hsla,
    pub warn: Hsla,
    pub warn_soft: Hsla,
    pub info: Hsla,
    pub info_soft: Hsla,
    pub danger: Hsla,
    pub track: Hsla,
    /// Pilihan yang aktif di dalam [`Theme::track`].
    pub thumb: Hsla,
    pub scrim: Hsla,
}

impl Global for Theme {}

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            _ => Self::light(),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            bg: rgb(0xFAFBF9).into(),
            sidebar: rgba(0xEEF1ECD0).into(),
            surface: rgb(0xFFFFFF).into(),
            raised: rgb(0xFFFFFF).into(),
            hover: rgba(0x1B1F1D0C).into(),
            border: rgb(0xE3E7E0).into(),
            text: rgb(0x18201C).into(),
            text2: rgb(0x55605A).into(),
            text3: rgb(0x76817B).into(),
            accent: rgb(0x0B7A62).into(),
            accent_hover: rgb(0x096650).into(),
            on_accent: rgb(0xFFFFFF).into(),
            accent_soft: rgb(0xE2F3EC).into(),
            warn: rgb(0x9A6208).into(),
            warn_soft: rgb(0xFBF0DA).into(),
            info: rgb(0x34659F).into(),
            info_soft: rgb(0xE6EEF8).into(),
            danger: rgb(0xB23A2A).into(),
            track: rgb(0xE7EBE4).into(),
            thumb: rgb(0xFFFFFF).into(),
            scrim: rgba(0x18201C59).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: rgb(0x141816).into(),
            sidebar: rgba(0x1A1F1CCC).into(),
            surface: rgb(0x1C211F).into(),
            raised: rgb(0x242A27).into(),
            hover: rgba(0xFFFFFF0F).into(),
            border: rgb(0x2C3330).into(),
            text: rgb(0xEDF1EE).into(),
            text2: rgb(0xA9B3AD).into(),
            text3: rgb(0x87928C).into(),
            accent: rgb(0x45CFAE).into(),
            accent_hover: rgb(0x63DCBF).into(),
            on_accent: rgb(0x06231C).into(),
            accent_soft: rgb(0x173A31).into(),
            warn: rgb(0xE5B15A).into(),
            warn_soft: rgb(0x3A2E17).into(),
            info: rgb(0x8DB7EA).into(),
            info_soft: rgb(0x1D2C3E).into(),
            danger: rgb(0xF08A7A).into(),
            track: rgb(0x2A312D).into(),
            thumb: rgb(0x424B46).into(),
            scrim: rgba(0x000000A6).into(),
        }
    }

    /// Warna bagian di batang penyimpanan. Urutannya sengaja selang-seling terang dan gelap
    /// supaya tetangganya mudah dibedakan, juga oleh yang buta warna.
    pub fn part(&self, part: Part) -> Hsla {
        let (light, dark) = match part {
            Part::Apps => (0x2F6FB3, 0x6FA8E6),
            Part::Media => (0xE08A3C, 0xF0A45E),
            Part::Documents => (0x0B7A62, 0x45CFAE),
            Part::Projects => (0xD9B93A, 0xE6CB5C),
            Part::AppData => (0x8A5AA8, 0xBE93DA),
            Part::System => (0x9AA59F, 0x6C7771),
        };
        rgb(if self.dark { dark } else { light }).into()
    }

    /// (warna teks, warna latar) untuk satu tingkat keamanan.
    pub fn level(&self, level: Level) -> (Hsla, Hsla) {
        match level {
            Level::Safe => (self.accent, self.accent_soft),
            Level::Review => (self.warn, self.warn_soft),
            Level::Guide => (self.info, self.info_soft),
        }
    }
}
