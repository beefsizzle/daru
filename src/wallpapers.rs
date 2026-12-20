use std::collections::HashMap;

use amane::{
    Center, Color, Column, Full, Key, Keyboard, Layer, LayerWindow, Margin, Monitor, Parent, Rectangle, Row, Service, SpaceBetween,
    Start, Vertical, Widget, Zone, children,
};

use crate::panels::{self, Which};
use crate::schemes;
use crate::theme::{self, Theme, alpha, mix};
use crate::ui::{Wheel, hover, label, set_hover};
use crate::wallpaper::Wallpaper;

/*
 * the wallpaper picker: a panel at the bottom of the screen with a carousel of the images, and under it the colour
 * schemes that can replace the wallpaper's colours (see schemes.rs). its tiles are made once with ImageMagick,
 * because decoding a few dozen 4K pngs every time the picker opens would stall the shell.
 */
pub struct Wallpapers {
    pub files: Vec<String>,
    // wallpaper -> its finished tile. checked once here, so drawing the carousel touches no files
    pub ready: HashMap<String, String>,
    pub selected: usize,
    pub scheme: usize, // the scheme chosen in the picker: 0 for the wallpaper's colours, then the mode's schemes in order
    pub focus: Focus,  // which row the keys move
    wheel: Wheel,      // moves the selection
    scheme_wheel: Wheel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Wallpapers,
    Schemes,
}

const THUMB_WIDTH: u32 = 480;
const THUMB_HEIGHT: u32 = 270;

fn directory() -> String {
    // ~/.config/amane-shell/wallpaper-dir overrides the default folder
    std::fs::read_to_string(crate::cache::config_dir().join("wallpaper-dir"))
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("{}/Pictures/Wallpapers", std::env::var("HOME").unwrap_or_default()))
}

// the copy's name includes the file's size and modification time, so replacing a wallpaper with new content under
// the same name makes new copies instead of serving the old ones for ever
fn cache(folder: &str, path: &str) -> String {
    let (size, modified) = std::fs::metadata(path)
        .ok()
        .map(|metadata| (metadata.len(), metadata.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |time| time.as_secs())))
        .unwrap_or((0, 0));

    let key = crate::cache::fnv(format!("{path}\0{size}\0{modified}").as_bytes());

    crate::cache::cache_dir().join(folder).join(format!("{key:x}.jpg")).to_string_lossy().into_owned()
}

fn thumbnail_path(path: &str) -> String {
    cache("thumbs", path)
}

// the carousel's portrait copy, cut from the middle of the picture at the biggest the carousel draws it
const TILE_WIDTH: u32 = 288;
const TILE_HEIGHT: u32 = 512;

fn tile_path(path: &str) -> String {
    cache("tiles", path)
}

/*
 * what the desktop actually draws. Amane only reads real png, jpeg and svg data, and a wallpaper can be a webp with
 * a .jpg name, or a 36 megapixel scan that takes seconds to decode and a lot of memory. so every wallpaper gets a
 * jpeg at the biggest screen's size, made once with ImageMagick
 */
const DISPLAY: &str = "2560x1440";
const DISPLAY_SIZE: (u32, u32) = (2560, 1440);

fn display_path(path: &str) -> String {
    cache("display", path)
}

/*
 * a copy counts as ready only when it is a whole jpeg: it ends with the end-of-image marker. a file that merely
 * exists could be half written (the shell was restarted mid-conversion, or something is converting it right now)
 */
fn complete_jpeg(path: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};

    let Ok(mut file) = std::fs::File::open(path) else { return false };

    let mut end = [0u8; 2];

    file.seek(SeekFrom::End(-2)).is_ok() && file.read_exact(&mut end).is_ok() && end == [0xFF, 0xD9]
}

pub fn display_if_ready(path: &str) -> Option<String> {
    let display = display_path(path);

    complete_jpeg(&display).then_some(display)
}

pub fn thumbnail_if_ready(path: &str) -> Option<String> {
    let thumbnail = thumbnail_path(path);

    complete_jpeg(&thumbnail).then_some(thumbnail)
}

fn tile_if_ready(path: &str) -> Option<String> {
    let tile = tile_path(path);

    complete_jpeg(&tile).then_some(tile)
}

// for a path inside a shell command: single quotes, and any single quote in it closed, escaped and reopened
pub fn quote(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\\''"))
}

