use std::sync::Mutex;

use amane::Color;

/*
 * the bright fills for the wallpaper's own colours: the hues the picture has, each repainted as vivid as the Neo
 * scheme's, so a chip reads the same over every wallpaper and only its hue changes.
 *
 * there are five to find, and most pictures don't have five hues. the missing ones are the complements of those it has,
 * then the ones a quarter of the wheel away (with the two before, a tetrad), then whatever falls in the widest gap. a
 * picture without any colour has nothing to go by and gets Neo's own.
 *
 * all of it is in OKLCH, where a hue keeps looking like itself and two colours of one lightness look equally light. in
 * HSL, which the rest of the theme is fine with, a blue and a yellow of one lightness are nothing alike
 */

/// the warning red: in every set, as a low battery or an urgent notification has to look the same over any picture
pub const CORAL: Color = Color::rgb(0xf0, 0x61, 0x4f);

// Neo's sun, teal, sky, pink and tang, the order the five are in
const NEO: [Color; 5] = [
    Color::rgb(0xf9, 0xbc, 0x3c),
    Color::rgb(0x4f, 0xb3, 0x9b),
    Color::rgb(0x8f, 0xb2, 0xee),
    Color::rgb(0xf4, 0x8f, 0xb8),
    Color::rgb(0xf0, 0x74, 0x3a),
];

// less colour than this is a grey, whose hue is only noise
const GREY: f32 = 0.03;

// hues closer than this look like one colour on two chips. the picture's own may be a bit closer than the added ones
const OWN_APART: f32 = 28.0;
const ADDED_APART: f32 = 40.0;

/// the five, and which of them is the picture's own strongest colour, for the clock: the biggest chip there is
#[derive(Clone, Copy)]
pub struct Paints {
    pub five: [Color; 5], // sun, teal, sky, pink and tang
    pub lead: Color,
}

/// the fills out of the wallpaper's colours, the most common first
pub fn paints(colors: &[Color]) -> Paints {
    // the theme is made on every draw and the wallpaper changes a few times a day, so the last answer is kept
    static LAST: Mutex<Option<(Vec<Color>, Paints)>> = Mutex::new(None);

    let mut last = crate::sync::lock(&LAST);

    if let Some((from, paints)) = last.as_ref()
        && from == colors
    {
        return *paints;
    }

    let paints = mixed(colors);

    *last = Some((colors.to_vec(), paints));

    paints
}

fn mixed(colors: &[Color]) -> Paints {
    let own = own_hues(colors);

    let Some(&strongest) = own.first() else {
        return Paints { five: NEO, lead: NEO[3] };
    };

    Paints { five: in_order(filled_up(own)).map(vivid), lead: vivid(strongest) }
}

// the distinct hues the picture has, the most striking first: strong colours before weak ones, and of two as strong the
// more common one
fn own_hues(colors: &[Color]) -> Vec<f32> {
    let mut found: Vec<(f32, f32)> = colors
        .iter()
        .enumerate()
        .map(|(rank, &color)| (rank, to_oklch(color)))
        .filter(|(_, (_, chroma, _))| *chroma >= GREY)
        .map(|(rank, (_, chroma, hue))| (chroma * (1.0 - 0.5 * rank as f32 / colors.len() as f32), hue))
        .collect();

    found.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut hues = Vec::new();

    for (_, hue) in found {
        if hues.len() < NEO.len() && clear(&hues, hue, OWN_APART) {
            hues.push(hue);
        }
    }

    hues
}

fn filled_up(mut hues: Vec<f32>) -> [f32; 5] {
    let own = hues.clone();

    for turn in [180.0, 90.0, 270.0] {
        for hue in &own {
            let added = (hue + turn).rem_euclid(360.0);

            if hues.len() < NEO.len() && clear(&hues, added, ADDED_APART) {
                hues.push(added);
            }
        }
    }

    while hues.len() < NEO.len() {
        hues.push(widest_gap(&hues));
    }

    [hues[0], hues[1], hues[2], hues[3], hues[4]]
}

fn clear(hues: &[f32], hue: f32, least: f32) -> bool {
    hues.iter().all(|other| apart(*other, hue) >= least)
}

// how far two hues are from each other the short way around the wheel
fn apart(a: f32, b: f32) -> f32 {
    let turn = (a - b).rem_euclid(360.0);

    turn.min(360.0 - turn)
}

// the hue in the middle of the widest stretch of the wheel without one
fn widest_gap(hues: &[f32]) -> f32 {
    let mut sorted = hues.to_vec();

    sorted.sort_by(f32::total_cmp);

    let (start, width) = (0..sorted.len())
        .map(|index| {
            let next = if index + 1 < sorted.len() { sorted[index + 1] } else { sorted[0] + 360.0 };

            (sorted[index], next - sorted[index])
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0.0, 360.0));

    (start + width / 2.0).rem_euclid(360.0)
}

// each hue in the place of the Neo colour it's nearest to, taken over all five together. the green one is what a meter
// is drawn in while all is well and the yellow one when it's getting full, so they shouldn't come out swapped
fn in_order(hues: [f32; 5]) -> [f32; 5] {
    fn arrange(hues: &mut [f32; 5], from: usize, places: &[f32; 5], best: &mut ([f32; 5], f32)) {
        if from == hues.len() {
            // squared, so one colour far off its place counts for more than a few a little off
            let off = hues.iter().zip(places).map(|(hue, place)| apart(*hue, *place).powi(2)).sum();

            if off < best.1 {
                *best = (*hues, off);
            }

            return;
        }

        for other in from..hues.len() {
            hues.swap(from, other);
            arrange(hues, from + 1, places, best);
            hues.swap(from, other);
        }
    }

    let places = NEO.map(|color| to_oklch(color).2);
    let mut best = (hues, f32::INFINITY);

    arrange(&mut { hues }, 0, &places, &mut best);

    best.0
}

