use amane::{Color, Service};

use crate::theme::{INK, READS, Theme, alpha, backgrounds, mix, readable};

/*
 * named colour schemes, picked in the wallpaper picker, which replace the colours the shell takes from the wallpaper
 * until "Wallpaper" is picked again. unlike the wallpaper's colours, which only lend their hues to fixed lightnesses
 * (see theme::derive), a scheme is drawn with its own colours, so Nord looks like Nord. the choice is kept in
 * ~/.local/state/amane-shell/scheme, and `amane ipc call scheme <name>|wallpaper` picks one from a keybind.
 *
 * the mode, dark or light, is kept next to it (`mode`, and `amane ipc call mode light|dark|toggle`). the wallpaper's
 * colours have a light side made the same way as the dark one, and every scheme has a light version of its own, like
 * Catppuccin's Latte
 */
pub struct Scheme {
    pub name: &'static str,
    dark: Shades,
    light: Shades,
}

#[derive(Clone, Copy)]
struct Shades {
    background: Color,
    foreground: Color,
    accent: Color,
    hues: [Color; 6], // red, yellow, green, blue, purple, orange
}

const fn hex(value: u32) -> Color {
    Color::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const fn shades(background: u32, foreground: u32, accent: u32, hues: [u32; 6]) -> Shades {
    let [red, yellow, green, blue, purple, orange] = hues;

    Shades {
        background: hex(background),
        foreground: hex(foreground),
        accent: hex(accent),
        hues: [hex(red), hex(yellow), hex(green), hex(blue), hex(purple), hex(orange)],
    }
}

const fn scheme(name: &'static str, dark: Shades, light: Shades) -> Scheme {
    Scheme { name, dark, light }
}

// the light versions are Catppuccin Latte, Everforest Light (medium), Nord's Snow Storm with its darker blue as the
// accent, and Tokyo Night Day
pub const SCHEMES: &[Scheme] = &[
    // this branch's own: paper, ink and a box of poster paints
    scheme(
        "Neo",
        shades(0x1d1916, 0xf7e9d3, 0xf58a4b, [0xf0614f, 0xf9bc3c, 0x4fb39b, 0x8fb2ee, 0xf48fb8, 0xf0743a]),
        shades(0xf7e9d3, 0x17130f, 0xd9480f, [0xd9382a, 0xb87900, 0x1f7f6b, 0x3466c2, 0xc83c7c, 0xd9480f]),
    ),
    scheme(
        "Catppuccin",
        shades(0x1e1e2e, 0xcdd6f4, 0xcba6f7, [0xf38ba8, 0xf9e2af, 0xa6e3a1, 0x89b4fa, 0xf5c2e7, 0xfab387]),
        shades(0xeff1f5, 0x4c4f69, 0x8839ef, [0xd20f39, 0xdf8e1d, 0x40a02b, 0x1e66f5, 0xea76cb, 0xfe640b]),
    ),
    scheme(
        "Everforest",
        shades(0x2d353b, 0xd3c6aa, 0xa7c080, [0xe67e80, 0xdbbc7f, 0xa7c080, 0x7fbbb3, 0xd699b6, 0xe69875]),
        shades(0xfdf6e3, 0x5c6a72, 0x8da101, [0xf85552, 0xdfa000, 0x8da101, 0x3a94c5, 0xdf69ba, 0xf57d26]),
    ),
    scheme(
        "Nord",
        shades(0x2e3440, 0xd8dee9, 0x88c0d0, [0xbf616a, 0xebcb8b, 0xa3be8c, 0x81a1c1, 0xb48ead, 0xd08770]),
        shades(0xeceff4, 0x2e3440, 0x5e81ac, [0xbf616a, 0xebcb8b, 0xa3be8c, 0x5e81ac, 0xb48ead, 0xd08770]),
    ),
    scheme(
        "Tokyo Night",
        shades(0x1a1b26, 0xc0caf5, 0x7aa2f7, [0xf7768e, 0xe0af68, 0x9ece6a, 0x7aa2f7, 0xbb9af7, 0xff9e64]),
        shades(0xe1e2e7, 0x3760bf, 0x2e7de9, [0xf52a65, 0x8c6c3e, 0x587539, 0x2e7de9, 0x9854f1, 0xb15c00]),
    ),
];

// what a light version's text is darkened to where its own doesn't reach it, and its signal colours, which are read as
// dots, borders and short warnings rather than as running text (WCAG's AAA for text, and its least for graphics)
const TEXT_READS: f32 = 7.0;
const HUE_READS: f32 = 3.0;

impl Scheme {
    /// the scheme's colours, dark or light
    pub fn theme(&self, light: bool) -> Theme {
        let shades = if light { &self.light } else { &self.dark };

        let background = shades.background;

        /*
         * a light version keeps its own colours wherever they read. some don't: Everforest's text and green are pale
         * on purpose, and no yellow reads on a light background. those are darkened, hue kept, until they do. the
         * dark versions are drawn as they are
         */
        let (fg, accent) = if light {
            (readable(shades.foreground, background, TEXT_READS), readable(shades.accent, background, READS))
        } else {
            (shades.foreground, shades.accent)
        };

        let [red, yellow, green, blue, purple, orange] =
            if light { shades.hues.map(|hue| readable(hue, background, HUE_READS)) } else { shades.hues };

        /*
         * chips and cards stand out from the background as the wallpaper's do (see theme.rs). in the dark a step toward
         * the text, and lighter again when hovered. in the light nearly white, since a darker chip vanishes on the bar
         * over a dark wallpaper, and a step darker than the background when hovered
         */
        let (surface, surface_hi) = if light {
            (mix(background, Color::rgb(0xff, 0xff, 0xff), 0.65), mix(background, fg, 0.04))
        } else {
            (mix(background, fg, 0.08), mix(background, fg, 0.15))
        };

        let (glass, panel) = backgrounds(background, light);

        // the dark version's colours are the lighter ones, so they're the bright fills in both modes
        let [coral, sun, teal, sky, pink, tang] = self.dark.hues;

        Theme {
            glass,
            panel,
            surface: alpha(surface, 0.80),
            surface_hi: alpha(surface_hi, 0.90),
            border: alpha(fg, 0.10),
            fg,
            dim: alpha(fg, 0.62),
            faint: alpha(fg, 0.38),
            accent,
            accent_soft: alpha(accent, 0.22),
            on_accent: background,
            red,
            yellow,
            green,
            blue,
            purple,
            orange,
            line: fg,
            shade: fg,
            ink: INK,
            lead: pink,
            coral,
            sun,
            teal,
            sky,
            pink,
            tang,
        }
        .flat(light)
    }
}

pub fn named(name: &str) -> Option<&'static Scheme> {
    SCHEMES.iter().find(|scheme| scheme.name.eq_ignore_ascii_case(name))
}

