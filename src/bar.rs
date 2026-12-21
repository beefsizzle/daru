use amane::{
    Center, End, Full, Layer, LayerWindow, Monitor, Parent, Rectangle, Row, Service, Start,
    Vertical, Widget, Workspaces, Zone, Audio, Battery, Cpu, Link, Memory, Network, Notifications, children,
    Padding,
};

use crate::clock::Clock;
use crate::panels::{self, Which};
use crate::screensaver::ScreenSaver;
use crate::weather::{Weather, describe};
use crate::theme::{Theme, alpha, theme};
use crate::ui::{bold, chip, icon, label};
use crate::volume::Level;

// there's no bar to see, only its pills floating over the wallpaper: as far from the screen's edge as from the windows
// below, which Umbriel keeps its gap of 8 from what's reserved here
const TOP: f32 = 8.0;
pub const HEIGHT: f32 = TOP + crate::ui::CHIP + crate::theme::CHIP_SHADOW;

// the sizes the chips on the right are laid out with. `right_edge` adds them up to find where a dropdown goes
const PADDING: f32 = 8.0;
const GAP: f32 = 6.0;
const SQUARE: f32 = 34.0;
const STAT: f32 = 62.0;
const BELL_WITH_COUNT: f32 = 52.0;

pub fn view(monitor: &Monitor) -> LayerWindow {
    panels::note_monitor(monitor);

    let _scope = crate::ui::Scope::enter(&monitor.name);

    let t = theme();
    let name = monitor.name.clone();

    // every chip in a colour of its own, the ones that only list things (workspaces, apps, tray icons) in plain paper
    let on = |fill: amane::Color| t.tinted(fill);

    let mut left: Vec<Box<dyn Widget>> = children![launcher(&on(t.sun), &name), workspaces(&t, monitor)];

    if let Some(layout) = layout(&on(t.tang), &name) {
        left.push(Box::new(layout));
    }

    left.push(Box::new(crate::shelf::view(&t, &name)));

    let left = Row::new(left)
    .gap(LEFT_GAP)
    .align(Center);

    // a Row places its children at the top, so the clock gets the same vertical centering as the sides
    let middle = Rectangle::new().width(clock_width()).height(Parent).align_child(Center, Center).child(clock(&on(t.lead), &name));

    let mut chips: Vec<Box<dyn Widget>> = children![
        tray(&t, &name),
        cpu(&on(t.sky), &name),
        memory(&on(t.sun), &name),
        audio(&on(t.teal), &name),
        bluetooth(&on(t.sky), &name),
        clipboard(&on(t.pink), &name),
        network(&on(t.teal), &name),
        bell(&on(t.sun), &name),
    ];

    if let Some(battery) = battery(&on(t.pink), &name) {
        chips.push(Box::new(battery));
    }

    chips.push(Box::new(power(&on(t.coral), &name)));

    let right = Row::new(chips).gap(GAP).align(Center);

    let zones = Row::new(children![
        Rectangle::new()
            .width(Parent)
            .height(Parent)
            .padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: LEFT_PADDING })
            .align_child(Start, Center)
            .child(left),
        middle,
        Rectangle::new()
            .width(Parent)
            .height(Parent)
            .padding(Padding { top: 0.0, right: PADDING, bottom: 0.0, left: 0.0 })
            .align_child(End, Center)
            .child(right),
    ])
    .width(Parent)
    .height(Parent);

    LayerWindow::new()
        .width(Full)
        .height(HEIGHT)
        .anchor_vertical(Vertical::Top)
        .layer(Layer::Top)
        .space(Zone::Reserve)
        .namespace(crate::panels::BAR)
        .child(Rectangle::new().width(Parent).height(Parent).padding(Padding { top: TOP, right: 0.0, bottom: 0.0, left: 0.0 }).child(zones))
}

// the distro's logo, named by LOGO= in /etc/os-release (CachyOS puts it straight in the icons folder, most others, like
// NixOS's nix-snowflake, in an icon theme). looked up once, the bar is drawn far more often than the distro changes
fn distro_logo() -> Option<&'static str> {
    static LOGO: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

    LOGO.get_or_init(|| {
        let release = std::fs::read_to_string("/etc/os-release").ok()?;

        let name = release.lines().find_map(|line| line.strip_prefix("LOGO="))?.trim_matches('"').to_string();

        crate::icons::data_dirs()
            .iter()
            .flat_map(|dir| ["svg", "png"].map(|extension| format!("{dir}/icons/{name}.{extension}")))
            .find(|path| std::path::Path::new(path).exists())
            .or_else(|| crate::icons::resolve(&name))
    })
    .as_deref()
}

