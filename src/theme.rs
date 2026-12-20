use amane::{Color, Palette, Service};

pub const TEXT_FONT: &str = "Adwaita Sans";
pub const ICON_FONT: &str = "JetBrainsMono Nerd Font";

/*
 * the neobrutalist look: a thick outline around everything, flat solid colours, round corners, and a hard shadow with
 * no blur, which is only a second rectangle behind the first. Amane's own `shadow` would start its heavy renderer (the
 * one `meter` avoids too), and a blurred one is the wrong look anyway
 */
pub const LINE: f32 = 2.0; // the outline around chips, cards and panels
pub const CHIP_SHADOW: f32 = 2.0; // how far a chip's shadow sticks out, which is also how far it moves when pressed
pub const PANEL_SHADOW: f32 = 5.0;

pub const CHIP_RADIUS: f32 = 8.0;
pub const RADIUS_SMALL: f32 = 7.0;
pub const CARD_RADIUS: f32 = 10.0;
pub const PANEL_RADIUS: f32 = 14.0;

/*
 * every color the shell uses, derived from the wallpaper through `Palette`. they're listed in two groups, so that
 * `faded` can't miss a color added later:
 *  - background: `glass`, the translucent base behind the bar's blur, and `panel`, a popup's background, a little
 *    more opaque. they stay solid while a panel fades in
 *  - content, everything drawn on them, which fades: `surface` (chips and cards) and `surface_hi` (the same,
 *    hovered), `border` for hairlines, the text colors `fg`, `dim` and `faint`, `accent` with `accent_soft` (a tint
 *    for active chips) and `on_accent` (text on an accent fill), and `red` and `yellow` for warnings. then the
 *    outline (`line`), the hard shadows (`shade`), and the bright fills `lead` (one of the others) to `tang`, which are only ever drawn
 *    with `ink` on them (see `tinted`)
 */
macro_rules! theme {
    (background { $($solid:ident),* $(,)? } content { $($fading:ident),* $(,)? }) => {
        #[derive(Clone, Copy)]
        pub struct Theme {
            $(pub $solid: Color,)*
            $(pub $fading: Color,)*
        }

        impl Theme {
            // the content colors through `fade`, the background ones as they are
            fn map_content(self, fade: impl Fn(Color) -> Color) -> Theme {
                Theme {
                    $($solid: self.$solid,)*
                    $($fading: fade(self.$fading),)*
                }
            }
        }
    };
}

theme! {
    background { glass, panel }
    content { surface, surface_hi, border, fg, dim, faint, accent, accent_soft, on_accent, red, yellow, green, blue, purple, orange, line, shade, ink, lead, coral, sun, teal, sky, pink, tang }
}

impl Theme {
    /*
     * what's on a panel at `amount` of its opacity, for a panel fading in. done on the colours rather than with
     * `Rectangle::opacity`: Amane draws anything with an opacity below 1 on a texture of its own the size of the
     * window and lays that over the rest, while plain colours are drawn straight in. pictures (icons, thumbnails)
     * have no colour to fade, so they appear at once.
     *
     * the panel's own background (and the bar's glass) stays as it is: a compositor's blur can show the wallpaper
     * behind it rather than the window below, so a background that starts out clear flashes the wallpaper over that
     * window
     */
    pub fn faded(self, amount: f32) -> Theme {
        if amount >= 1.0 {
            return self;
        }

        self.map_content(|color| Color::rgba(color.red(), color.green(), color.blue(), (f32::from(color.alpha()) * amount.max(0.0)).round() as u8))
    }

    /// the same theme for something filled with one of the bright colours: the fill is its surface, and all that's
    /// written on it is ink, in the dark mode too. a fading panel's ink is already faded, so its opacity carries over
    pub fn tinted(&self, fill: Color) -> Theme {
        let shown = f32::from(self.ink.alpha()) / 255.0;
        let ink = |amount: f32| alpha(self.ink, amount * shown);
        let white = Color::rgba(255, 255, 255, self.ink.alpha());

        Theme {
            surface: fill,
            surface_hi: mix(fill, white, 0.45),
            fg: ink(1.0),
            dim: ink(0.80),
            faint: ink(0.62),
            accent: ink(1.0),
            accent_soft: mix(fill, white, 0.45),
            on_accent: fill,
            ..*self
        }
    }