// the scheme picked, None for the wallpaper's colours, and the mode
pub struct Chosen {
    pub scheme: Option<&'static Scheme>,
    pub light: bool,
}

fn state_file(name: &str) -> std::path::PathBuf {
    crate::cache::state_dir().join(name)
}

// a failed write only means it won't survive a restart
fn remember(name: &str, value: &str) {
    let file = state_file(name);

    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }

    let _ = std::fs::write(file, value);
}

impl Service for Chosen {
    fn new() -> Self {
        let read = |name: &str| std::fs::read_to_string(state_file(name)).unwrap_or_default();

        // a file of its own, so trying this branch doesn't lose the scheme picked in the other one. with none yet, Neo
        let scheme = std::fs::read_to_string(state_file("neo-scheme")).map_or(named("Neo"), |name| named(name.trim()));

        Self { scheme, light: read("mode").trim() == "light" }
    }

    // it only changes when one is picked
    fn listen() {}
}

pub fn chosen() -> Option<&'static Scheme> {
    Chosen::read().scheme
}

pub fn light() -> bool {
    Chosen::read().light
}

/// picks a scheme, or the wallpaper's colours for None, remembers it for the next start, and recolours other apps
pub fn choose(scheme: Option<&'static Scheme>) {
    {
        let mut chosen = Chosen::write();

        if chosen.scheme.map(|s| s.name) == scheme.map(|s| s.name) {
            return;
        }

        chosen.scheme = scheme;
    }

    remember("neo-scheme", scheme.map_or("", |scheme| scheme.name));

    crate::recolor::export();
}

/// switches between the dark and the light colours, remembers it for the next start, and recolours other apps
pub fn set_light(light: bool) {
    {
        let mut chosen = Chosen::write();

        if chosen.light == light {
            return;
        }

        chosen.light = light;
    }

    remember("mode", if light { "light" } else { "dark" });

    crate::recolor::export();
}