fn launcher(t: &Theme, name: &str) -> Rectangle {
    let logo = match distro_logo() {
        Some(path) => Rectangle::new().width(18.0).height(18.0).fill(crate::ui::app_icon(path)),
        // a distro without one gets Tux
        None => Rectangle::new().width(18.0).height(18.0).align_child(Center, Center).child(icon("\u{f17c}", 14.0, t.fg)),
    };

    chip("launcher", t, SQUARE, logo).on_click(toggle_on(name, Which::Dashboard))
}

// the left zone's padding and the gap between its chips, which `shelf_left` adds up like `view` lays them out
const LEFT_PADDING: f32 = 8.0;
const LEFT_GAP: f32 = 10.0;

fn workspaces_width(count: usize) -> f32 {
    22.0 + count as f32 * 16.0 + 12.0
}

/// distance from the screen's left edge to the shelf, so an app's menu can line up under its button
pub fn shelf_left(output: &str) -> f32 {
    let workspaces = Workspaces::read().list().iter().filter(|workspace| workspace.output() == Some(output)).count();

    let layout = if crate::layouts::Layouts::read().on(output).is_some() { SQUARE + LEFT_GAP } else { 0.0 };

    LEFT_PADDING + SQUARE + LEFT_GAP + workspaces_width(workspaces) + LEFT_GAP + layout
}

fn workspaces(t: &Theme, monitor: &Monitor) -> Rectangle {
    let workspaces = Workspaces::read();

    let mut dots: Vec<Box<dyn Widget>> = Vec::new();

    for workspace in workspaces.list() {
        if workspace.output() != Some(monitor.name.as_str()) {
            continue;
        }

        let focused = workspace.focused() || workspace.active();
        let occupied = workspace.windows() > 0;

        let (width, fill) = if focused {
            (22.0, t.tang)
        } else if occupied {
            (10.0, t.teal)
        } else {
            (10.0, alpha(t.fg, 0.0))
        };

        let id = workspace.id();

        dots.push(Box::new(
            Rectangle::new()
                .width(width)
                .height(10.0)
                .radius(5.0)
                .fill(fill)
                .border(crate::theme::LINE, t.line)
                .cursor(amane::Pointer)
                .on_click(move |_| Workspaces::focus(id)),
        ));
    }

    let width = workspaces_width(dots.len());

    chip("workspaces", t, width, Row::new(dots).gap(6.0).align(Center))
}

/*
 * on Umbriel, the layout of the workspace on screen, as a picture: a click moves it to the next one and a right click
 * back (see layouts.rs). nothing on another compositor, which has no such switch
 */
fn layout(t: &Theme, name: &str) -> Option<Rectangle> {
    let layout = crate::layouts::Layouts::read().on(name)?.to_string();

    let output = name.to_string();

    Some(
        chip("layout", t, SQUARE, icon(crate::layouts::glyph(&layout), 14.0, t.dim))
            .on_click(move |button| crate::layouts::cycle(&output, if matches!(button, amane::Button::Right) { -1 } else { 1 })),
    )
}

// the clock pill: time and date, the weather on its right once there is some, and the coffee cup last
const CLOCK_WIDTH: f32 = 150.0;
const WEATHER_WIDTH: f32 = 76.0;
const COFFEE_WIDTH: f32 = 30.0;

fn clock_width() -> f32 {
    let weather = if Weather::read().ready { WEATHER_WIDTH } else { 0.0 };

    CLOCK_WIDTH + weather + COFFEE_WIDTH
}