    /// the theme for a row or tile that's chosen or switched on, tinted with `fill`, and this one as it is otherwise
    pub fn when(&self, on: bool, fill: Color) -> Theme {
        if on { self.tinted(fill) } else { *self }
    }

    // turns the translucent colours either kind of theme starts with into flat ones: solid backgrounds, a full
    // strength outline, and stronger secondary text, since nothing is blurred behind it any more
    pub fn flat(self, light: bool) -> Theme {
        let background = Color::rgb(self.panel.red(), self.panel.green(), self.panel.blue());
        let surface = over(self.surface, background);

        Theme {
            glass: background,
            panel: background,
            surface,
            surface_hi: if light { mix(surface, self.sun, 0.32) } else { mix(surface, self.fg, 0.14) },
            border: self.fg,
            dim: alpha(self.fg, 0.76),
            faint: alpha(self.fg, 0.60),
            accent_soft: if light { self.pink } else { mix(background, self.pink, 0.40) },
            line: self.fg,
            shade: if light { self.fg } else { self.tang },
            ..self
        }
    }
}

/// what's written on the bright fills, the warm black of printing ink
pub const INK: Color = Color::rgb(0x17, 0x13, 0x0f);

/// the warm white of the paper under it. every wallpaper gets this one rather than a white with a tint of its own: a
/// blue picture's comes out cold and grey next to the paints. it's the panels in the light mode, and the text and
/// outlines in the dark one
pub const PAPER: Color = Color::rgb(0xf7, 0xe9, 0xd3);