/*
 * every run writes its own temporary file and renames it when whole, so two runs on one image can't corrupt each
 * other. but two runs on one image would be wasted work (the background thread and a wallpaper you just picked can
 * want the same file), so the second waits for the first. nothing is held while ImageMagick runs, so a wallpaper you
 * pick never queues behind the background conversions of other images
 */
static RUNNING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/*
 * a jpeg can be decoded straight at 1/8, 2/8 ... 7/8 of its size, which takes a fraction of the memory: a 6000 pixel
 * photo decoded whole takes hundreds of megabytes for a moment, only to be shrunk. ImageMagick's jpeg:size picks the
 * scale below the size asked for, not above, so the exact size of the smallest scale that still covers `fill` is
 * worked out here from the picture's own size. None for a jpeg that can't shrink (or anything else): decode it whole
 */
fn decode_size(width: u32, height: u32, rotated: bool, fill: (u32, u32)) -> Option<(u32, u32)> {
    // a picture stored on its side is turned after decoding, so its stored width becomes the height
    let (fill_width, fill_height) = if rotated { (fill.1, fill.0) } else { fill };

    if width == 0 || height == 0 {
        return None;
    }

    // the eighths needed to cover the fill on both sides
    let eighths = |side: u32, wanted: u32| (u64::from(wanted) * 8).div_ceil(u64::from(side));

    let scale = eighths(width, fill_width).max(eighths(height, fill_height)).max(1);

    if scale >= 8 {
        return None;
    }

    let at = |side: u32| (u64::from(side) * scale).div_ceil(8) as u32;

    Some((at(width), at(height)))
}

// "-define jpeg:size=WxH " for a jpeg that can be decoded smaller, read from its header without decoding it
fn decode_option(source: &str, fill: (u32, u32)) -> String {
    let header = amane::output(&format!("magick identify -ping -format '%m %w %h %[orientation]' {}[0]", quote(source)));

    let mut fields = header.split_whitespace();

    if fields.next() != Some("JPEG") {
        return String::new();
    }

    let mut number = || fields.next().and_then(|text| text.parse().ok()).unwrap_or(0);

    let (width, height) = (number(), number());

    // LeftTop, RightTop, RightBottom and LeftBottom are turned a quarter
    let rotated = matches!(header.split_whitespace().nth(3), Some("LeftTop" | "RightTop" | "RightBottom" | "LeftBottom"));

    decode_size(width, height, rotated, fill).map_or_else(String::new, |(w, h)| format!("-define jpeg:size={w}x{h} "))
}

/// runs ImageMagick from `source` to `target`, written under another name and renamed when it's whole.
/// slow, so never on the drawing thread. `fill` is the size the result is shrunk to cover, so a jpeg can be decoded
/// smaller to begin with (see `decode_size`)
fn convert(source: &str, target: &str, fill: (u32, u32), options: &str) -> bool {
    if complete_jpeg(target) {
        return true;
    }

    let mine = {
        let mut running = crate::sync::lock(&RUNNING);

        let free = !running.iter().any(|other| other == target);

        if free {
            running.push(target.to_string());
        }

        free
    };

    if !mine {
        // someone else is making it: wait for them (up to a minute, a 36 megapixel image takes a few seconds)
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_millis(100));

            if !crate::sync::lock(&RUNNING).iter().any(|other| other == target) {
                break;
            }
        }

        return complete_jpeg(target);
    }

    if let Some(folder) = std::path::Path::new(target).parent() {
        let _ = std::fs::create_dir_all(folder);
    }

    let partial = format!("{target}.{}.part", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));

    let decode = decode_option(source, fill);

    amane::output(&format!("nice -n 19 magick {decode}{}[0] -auto-orient {options} jpeg:{}", quote(source), quote(&partial)));

    let made = complete_jpeg(&partial) && std::fs::rename(&partial, target).is_ok();

    if !made {
        let _ = std::fs::remove_file(&partial);
    }

    crate::sync::lock(&RUNNING).retain(|other| other != target);

    made
}