fn clock(t: &Theme, name: &str) -> Rectangle {
    let clock = Clock::read();
    let weather = Weather::read();

    let mut parts: Vec<Box<dyn Widget>> = vec![Box::new(bold(&clock.time, 13.0, t.fg)), Box::new(label(&clock.date, 12.0, t.dim))];

    if weather.ready {
        let (glyph, _) = describe(weather.code, weather.day);

        parts.push(Box::new(Rectangle::new().width(2.0).height(14.0).fill(t.line)));
        parts.push(Box::new(icon(glyph, 14.0, t.accent)));
        parts.push(Box::new(label(crate::weather::degrees(weather.temp), 12.0, t.fg)));
    }

    parts.push(Box::new(coffee(t)));

    chip("clock", t, clock_width(), Row::new(parts).gap(10.0).align(Center)).on_click(toggle_on(name, Which::Calendar))
}

// keeps the session from locking and the screens on while it's full, see screensaver.rs. a click on it doesn't open the calendar
fn coffee(t: &Theme) -> Rectangle {
    let (glyph, color) = if ScreenSaver::read().awake() { ("\u{f0176}", t.accent) } else { ("\u{f06ca}", t.dim) };

    Rectangle::new()
        .width(COFFEE_WIDTH - 10.0)
        .height(22.0)
        .align_child(Center, Center)
        .cursor(amane::Pointer)
        .on_click(|_| ScreenSaver::toggle_awake())
        .child(icon(glyph, 14.0, color))
}

fn tray(t: &Theme, name: &str) -> Rectangle {
    let tray = amane::Tray::read();

    let mut icons: Vec<Box<dyn Widget>> = Vec::new();

    for item in crate::tray::shown(&tray) {
        let id = item.id();

        let picture = match item.icon_path() {
            Some(path) => Rectangle::new().width(16.0).height(16.0).fill(amane::Image::contain(crate::tray::picture(path, t.fg))),
            None => Rectangle::new().width(16.0).height(16.0).radius(0.0).fill(t.faint),
        };

        icons.push(Box::new(
            Rectangle::new()
                .width(22.0)
                .height(22.0)
                .align_child(Center, Center)
                .cursor(amane::Pointer)
                .on_click({
                    let monitor = name.to_string();

                    move |button| crate::tray::click(id, button, &monitor)
                })
                .child(picture),
        ));
    }

    // an empty tray takes no room
    if icons.is_empty() {
        return Rectangle::new().width(0.0).height(1.0);
    }

    let width = icons.len() as f32 * 22.0 + (icons.len() as f32 - 1.0) * 4.0 + 18.0;

    chip("tray", t, width, Row::new(icons).gap(4.0).align(Center))
}

fn cpu(t: &Theme, name: &str) -> Rectangle {
    let cpu = Cpu::read();

    chip(
        "cpu",
        t,
        STAT,
        Row::new(children![icon("\u{f4bc}", 13.0, t.accent), label(format!("{}%", cpu.percent()), 12.0, t.fg)])
            .gap(6.0)
            .align(Center),
    )
    .on_click(toggle_on(name, Which::System))
}

fn memory(t: &Theme, name: &str) -> Rectangle {
    let memory = Memory::read();

    chip(
        "memory",
        t,
        STAT,
        Row::new(children![icon("\u{f035b}", 13.0, t.accent), label(format!("{}%", memory.percent()), 12.0, t.fg)])
            .gap(6.0)
            .align(Center),
    )
    .on_click(toggle_on(name, Which::System))
}

fn audio(t: &Theme, name: &str) -> Rectangle {
    let audio = Audio::read();

    let glyph = if Level::Output.muted(audio.muted()) { "\u{f026}" } else { "\u{f028}" };

    chip(
        "audio",
        t,
        STAT,
        Row::new(children![icon(glyph, 13.0, t.accent), label(format!("{}%", Level::Output.percent(audio.volume(), audio.muted())), 12.0, t.fg)])
            .gap(6.0)
            .align(Center),
    )
    .on_click(toggle_on(name, Which::Audio))
    // up (negative) raises it, five percent a notch however many small events the notch is made of
    .on_scroll(|scroll| crate::volume::scroll_output(crate::ui::wheel_steps(-scroll.y)))
}

// a plain icon: showing whether something is connected would keep Bluetooth polled all the time (see btstate.rs)
fn bluetooth(t: &Theme, name: &str) -> Rectangle {
    chip("bluetooth", t, SQUARE, icon("\u{f293}", 13.0, t.dim)).on_click(toggle_on(name, Which::Bluetooth))
}

fn clipboard(t: &Theme, name: &str) -> Rectangle {
    chip("clipboard", t, SQUARE, icon("\u{f0ea}", 13.0, t.dim)).on_click(toggle_on(name, Which::Clipboard))
}