pub fn alpha(color: Color, amount: f32) -> Color {
    Color::rgba(color.red(), color.green(), color.blue(), (amount.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let lerp = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;

    Color::rgba(
        lerp(a.red(), b.red()),
        lerp(a.green(), b.green()),
        lerp(a.blue(), b.blue()),
        lerp(a.alpha(), b.alpha()),
    )
}

/// the colours in use, dark or light (see schemes.rs for the mode): a named scheme when one is picked, the wallpaper's
/// otherwise
pub fn theme() -> Theme {
    themed(crate::schemes::light())
}

/// the dark colours whatever the mode, for the lock screen and the login screen: both lay their text over a dimmed
/// wallpaper, which stays dark
pub fn dark() -> Theme {
    themed(false)
}

// the chosen scheme's colours, or the wallpaper's
pub fn themed(light: bool) -> Theme {
    crate::schemes::chosen().map_or_else(|| from_wallpaper(light), |scheme| scheme.theme(light))
}

pub fn from_wallpaper(light: bool) -> Theme {
    let palette = Palette::read();

    derive(palette.background(), palette.accent(), palette.colors(), light)
}

/*
 * every role has a fixed lightness, and the wallpaper only lends its hues (and some of its saturation). mixing the
 * wallpaper's own colours toward black and white makes the bar's depth and contrast depend on the picture: a wallpaper
 * whose darkest colour is a mid grey gives a light bar with weak text. this way every wallpaper reads the same and
 * only the colour changes. the light mode's whites don't even take the hue, see `PAPER`
 */
struct Tones {
    background: f32, // the glass and panels
    surface: f32,    // chips and cards
    surface_hi: f32, // the same, hovered
    accent: f32,    // read as text on the background
    on_accent: f32, // text on an accent fill
    signal: f32,    // red and yellow
    glass: f32,     // how solid the bar's glass is over the blur, and a panel
    panel: f32,
}

const DARK: Tones = Tones { background: 0.075, surface: 0.15, surface_hi: 0.22, accent: 0.68, on_accent: 0.12, signal: 0.70, glass: 0.62, panel: 0.78 };

/*
 * the light mode: cream paper (see `PAPER`, whose own lightness `background` is) rather than white, with nearly white
 * chips. chips darker than the panels were tried first and vanished on the bar: what shows through
 * the glass pulls it down to their lightness when the wallpaper is dark. lighter ones stand out on the bar whatever
 * is behind it. a hovered chip is a step darker, where the dark mode's is a step lighter. the glass is more solid
 * than the dark one, or a dark wallpaper turns the bar a muddy mid grey.
 *
 * the accent and the signal colours only start at their lightness here: a yellow has to be far darker than a blue to
 * read on a light background, so each is darkened until it does (see `readable`) on LIGHT_UNDER, about the darkest
 * they're written on, which is a hovered chip
 */
const LIGHT: Tones = Tones { background: 0.898, surface: 0.965, surface_hi: 0.915, accent: 0.45, on_accent: 0.97, signal: 0.45, glass: 0.88, panel: 0.92 };

const LIGHT_UNDER: f32 = 0.82;

/// the least contrast text needs to read (WCAG's AA), which light colours are darkened to
pub const READS: f32 = 4.5;

// a hue is only kept when there's colour to keep: a grey has none, and its hue would turn it red
const GREY: f32 = 0.08;

// the signal hues start from these (red, yellow, green, blue, purple, orange) and lean a little toward the accent, so
// they belong to the wallpaper's colours
pub const SEEDS: [Color; 6] = [
    Color::rgb(0xf7, 0x76, 0x8e),
    Color::rgb(0xe0, 0xaf, 0x68),
    Color::rgb(0x9e, 0xce, 0x6a),
    Color::rgb(0x7a, 0xa2, 0xf7),
    Color::rgb(0xbb, 0x9a, 0xf7),
    Color::rgb(0xff, 0x9e, 0x64),
];

/// `colors` is the whole palette, which the bright fills are mixed from (see paints.rs)
pub fn derive(background: Color, accent: Color, colors: &[Color], light: bool) -> Theme {
    let tones = if light { &LIGHT } else { &DARK };

    // the dark mode's background takes the wallpaper's hue, the light mode's is paper
    let base = |lightness: f32| if light { relit(PAPER, lightness, 0.0, 1.0) } else { relit(background, lightness, 0.0, 0.35) };

    let fg = if light { INK } else { PAPER };

    // a light accent and the signal colours read on the darkest thing they're written on
    let under = base(LIGHT_UNDER);
    let lit = relit(accent, tones.accent, 0.45, 0.82);
    let accent_color = if light { readable(lit, under, READS) } else { lit };

    let [red, yellow, green, blue, purple, orange] = signals(accent_color, under, light);

    let (glass, panel) = backgrounds(base(tones.background), light);

    // the bright fills are as light in both modes, as they always have ink on them
    let crate::paints::Paints { five: [sun, teal, sky, pink, tang], lead } = crate::paints::paints(colors);

    Theme {
        glass,
        panel,
        surface: alpha(base(tones.surface), 0.80),
        surface_hi: alpha(base(tones.surface_hi), 0.90),
        border: alpha(fg, 0.10),
        fg,
        dim: alpha(fg, 0.62),
        faint: alpha(fg, 0.38),
        accent: accent_color,
        accent_soft: alpha(accent_color, 0.22),
        on_accent: relit(accent, tones.on_accent, 0.0, 0.50),
        red,
        yellow,
        green,
        blue,
        purple,
        orange,
        line: fg,
        shade: fg,
        ink: INK,
        lead,
        coral: crate::paints::CORAL,
        sun,
        teal,
        sky,
        pink,
        tang,
    }
    .flat(light)
}

/// the bar's glass and a panel's background in this colour, as see-through as the mode has them
pub fn backgrounds(color: Color, light: bool) -> (Color, Color) {
    let tones = if light { &LIGHT } else { &DARK };

    (alpha(color, tones.glass), alpha(color, tones.panel))
}

/// the six signal colours (warnings, or syntax colours for other apps): the seed hues, leaning a little toward the
/// accent. on a dark background they're as light as the red and yellow; on a light one they're darkened until they
/// read on `background`
pub fn signals(accent: Color, background: Color, light: bool) -> [Color; 6] {
    let tones = if light { &LIGHT } else { &DARK };

    SEEDS.map(|seed| {
        let color = relit(mix(seed, accent, 0.20), tones.signal, 0.48, 0.82);

        if light { readable(color, background, READS) } else { color }
    })
}

/// the colour with its lightness moved away from `against`'s, a little at a time, until the two are `least` apart in
/// contrast: darker on a light background, lighter on a dark one. a colour that already reads comes back untouched
pub fn readable(color: Color, against: Color, least: f32) -> Color {
    let (hue, saturation, mut lightness) = to_hsl(color);

    let step = if to_hsl(against).2 > 0.5 { -0.02 } else { 0.02 };

    let mut result = color;

    while contrast(result, against) < least && (0.02..=0.98).contains(&lightness) {
        lightness += step;

        result = from_hsl(hue, saturation, lightness);
    }

    result
}

/// WCAG contrast between two opaque colours, from 1 (the same) to 21 (black on white)
pub fn contrast(a: Color, b: Color) -> f32 {
    let luminance = |color: Color| {
        let linear = |channel: u8| {
            let value = f32::from(channel) / 255.0;

            if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };

        0.2126 * linear(color.red()) + 0.7152 * linear(color.green()) + 0.0722 * linear(color.blue())
    };

    let (light, dark) = (luminance(a).max(luminance(b)), luminance(a).min(luminance(b)));

    (light + 0.05) / (dark + 0.05)
}

/// a translucent colour as it looks laid over `under`, for apps that want solid colours
pub fn over(color: Color, under: Color) -> Color {
    let solid = Color::rgb(color.red(), color.green(), color.blue());

    mix(under, solid, f32::from(color.alpha()) / 255.0)
}

/// "#rrggbb"
pub fn hex(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.red(), color.green(), color.blue())
}

// the colour's hue at the given lightness, its saturation kept within `least..=most` (a grey stays grey)
fn relit(color: Color, lightness: f32, least: f32, most: f32) -> Color {
    let (hue, saturation, _) = to_hsl(color);

    let saturation = if saturation < GREY { saturation } else { saturation.clamp(least, most) };

    from_hsl(hue, saturation, lightness)
}

// hue in degrees, saturation and lightness 0..1
pub fn to_hsl(color: Color) -> (f32, f32, f32) {
    let [r, g, b] = [color.red(), color.green(), color.blue()].map(|channel| f32::from(channel) / 255.0);

    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let lightness = (high + low) / 2.0;
    let spread = high - low;

    if spread == 0.0 {
        return (0.0, 0.0, lightness);
    }

    let saturation = spread / (1.0 - (2.0 * lightness - 1.0).abs());

    let hue = if high == r {
        60.0 * ((g - b) / spread).rem_euclid(6.0)
    } else if high == g {
        60.0 * ((b - r) / spread + 2.0)
    } else {
        60.0 * ((r - g) / spread + 4.0)
    };

    (hue, saturation.min(1.0), lightness)
}

fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let second = chroma * (1.0 - ((hue / 60.0).rem_euclid(2.0) - 1.0).abs());
    let offset = lightness - chroma / 2.0;

    let (r, g, b) = match hue.rem_euclid(360.0) {
        h if h < 60.0 => (chroma, second, 0.0),
        h if h < 120.0 => (second, chroma, 0.0),
        h if h < 180.0 => (0.0, chroma, second),
        h if h < 240.0 => (0.0, second, chroma),
        h if h < 300.0 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };

    let channel = |value: f32| ((value + offset).clamp(0.0, 1.0) * 255.0).round() as u8;

    Color::rgb(channel(r), channel(g), channel(b))
}