// copies of wallpapers that were replaced or deleted (their names come from the file's size and time) would pile up.
// the wallpaper in use is kept too: it can live outside the folder (`amane ipc call wallpaper <path>`)
fn sweep_orphans() {
    let mut files = Wallpapers::read().files.clone();

    files.push(Wallpaper::read().path.clone());

    for folder in ["thumbs", "tiles", "display", "blurred"] {
        let expected: std::collections::HashSet<std::ffi::OsString> =
            files.iter().filter_map(|path| std::path::Path::new(&cache(folder, path)).file_name().map(std::ffi::OsStr::to_os_string)).collect();

        let Some(directory) = std::path::Path::new(&cache(folder, "")).parent().map(std::path::Path::to_path_buf) else { continue };
        let Ok(entries) = std::fs::read_dir(directory) else { continue };

        for entry in entries.flatten() {
            let path = entry.path();

            let is_copy = path.extension().is_some_and(|extension| extension == "jpg");

            if is_copy && !expected.contains(entry.file_name().as_os_str()) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

// conversions that were cut short by a restart leave `.part` files behind
fn sweep_partials() {
    for folder in ["thumbs", "tiles", "display", "blurred"] {
        let Some(directory) = std::path::Path::new(&cache(folder, "")).parent().map(std::path::Path::to_path_buf) else { continue };
        let Ok(entries) = std::fs::read_dir(directory) else { continue };

        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|extension| extension == "part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// makes the screen-sized copy if it doesn't exist yet
pub fn make_display(path: &str) -> Option<String> {
    // "^>" fills the size and only ever shrinks. flattened onto black, since a wallpaper has no use for transparency
    let options = format!("-background black -alpha remove -alpha off -resize '{DISPLAY}^>' -sampling-factor 4:4:4 -quality 94");

    let display = display_path(path);

    convert(path, &display, DISPLAY_SIZE, &options).then_some(display)
}

/*
 * the login screen's background (see recolor::login_screen), blurred like the lock screen, made from the screen-sized
 * copy and only for the wallpaper in use. a small copy blurred and enlarged again is as soft as a big blur over the
 * whole picture and far quicker, and enlarging a blur shows no pixels. none until the screen-sized copy exists
 */
pub fn make_blurred(path: &str) -> Option<String> {
    let display = display_if_ready(path)?;

    let blurred = cache("blurred", path);

    // decoded at twice the size it's blurred at, and enlarged only to 1280: the login screen scales a blur up seamlessly.
    // on one thread, since nothing waits for it
    convert(&display, &blurred, (960, 540), "-limit thread 1 -resize 480x -blur 0x8 -resize 1280x -quality 90").then_some(blurred)
}

fn make_thumbnail(path: &str) -> Option<String> {
    let options = format!("-thumbnail {THUMB_WIDTH}x{THUMB_HEIGHT}^ -gravity center -extent {THUMB_WIDTH}x{THUMB_HEIGHT} -quality 82");

    let thumbnail = thumbnail_path(path);

    // decoded at twice the thumbnail's size at least, so the last shrink is ImageMagick's own and stays sharp
    convert(path, &thumbnail, (THUMB_WIDTH * 2, THUMB_HEIGHT * 2), &options).then_some(thumbnail)
}

fn make_tile(path: &str) -> Option<String> {
    let options = format!("-thumbnail {TILE_WIDTH}x{TILE_HEIGHT}^ -gravity center -extent {TILE_WIDTH}x{TILE_HEIGHT} -quality 85");

    let tile = tile_path(path);

    convert(path, &tile, (TILE_WIDTH * 2, TILE_HEIGHT * 2), &options).then_some(tile)
}

fn list() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(directory())
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| matches!(extension.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
                })
                .map(|path| path.to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();

    files.sort_by_key(|path| path.to_lowercase());

    files
}

impl Service for Wallpapers {
    fn new() -> Self {
        let files = list();

        let ready = files.iter().filter_map(|path| Some((path.clone(), tile_if_ready(path)?))).collect();

        Self { files, ready, selected: 0, scheme: 0, focus: Focus::Wallpapers, wheel: Wheel::new(), scheme_wheel: Wheel::new() }
    }

    // tiles, thumbnails (whose colours theme.rs reads) and screen-sized copies are made in the background, one image
    // at a time, at low priority. the wallpaper showing now goes first
    fn listen() {
        sweep_partials();

        let current = Wallpaper::read().path.clone();

        let mut todo: Vec<String> = {
            let wallpapers = Self::read();

            wallpapers
                .files
                .iter()
                .filter(|path| !wallpapers.ready.contains_key(*path) || thumbnail_if_ready(path).is_none() || display_if_ready(path).is_none())
                .cloned()
                .collect()
        };

        // the wallpaper in use may come from somewhere else than the folder, and needs its copy all the same
        if !current.is_empty() && !todo.contains(&current) && display_if_ready(&current).is_none() && std::path::Path::new(&current).exists() {
            todo.push(current.clone());
        }

        todo.sort_by_key(|path| *path != current);

        for path in todo {
            make_thumbnail(&path);

            if let Some(tile) = make_tile(&path) {
                Self::write().ready.insert(path.clone(), tile);
            }

            let display = make_display(&path);

            // the wallpaper that was waiting for its copy can be drawn now
            if let Some(display) = display {
                crate::wallpaper::display_ready(&path, &display);
            }
        }

        sweep_orphans();
    }
}

impl Wallpapers {
    /// start on the wallpaper that's showing now and the colours in use
    pub fn select_current(&mut self) {
        let current = Wallpaper::read().path.clone();

        self.selected = self.files.iter().position(|path| *path == current).unwrap_or(0);

        self.scheme = scheme_in_use();

        self.focus = Focus::Wallpapers;
    }

    // scrolling a row makes it the one the keys move, or enter would apply what's selected in the other row
    fn scroll_schemes(&mut self, amount: f32) {
        let steps = self.scheme_wheel.steps(amount);

        if steps != 0 {
            self.focus = Focus::Schemes;
            self.step_scheme(steps as isize);
        }
    }

    // the schemes are a list with two ends, not a loop like the wallpapers
    fn step_scheme(&mut self, by: isize) {
        self.scheme = (self.scheme as isize).saturating_add(by).clamp(0, schemes::SCHEMES.len() as isize) as usize;
    }

    fn step_focused(&mut self, by: isize) {
        match self.focus {
            Focus::Wallpapers if by.abs() > self.files.len() as isize => self.selected = if by < 0 { 0 } else { self.files.len().saturating_sub(1) },
            Focus::Wallpapers => self.step(by),
            Focus::Schemes => self.step_scheme(by),
        }
    }

    /// the wheel moves one wallpaper per notch, down or right goes forward
    fn scroll(&mut self, amount: f32) {
        let steps = self.wheel.steps(amount);

        if steps != 0 {
            self.focus = Focus::Wallpapers;
            self.step(steps as isize);
        }
    }

    pub fn step(&mut self, by: isize) {
        if self.files.is_empty() {
            return;
        }

        let count = self.files.len() as isize;

        self.selected = (self.selected as isize + by).rem_euclid(count) as usize;
    }
}

// ---------------------------------------------------------------- view

// the selected wallpaper with this many on each side, each one out this much smaller. the selected one is as big as
// fits the screen's width, up to its tile's own size
const SIDE: isize = 5;
const SHRINK: f32 = 0.9;
const THUMB_GAP: f32 = 6.0;

// the ring around every wallpaper, in the theme's accent, full on the selected one
const RING: f32 = 4.0;

// the selected wallpaper's name, on a chip under the carousel
const NAME: (f32, f32) = (280.0, 24.0);
const NAME_GAP: f32 = 12.0;

// the colour schemes in the bar at the bottom, each drawn in its own colours
const SWATCH: (f32, f32) = (124.0, 30.0);
const SWATCH_GAP: f32 = 6.0;
const BAR_PAD: f32 = 8.0;

// the selected scheme's border, 2 wide, sits this far out from it
const FRAME: f32 = 5.0;

// the bar along the bottom of the wallpaper and the scheme in use
const IN_USE: f32 = 3.0;

// each half of the dark or light switch, at the end of the bar
const SWITCH: (f32, f32) = (48.0, 22.0);

fn pick(path: String) {
    crate::wallpaper::apply(&path);
}

// 0 is the wallpaper's own colours, then the schemes in order
fn pick_scheme(index: usize) {
    schemes::choose(index.checked_sub(1).and_then(|index| schemes::SCHEMES.get(index)));
}

// where the colours showing now are in the row: 0 for the wallpaper's
fn scheme_in_use() -> usize {
    schemes::chosen().and_then(|in_use| schemes::SCHEMES.iter().position(|scheme| scheme.name == in_use.name)).map_or(0, |index| index + 1)
}

fn on_key(key: Key) {
    let focus = Wallpapers::read().focus;

    match key {
        Key::Escape => panels::close(),
        Key::Up | Key::Character('k') => Wallpapers::write().focus = Focus::Wallpapers,
        Key::Down | Key::Character('j') => Wallpapers::write().focus = Focus::Schemes,
        Key::Tab => {
            let mut wallpapers = Wallpapers::write();

            wallpapers.focus = if focus == Focus::Wallpapers { Focus::Schemes } else { Focus::Wallpapers };
        }
        Key::Left | Key::Character('h') => Wallpapers::write().step_focused(-1),
        Key::Right | Key::Character('l') => Wallpapers::write().step_focused(1),
        Key::Character('m') => schemes::set_light(!schemes::light()),
        Key::Home => Wallpapers::write().step_focused(isize::MIN / 2),
        Key::End => Wallpapers::write().step_focused(isize::MAX / 2),
        Key::Enter | Key::Space => {
            let (path, scheme) = {
                let wallpapers = Wallpapers::read();

                (wallpapers.files.get(wallpapers.selected).cloned(), wallpapers.scheme)
            };

            match focus {
                Focus::Wallpapers => {
                    if let Some(path) = path {
                        pick(path);
                    }
                }
                Focus::Schemes => pick_scheme(scheme),
            }
        }
        _ => {}
    }
}

// how far the panel has faded in, for colours that don't come from its own theme
fn shown(t: &Theme) -> f32 {
    f32::from(t.fg.alpha()) / 255.0
}

// a colour at `amount` of its own opacity
fn faded(color: Color, amount: f32) -> Color {
    alpha(color, f32::from(color.alpha()) / 255.0 * amount)
}

/// draws a 2 wide border around the selected scheme: the accent while the keys move the schemes, faint otherwise
fn framed(t: &Theme, selected: bool, focused: bool, content: Rectangle, size: (f32, f32)) -> Rectangle {
    let color = if focused { t.tang } else { faded(alpha(t.fg, 0.28), shown(t)) };

    Rectangle::new()
        .width(size.0 + 2.0 * FRAME)
        .height(size.1 + 2.0 * FRAME)
        .radius(crate::theme::CARD_RADIUS)
        .border(if selected { crate::theme::LINE } else { 0.0 }, color)
        .align_child(Center, Center)
        .cursor(amane::Pointer)
        .child(content)
}

// a short text on a solid chip of the panel's colour, so it reads over any wallpaper or window
fn tag(t: &Theme, text: String, width: f32) -> Rectangle {
    let fill = faded(Color::rgb(t.panel.red(), t.panel.green(), t.panel.blue()), shown(t));

    let name = label(&text, 12.0, t.fg);

    // a text that can be cut off takes all the width there is and starts at its left, so only a long one gets to be
    let name = if text.chars().count() as f32 * 7.5 > width - 24.0 { name.elide() } else { name };

    Rectangle::new()
        .width(width)
        .height(NAME.1)
        .radius(theme::CARD_RADIUS)
        .fill(fill)
        .border(theme::LINE, t.line)
        .align_child(Center, Center)
        .child(Rectangle::new().width(width - 24.0).height(16.0).align_child(Center, Center).child(name))
}

fn strip(t: &Theme, wallpapers: &Wallpapers, current: &str, width: f32, middle: (f32, f32)) -> Rectangle {
    let area = Rectangle::new()
        .width(width)
        .height(middle.1 + 2.0 * RING)
        .align_child(Center, Center)
        .on_scroll(|scroll| Wallpapers::write().scroll(if scroll.y.abs() >= scroll.x.abs() { scroll.y } else { scroll.x }));

    let count = wallpapers.files.len() as isize;

    if count == 0 {
        return area.child(tag(t, format!("No wallpapers found in {}", directory()), 480.0));
    }

    // with few images, each of them once
    let left = SIDE.min((count - 1) / 2);
    let right = SIDE.min(count - 1 - left);

    let selected = wallpapers.selected as isize;
    let focused = wallpapers.focus == Focus::Wallpapers;

    let mut items: Vec<Box<dyn Widget>> = Vec::new();

    for offset in -left..=right {
        // wraps around, so the carousel never runs out
        let index = (selected + offset).rem_euclid(count) as usize;
        let distance = offset.unsigned_abs() as isize;

        let path = wallpapers.files[index].clone();

        let key = format!("wp{index}");
        let hot = hover(&key);

        // a plain tile until the thumbnail has been made
        let tile_size = size(middle, distance);
        let tile = Rectangle::new().width(tile_size.0).height(tile_size.1);

        let tile = match wallpapers.ready.get(&path) {
            Some(thumbnail) => tile.fill(amane::Image::cover(thumbnail)),
            None => tile.fill(t.surface_hi),
        };

        // the others are dimmed by a veil of the panel's colour rather than with `Rectangle::opacity`, which Amane
        // draws on a window-sized texture of its own
        let veil = if offset == 0 { 0.0 } else { (0.1 + 0.05 * distance as f32).min(0.5) * (1.0 - hot) };

        let marker = Rectangle::new().width(Parent).height(IN_USE).fill(if path == *current { t.tang } else { Color::TRANSPARENT });

        let tile = tile
            .align_child(Center, amane::End)
            .child(Rectangle::new().width(Parent).height(Parent).fill(alpha(t.panel, veil)).align_child(Center, amane::End).child(marker));

        // the selected one's ring is the accent while the keys move the wallpapers, the others' a fainter one
        let ring = match offset {
            0 if focused => t.sun,
            0 => t.teal,
            _ => mix(t.ink, t.pink, hot),
        };

        let target = path.clone();

        items.push(Box::new(
            Rectangle::new()
                .width(tile_size.0 + 2.0 * RING)
                .height(tile_size.1 + 2.0 * RING)
                .border(RING, ring)
                .align_child(Center, Center)
                .cursor(amane::Pointer)
                .child(tile)
                .on_hover(move |inside| set_hover(&key, inside))
                .on_click(move |_| {
                    {
                        let mut wallpapers = Wallpapers::write();

                        wallpapers.selected = index;
                        wallpapers.focus = Focus::Wallpapers;
                    }

                    pick(target.clone());
                }),
        ));
    }

    area.child(Row::new(items).gap(THUMB_GAP).align(Center))
}

// the selected wallpaper's size: the whole carousel fills `width`, unless that would draw the tile bigger than it is
fn middle(width: f32) -> (f32, f32) {
    let widths: f32 = 1.0 + 2.0 * (1..=SIDE).map(|distance| SHRINK.powi(distance as i32)).sum::<f32>();

    let spare = width - 2.0 * SIDE as f32 * THUMB_GAP - (2 * SIDE + 1) as f32 * 2.0 * RING;

    let tile_width = (spare / widths).floor().min(TILE_WIDTH as f32);

    (tile_width, (tile_width * TILE_HEIGHT as f32 / TILE_WIDTH as f32).round())
}

// a wallpaper's tile, `distance` places out from the selected one
fn size(middle: (f32, f32), distance: isize) -> (f32, f32) {
    let scale = SHRINK.powi(distance as i32);

    ((middle.0 * scale).floor(), (middle.1 * scale).floor())
}

// one scheme, drawn in its own colours: its name and its accent and signal colours
fn swatch(t: &Theme, index: usize, name: &str, colors: &Theme, in_use: bool, selected: bool, focused: bool) -> Rectangle {
    let key = format!("sc{index}");
    let hot = hover(&key);

    let amount = shown(t);

    let background = Color::rgb(colors.panel.red(), colors.panel.green(), colors.panel.blue());

    let dots: Vec<Box<dyn Widget>> = [colors.tang, colors.pink, colors.sun, colors.teal]
        .into_iter()
        .map(|color| Box::new(Rectangle::new().width(6.0).height(6.0).fill(faded(color, amount))) as Box<dyn Widget>)
        .collect();

    let content = Row::new(children![label(name, 11.5, faded(colors.fg, amount)), Row::new(dots).gap(3.0)])
        .justify(SpaceBetween)
        .align(Center)
        .width(SWATCH.0 - 20.0);

    let marker = Rectangle::new().width(SWATCH.0 - 24.0).height(IN_USE).fill(if in_use { faded(colors.accent, amount) } else { Color::TRANSPARENT });

    let chip = Rectangle::new()
        .width(SWATCH.0)
        .height(SWATCH.1)
        .radius(theme::RADIUS_SMALL)
        .fill(faded(background, amount))
        .border(crate::theme::LINE, faded(mix(colors.fg, colors.accent, hot), amount))
        .child(Column::new(children![
            Rectangle::new().width(SWATCH.0).height(SWATCH.1 - IN_USE - 5.0).align_child(Center, Center).child(content),
            // short of the round corners, and just inside the outline
            Rectangle::new().width(SWATCH.0).height(IN_USE).align_child(Center, Start).child(marker)
        ]));

    framed(t, selected, focused, chip, SWATCH).on_hover(move |inside| set_hover(&key, inside)).on_click(move |_| {
        {
            let mut wallpapers = Wallpapers::write();

            wallpapers.scheme = index;
            wallpapers.focus = Focus::Schemes;
        }

        pick_scheme(index);
    })
}

// the dark or light switch: the mode in use filled with the accent, the other a click (or `m`) away
fn mode_switch(t: &Theme) -> Row {
    let light = schemes::light();

    let half = |name: &'static str, to_light: bool| {
        let on = light == to_light;

        Rectangle::new()
            .width(SWITCH.0)
            .height(SWITCH.1)
            .radius(crate::theme::RADIUS_SMALL)
            .fill(if on { t.tang } else { t.surface })
            .border(crate::theme::LINE, t.line)
            .align_child(Center, Center)
            .cursor(amane::Pointer)
            .on_click(move |_| schemes::set_light(to_light))
            .child(label(name, 11.5, if on { t.ink } else { t.dim }))
    };

    Row::new(children![half("Dark", false), half("Light", true)])
}

/// the carousel of wallpapers, freestanding in the middle of the screen, with the selected one's name under it. it
/// takes the keys for the whole picker
pub fn carousel(monitor: &Monitor) -> LayerWindow {
    let wallpapers = Wallpapers::read();

    // reading the service above is what starts its thumbnail work at launch, so it stays. but a closed picker shouldn't
    // build its tiles (and look at their files) on every change
    let Some(t) = panels::look(Which::Wallpapers, monitor) else {
        return panels::hidden("amane-carousel");
    };

    let current = Wallpaper::read().path.clone();

    let width = monitor.width as f32 - 2.0 * panels::GAP as f32;
    let middle = middle(width);

    let count = wallpapers.files.len();

    let name = wallpapers
        .files
        .get(wallpapers.selected)
        .and_then(|path| path.rsplit('/').next())
        .map(|file| file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_string())
        .map(|name| format!("{name}   {} / {count}", wallpapers.selected + 1));

    let mut items: Vec<Box<dyn Widget>> = vec![Box::new(strip(&t, &wallpapers, &current, width, middle))];

    if let Some(name) = name {
        items.push(Box::new(Rectangle::new().width(width).height(NAME_GAP)));
        items.push(Box::new(Rectangle::new().width(width).height(NAME.1).align_child(Center, Center).child(tag(&t, name, NAME.0))));
    }

    // the window is see-through between the tiles, and has no blur of its own (the compositor blurs the panels by name)
    LayerWindow::new()
        .width(Full)
        .height(middle.1 + 2.0 * RING + NAME_GAP + NAME.1)
        .margin(Margin { top: 0, right: panels::GAP, bottom: 0, left: panels::GAP })
        .layer(Layer::Overlay)
        .space(Zone::Ignore)
        .namespace("amane-carousel")
        .keyboard(Keyboard::Exclusive)
        .on_key(on_key)
        .child(Column::new(items))
}

/// the bar at the bottom of the screen with the colour schemes and the dark or light switch
pub fn view(monitor: &Monitor) -> LayerWindow {
    let Some(t) = panels::look(Which::Wallpapers, monitor) else {
        return panels::hidden(panels::PANEL);
    };

    let wallpapers = Wallpapers::read();

    let light = schemes::light();

    let total = schemes::SCHEMES.len() + 1;
    let selected = wallpapers.scheme.min(total - 1);

    let in_use = scheme_in_use();
    let focused = wallpapers.focus == Focus::Schemes;

    let mut items: Vec<Box<dyn Widget>> = Vec::new();

    for index in 0..total {
        let (name, colors) = match index.checked_sub(1).and_then(|index| schemes::SCHEMES.get(index)) {
            Some(scheme) => (scheme.name, scheme.theme(light)),
            None => ("Wallpaper", theme::from_wallpaper(light)),
        };

        items.push(Box::new(swatch(&t, index, name, &colors, index == in_use, index == selected, focused)));
    }

    let swatches = Row::new(items).gap(SWATCH_GAP).align(Center);

    let width = total as f32 * (SWATCH.0 + 2.0 * FRAME) + (total - 1) as f32 * SWATCH_GAP + 12.0 + 2.0 * SWITCH.0;
    let height = SWATCH.1 + 2.0 * FRAME;

    let content = Row::new(children![swatches, mode_switch(&t)]).gap(12.0).align(Center).height(height);

    LayerWindow::new()
        .width(width + 2.0 * BAR_PAD + theme::PANEL_SHADOW)
        .height(height + 2.0 * BAR_PAD + theme::PANEL_SHADOW)
        .anchor_vertical(Vertical::Bottom)
        .margin(Margin { top: 0, right: 0, bottom: panels::GAP, left: 0 })
        .layer(Layer::Overlay)
        .space(Zone::Ignore)
        .namespace(panels::PANEL)
        .child(
            panels::body(&t)
                .padding(BAR_PAD)
                .with(|bar| {
                    bar.align_child(Start, Center)
                        .on_scroll(|scroll| Wallpapers::write().scroll_schemes(if scroll.y.abs() >= scroll.x.abs() { scroll.y } else { scroll.x }))
                })
                .child(content),
        )
}

#[cfg(test)]
mod tests {
    use super::{Focus, Wallpapers, decode_size};
    use crate::ui::Wheel;

    fn picker(focus: Focus) -> Wallpapers {
        Wallpapers {
            files: vec![String::from("a.png"), String::from("b.png")],
            ready: std::collections::HashMap::new(),
            selected: 0,
            scheme: 0,
            focus,
            wheel: Wheel::new(),
            scheme_wheel: Wheel::new(),
        }
    }

    #[test]
    fn scrolling_a_row_makes_it_the_one_enter_applies() {
        let mut wallpapers = picker(Focus::Wallpapers);

        wallpapers.scroll_schemes(1.0);

        assert!(wallpapers.focus == Focus::Schemes);
        assert_eq!(wallpapers.scheme, 1);

        wallpapers.scroll(1.0);

        assert!(wallpapers.focus == Focus::Wallpapers);
        assert_eq!(wallpapers.selected, 1);
    }

    #[test]
    fn a_scroll_too_small_for_a_notch_leaves_the_row_alone() {
        let mut wallpapers = picker(Focus::Wallpapers);

        wallpapers.scroll_schemes(0.4);

        assert!(wallpapers.focus == Focus::Wallpapers);
    }

    // the size ImageMagick decodes at when asked for `size`: the eighth below it, as jpeg:size does
    fn decoded(width: u32, height: u32, size: (u32, u32)) -> (u32, u32) {
        let eighths = (size.0 * 8 / width).min(size.1 * 8 / height);

        ((width * eighths).div_ceil(8), (height * eighths).div_ceil(8))
    }

    #[test]
    fn a_4k_picture_is_decoded_at_six_eighths_to_cover_1440p() {
        let size = decode_size(3840, 2160, false, (2560, 1440)).unwrap();

        assert_eq!(size, (2880, 1620));
        assert_eq!(decoded(3840, 2160, size), (2880, 1620));
    }

    #[test]
    fn the_decoded_picture_always_covers_the_fill() {
        for (width, height) in [(3840, 2160), (6016, 6016), (6067, 3467), (5120, 2880), (6000, 3375), (2561, 1441), (7000, 1500)] {
            for fill in [(2560, 1440), (960, 540)] {
                if let Some(size) = decode_size(width, height, false, fill) {
                    let (w, h) = decoded(width, height, size);

                    assert!(w >= fill.0 && h >= fill.1, "{width}x{height} for {fill:?} decoded at {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn a_picture_stored_on_its_side_covers_the_turned_fill() {
        // a portrait photo stored 4000 wide, shown 3000 wide and 4000 high
        let size = decode_size(4000, 3000, true, (2560, 1440)).unwrap();
        let (w, h) = decoded(4000, 3000, size);

        assert!(h >= 2560 && w >= 1440, "{w}x{h}");
    }

    #[test]
    fn a_picture_too_small_to_shrink_is_decoded_whole() {
        assert_eq!(decode_size(2560, 1440, false, (2560, 1440)), None);
        assert_eq!(decode_size(1920, 1080, false, (2560, 1440)), None);
        assert_eq!(decode_size(0, 0, false, (2560, 1440)), None);
    }
}