fn network(t: &Theme, name: &str) -> Rectangle {
    let network = Network::read();

    // on Wi-Fi the bars follow the signal, with a warning mark while the network doesn't reach the internet, and an
    // empty outline means a network is being joined
    let (glyph, color) = match network.link() {
        Link::Wifi => (crate::wifi::glyph(network.strength(), network.internet()), if network.internet() { t.accent } else { t.dim }),
        Link::Offline if network.connecting() => ("\u{f092f}", t.dim),
        Link::Offline if !network.wifi_enabled() => ("\u{f092e}", t.faint),
        Link::Offline => ("\u{f05aa}", t.faint),
        _ => ("\u{f0200}", if network.internet() { t.accent } else { t.dim }),
    };

    chip("network", t, SQUARE, icon(glyph, 14.0, color))
        .on_click(toggle_on(name, Which::Network))
}

fn bell(t: &Theme, name: &str) -> Rectangle {
    let count = Notifications::read().list().len();

    chip(
        "bell",
        t,
        bell_width(count),
        Row::new(children![
            icon("\u{f0f3}", 13.0, if count > 0 { t.accent } else { t.dim }),
            label(if count > 0 { count.to_string() } else { String::new() }, 12.0, t.fg),
        ])
        .gap(6.0)
        .align(Center),
    )
    .on_click(toggle_on(name, Which::Notifications))
}

// the charge left, on a computer with a battery. a desktop has none, and no room is left for one. a click opens its
// dropdown (batpanel.rs)
fn battery(t: &Theme, name: &str) -> Option<Rectangle> {
    let battery = Battery::read();

    if !battery.present() {
        return None;
    }

    let (percent, charging, full) = (battery.percent(), battery.charging(), battery.full());

    let low = percent <= crate::battery::LOW && !charging && !full;

    // a low one turns red as a whole, red text on a bright chip doesn't read
    let t = &if low { t.tinted(t.coral) } else { *t };
    let (glyph_color, text_color) = (t.accent, t.fg);

    Some(chip(
        "battery",
        t,
        STAT,
        Row::new(children![icon(crate::battery::glyph(percent, charging, full), 13.0, glyph_color), label(format!("{percent}%"), 12.0, text_color)])
            .gap(6.0)
            .align(Center),
    )
    .on_click(toggle_on(name, Which::Battery)))
}

fn power(t: &Theme, name: &str) -> Rectangle {
    chip("power", t, SQUARE, icon("\u{f011}", 13.0, t.fg)).on_click(toggle_on(name, Which::Power))
}

fn toggle_on(name: &str, which: Which) -> impl Fn(amane::Button) + 'static {
    let name = name.to_string();

    move |_| panels::toggle(which, &name)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Slot {
    Tray,
    Audio,
    Bluetooth,
    Clipboard,
    Network,
    Power,
    Battery,
    System, // the CPU and RAM chips both open it, lined up under the RAM chip
}

fn bell_width(count: usize) -> f32 {
    if count > 0 { BELL_WITH_COUNT } else { SQUARE }
}

/// distance from the screen's right edge to the right edge of a chip, so a dropdown can line up under it
pub fn right_edge(slot: Slot) -> i32 {
    // the chips on the right in the order `view` puts them, last one first. the ones without a slot have no
    // dropdown of their own (the bell opens the notification center on the other side)
    let battery = Battery::read().present();

    let from_the_right = [
        (Some(Slot::Power), SQUARE),
        // only on a computer with a battery (see `battery`): without one, -GAP cancels the gap added below
        (Some(Slot::Battery), if battery { STAT } else { -GAP }),
        (None, bell_width(Notifications::read().list().len())),
        (Some(Slot::Network), SQUARE),
        (Some(Slot::Clipboard), SQUARE),
        (Some(Slot::Bluetooth), SQUARE),
        (Some(Slot::Audio), STAT),
        (Some(Slot::System), STAT), // memory
        (None, STAT),               // cpu
        (Some(Slot::Tray), 0.0), // as wide as its icons, but nothing is placed to its left
    ];

    let mut edge = PADDING;

    for (item, width) in from_the_right {
        if item == Some(slot) {
            break;
        }

        edge += width + GAP;
    }

    edge as i32
}
