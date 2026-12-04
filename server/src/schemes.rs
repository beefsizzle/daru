use amane::Color;

use crate::theme::{Theme, derive};

/*
 * stands in for daru's schemes.rs, which theme.rs asks for the colours. the server keeps one dark look: the
 * colours daru took from the CachyOS glass wallpaper, spread over the theme by theme.rs as daru does for any
 * wallpaper. to change it, put another background, text and accent here
 */
const BACKGROUND: Color = Color::rgb(0x0e, 0x11, 0x13);
const FOREGROUND: Color = Color::rgb(0x82, 0xb8, 0xc4);
const ACCENT: Color = Color::rgb(0x0d, 0x6b, 0x81);

pub struct Scheme;

impl Scheme {
    pub fn theme(&self, light: bool) -> Option<Theme> {
        Some(derive(BACKGROUND, FOREGROUND, ACCENT, light))
    }
}

pub fn chosen() -> Option<&'static Scheme> {
    Some(&Scheme)
}

pub fn light() -> bool {
    false
}