/// `amane ipc call scheme <name>`, `scheme wallpaper` for the wallpaper's colours, or `scheme` to list them
pub fn ipc(arguments: &[String]) -> String {
    let name = arguments.join(" ");

    if name.is_empty() {
        let names: Vec<&str> = SCHEMES.iter().map(|scheme| scheme.name).collect();

        return format!("wallpaper, {}", names.join(", "));
    }

    if name.eq_ignore_ascii_case("wallpaper") {
        choose(None);

        return String::from("scheme wallpaper");
    }

    match named(&name) {
        Some(scheme) => {
            choose(Some(scheme));

            format!("scheme {}", scheme.name)
        }
        None => format!("no scheme named {name}"),
    }
}

/// `amane ipc call mode light`, `mode dark`, `mode toggle`, or `mode` to ask which it is
pub fn mode_ipc(arguments: &[String]) -> String {
    match arguments.first().map(String::as_str) {
        Some("light") => set_light(true),
        Some("dark") => set_light(false),
        Some("toggle") => set_light(!light()),
        Some(other) => return format!("no mode named {other}: light, dark or toggle"),
        None => {}
    }

    String::from(if light() { "mode light" } else { "mode dark" })
}

#[cfg(test)]
mod tests {
    use super::{HUE_READS, READS, SCHEMES};
    use crate::theme::{Theme, contrast};

    fn opaque(theme: &Theme) -> amane::Color {
        amane::Color::rgb(theme.panel.red(), theme.panel.green(), theme.panel.blue())
    }

    #[test]
    fn every_scheme_reads() {
        for scheme in SCHEMES {
            for light in [false, true] {
                let theme = scheme.theme(light);

                let background = opaque(&theme);

                assert!(contrast(theme.fg, background) >= 7.0, "{} text {}", scheme.name, contrast(theme.fg, background));
                assert!(contrast(theme.accent, background) >= 4.5, "{} accent {}", scheme.name, contrast(theme.accent, background));
                assert!(contrast(theme.on_accent, theme.accent) >= 4.5, "{} on accent", scheme.name);
            }
        }
    }

    #[test]
    fn a_light_version_is_light_and_its_hues_show() {
        for scheme in SCHEMES {
            let theme = scheme.theme(true);
            let background = opaque(&theme);

            assert!(contrast(background, amane::Color::rgb(0, 0, 0)) > 12.0, "{} is dark", scheme.name);

            for hue in [theme.red, theme.yellow, theme.green, theme.blue, theme.purple, theme.orange] {
                assert!(contrast(hue, background) >= HUE_READS, "{} hue {}", scheme.name, contrast(hue, background));
            }

            // chips lighter than the background, as the wallpaper's light ones are, and a hovered one a step darker
            let lightness = |color: amane::Color| {
                crate::theme::to_hsl(amane::Color::rgb(color.red(), color.green(), color.blue())).2
            };

            assert!(lightness(theme.surface) > lightness(background), "{} chips aren't lighter", scheme.name);
            assert!(lightness(theme.surface_hi) < lightness(background), "{} hovered chips aren't darker", scheme.name);

            // a hovered chip is darker than the background, so its text only has to read, not read as well
            for (chip, least) in [(theme.surface, 7.0), (theme.surface_hi, READS)] {
                let chip = amane::Color::rgb(chip.red(), chip.green(), chip.blue());

                let reads = contrast(theme.fg, chip);

                assert!(reads >= least, "{} text on a chip {reads}", scheme.name);
            }
        }
    }

    // Latte's own colours read as they are, so the scheme looks like itself: only its yellow is darkened
    #[test]
    fn a_light_version_keeps_the_colours_that_read() {
        let theme = super::named("Catppuccin").expect("Catppuccin is listed").theme(true);

        let same = |color: amane::Color, value: u32| (color.red(), color.green(), color.blue()) == ((value >> 16) as u8, (value >> 8) as u8, value as u8);

        assert!(same(theme.fg, 0x4c4f69));
        assert!(same(theme.accent, 0x8839ef));
        assert!(same(theme.red, 0xd20f39));
        assert!(!same(theme.yellow, 0xdf8e1d));
    }

    #[test]
    fn names_are_unique_and_never_wallpaper() {
        for (index, scheme) in SCHEMES.iter().enumerate() {
            assert!(!scheme.name.eq_ignore_ascii_case("wallpaper"));
            assert!(SCHEMES[..index].iter().all(|other| !other.name.eq_ignore_ascii_case(scheme.name)));
        }
    }
}