// the hue as a poster paint. a yellow is only a yellow when it's light, so it's lighter than the rest, and where a
// screen can't show a hue that strong it's as strong as it gets
fn vivid(hue: f32) -> Color {
    let lightness = 0.74 + 0.09 * (1.0 - apart(hue, 95.0) / 60.0).max(0.0);

    let mut chroma = 0.16;

    loop {
        let channels = from_oklch(lightness, chroma, hue);

        if chroma <= 0.0 || channels.iter().all(|channel| (0.0..=1.0).contains(channel)) {
            let [r, g, b] = channels.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);

            return Color::rgb(r, g, b);
        }

        chroma -= 0.004;
    }
}

// lightness 0..1, chroma 0 to about 0.3, and the hue in degrees (Björn Ottosson's OKLab, as polar coordinates)
fn to_oklch(color: Color) -> (f32, f32, f32) {
    let [r, g, b] = [color.red(), color.green(), color.blue()].map(|channel| {
        let value = f32::from(channel) / 255.0;

        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    });

    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();

    let lightness = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;

    (lightness, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0))
}

// red, green and blue, outside 0..1 for a colour the screen can't show
fn from_oklch(lightness: f32, chroma: f32, hue: f32) -> [f32; 3] {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cos, chroma * sin);

    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);

    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
    .map(|value| if value <= 0.003_130_8 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 })
}

#[cfg(test)]
mod tests {
    use super::{ADDED_APART, Color, NEO, OWN_APART, apart, from_oklch, mixed, own_hues, to_oklch, vivid};
    use crate::theme::{INK, contrast};

    // a dark desert, a blue night with a bit of orange, one magenta, and a picture with many colours
    const PICTURES: [&[Color]; 4] = [
        &[Color::rgb(0x2a, 0x1a, 0x10), Color::rgb(0xe0, 0x90, 0x40), Color::rgb(0xf0, 0xd0, 0xa0)],
        &[Color::rgb(0x10, 0x18, 0x30), Color::rgb(0x30, 0x48, 0x80), Color::rgb(0xd0, 0x80, 0x40)],
        &[Color::rgb(0xff, 0x00, 0xc0)],
        &[Color::rgb(0xd0, 0x30, 0x30), Color::rgb(0x30, 0xc0, 0x40), Color::rgb(0x30, 0x50, 0xd0), Color::rgb(0xe0, 0xd0, 0x30), Color::rgb(0xa0, 0x30, 0xc0)],
    ];

    #[test]
    fn oklch_round_trips() {
        for color in NEO {
            let (lightness, chroma, hue) = to_oklch(color);

            let back = from_oklch(lightness, chroma, hue).map(|channel| (channel * 255.0).round());

            for (a, b) in [color.red(), color.green(), color.blue()].into_iter().zip(back) {
                assert!((f32::from(a) - b).abs() <= 1.0, "{color:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn five_different_paints_from_every_picture() {
        for picture in PICTURES {
            let hues = mixed(picture).five.map(|paint| to_oklch(paint).2);

            for (index, hue) in hues.iter().enumerate() {
                for other in &hues[index + 1..] {
                    // a degree or two goes in the rounding to whole channels
                    assert!(apart(*hue, *other) >= OWN_APART - 3.0, "{hues:?}");
                }
            }
        }
    }

    #[test]
    fn the_pictures_own_hues_are_among_them() {
        for picture in PICTURES {
            let paints = mixed(picture).five.map(|paint| to_oklch(paint).2);

            for hue in own_hues(picture) {
                assert!(paints.iter().any(|paint| apart(*paint, hue) < 3.0), "{hue} isn't in {paints:?}");
            }
        }
    }

    #[test]
    fn the_lead_is_one_of_the_five() {
        for picture in PICTURES {
            let paints = mixed(picture);

            assert!(paints.five.contains(&paints.lead));
        }
    }

    #[test]
    fn one_hue_brings_its_complement() {
        let hue = to_oklch(PICTURES[2][0]).2;

        assert!(mixed(PICTURES[2]).five.iter().any(|paint| apart(to_oklch(*paint).2, hue + 180.0) < 3.0));
        assert!(ADDED_APART <= 72.0, "five hues can't be further apart than that");
    }

    #[test]
    fn ink_reads_on_every_paint() {
        for hue in 0..360 {
            let paint = vivid(hue as f32);

            assert!(contrast(INK, paint) >= 7.0, "{hue}: {}", contrast(INK, paint));
        }
    }

    #[test]
    fn a_grey_picture_gets_neos_paints() {
        assert_eq!(mixed(&[Color::rgb(0x20, 0x20, 0x20), Color::rgb(0x99, 0x99, 0x9a)]).five, NEO);
        assert_eq!(mixed(&[]).five, NEO);
    }

    #[test]
    fn neos_own_paints_keep_their_places() {
        let hues = mixed(&[NEO[3], NEO[1], NEO[4], NEO[0], NEO[2]]).five.map(|paint| to_oklch(paint).2);

        for (hue, neo) in hues.iter().zip(NEO) {
            assert!(apart(*hue, to_oklch(neo).2) < 3.0, "{hues:?}");
        }
    }
}