#[cfg(test)]
pub mod tests {
    use super::{Color, DARK, LIGHT, PAPER, READS, contrast, derive, from_hsl, readable, to_hsl};

    fn opaque(color: Color) -> Color {
        Color::rgb(color.red(), color.green(), color.blue())
    }

    // wallpapers of every kind: a dark desert, a pale grey, a vivid magenta, and a black and white one
    const WALLPAPERS: [(Color, Color); 4] = [
        (Color::rgb(0x2a, 0x1a, 0x10), Color::rgb(0xe0, 0x90, 0x40)),
        (Color::rgb(0x88, 0x88, 0x8c), Color::rgb(0x70, 0x90, 0xb0)),
        (Color::rgb(0x40, 0x00, 0x30), Color::rgb(0xff, 0x00, 0xc0)),
        (Color::rgb(0x00, 0x00, 0x00), Color::rgb(0x80, 0x80, 0x80)),
    ];

    #[test]
    fn hsl_round_trips() {
        for color in [Color::rgb(0xf7, 0x76, 0x8e), Color::rgb(0x12, 0x34, 0x56), Color::rgb(0x80, 0x80, 0x80), Color::rgb(0, 0xff, 0)] {
            let (hue, saturation, lightness) = to_hsl(color);
            let back = from_hsl(hue, saturation, lightness);

            for (a, b) in [(color.red(), back.red()), (color.green(), back.green()), (color.blue(), back.blue())] {
                assert!(a.abs_diff(b) <= 1, "{color:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn every_wallpaper_gets_the_same_depth() {
        for (light, tones) in [(false, &DARK), (true, &LIGHT)] {
            for (background, accent) in WALLPAPERS {
                let (_, _, lightness) = to_hsl(opaque(derive(background, accent, &[accent], light).panel));

                assert!((lightness - tones.background).abs() < 0.01, "panel lightness {lightness}");
            }
        }
    }

    #[test]
    fn text_and_accent_read_on_every_wallpaper() {
        for (background, accent) in WALLPAPERS {
            let theme = derive(background, accent, &[accent], false);
            let panel = opaque(theme.panel);

            assert!(contrast(theme.fg, panel) >= 12.0, "text contrast {}", contrast(theme.fg, panel));
            assert!(contrast(theme.accent, panel) >= 6.0, "accent contrast {}", contrast(theme.accent, panel));
            assert!(contrast(theme.on_accent, theme.accent) >= 4.5, "on-accent contrast {}", contrast(theme.on_accent, theme.accent));
            assert!(contrast(theme.red, panel) >= 4.5, "red contrast {}", contrast(theme.red, panel));
        }
    }

    // the light mode reads as well: on the panel, and on the chips at rest and hovered
    #[test]
    fn the_light_mode_reads_on_every_wallpaper() {
        for (background, accent) in WALLPAPERS {
            let theme = derive(background, accent, &[accent], true);

            for under in [opaque(theme.panel), opaque(theme.surface), opaque(theme.surface_hi)] {
                assert!(contrast(theme.fg, under) >= 12.0, "text contrast {}", contrast(theme.fg, under));
                assert!(contrast(theme.accent, under) >= READS, "accent contrast {}", contrast(theme.accent, under));

                for signal in [theme.red, theme.yellow, theme.green, theme.blue, theme.purple, theme.orange] {
                    assert!(contrast(signal, under) >= READS, "signal contrast {}", contrast(signal, under));
                }
            }

            assert!(contrast(theme.on_accent, theme.accent) >= READS, "on-accent contrast {}", contrast(theme.on_accent, theme.accent));
        }
    }

    #[test]
    fn a_colour_that_reads_is_left_alone() {
        let white = Color::rgb(0xff, 0xff, 0xff);
        let navy = Color::rgb(0x10, 0x20, 0x60);
        let yellow = Color::rgb(0xf0, 0xd0, 0x30);

        assert_eq!(readable(navy, white, READS), navy);

        let darkened = readable(yellow, white, READS);

        assert!(contrast(darkened, white) >= READS);

        // still a yellow, only darker
        assert!((to_hsl(darkened).0 - to_hsl(yellow).0).abs() < 2.0);
        assert!(to_hsl(darkened).2 < to_hsl(yellow).2);

        // and lightened on a dark background
        let black = Color::rgb(0, 0, 0);

        assert!(to_hsl(readable(navy, black, READS)).2 > to_hsl(navy).2);
    }

    #[test]
    fn fading_scales_every_colour() {
        let theme = derive(WALLPAPERS[0].0, WALLPAPERS[0].1, &[], false);
        let half = theme.faded(0.5);

        assert_eq!(half.fg.alpha(), 128);
        assert_eq!(half.surface.alpha(), (f32::from(theme.surface.alpha()) * 0.5).round() as u8);

        // the background stays, so the blur behind it never shows through clear
        assert_eq!(half.panel.alpha(), theme.panel.alpha());
        assert_eq!(theme.faded(0.0).accent.alpha(), 0);
        assert_eq!(theme.faded(1.0).border.alpha(), theme.border.alpha());
    }

    #[test]
    fn a_grey_wallpaper_stays_grey_in_the_dark() {
        let theme = derive(Color::rgb(0x50, 0x50, 0x50), Color::rgb(0x99, 0x99, 0x99), &[], false);

        let panel = opaque(theme.panel);

        assert!(panel.red() == panel.green() && panel.green() == panel.blue(), "{panel:?}");
    }

    #[test]
    fn the_light_mode_is_paper_on_every_wallpaper() {
        for (background, accent) in WALLPAPERS {
            let panel = derive(background, accent, &[accent], true).panel;

            for (channel, paper) in [(panel.red(), PAPER.red()), (panel.green(), PAPER.green()), (panel.blue(), PAPER.blue())] {
                assert!(channel.abs_diff(paper) <= 1, "{panel:?}");
            }
        }
    }
}
