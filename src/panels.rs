use std::time::Duration;

use amane::{
    Animation, Color, Full, Horizontal, Layer, LayerWindow, Margin, Monitor, Padding, Parent, Rectangle, Service, Stack, Vertical,
    Widget, Zone, children,
};

use crate::theme::{LINE, PANEL_RADIUS, PANEL_SHADOW, Theme, theme};

// how long a panel takes to fade in. closing is instant: a compositor's blur behind a window that fades out can smear
const FADE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Dashboard,
    Calendar,
    Notifications,
    TrayMenu,
    AppMenu, // an app's menu on the bar's shelf
    Wallpapers,
    Launcher,
    Power,
    Network,
    Audio,
    Bluetooth,
    Clipboard,
    Battery,
    System, // keep this one last: COUNT is counted from it
}

pub const COUNT: usize = Which::System as usize + 1;

pub struct Panels {
    pub open: [bool; COUNT], // indexed by `Which`
    pub monitor: String,     // the monitor they open on, empty for all of them
    pub armed: Option<&'static str>, // power action waiting for a second click
    fades: [Animation; COUNT],       // how far each open panel has faded in, 0 to 1
}

impl Service for Panels {
    fn new() -> Self {
        Self {
            open: [false; COUNT],
            monitor: String::new(),
            armed: None,
            fades: std::array::from_fn(|_| Animation::new(0.0).duration(FADE)),
        }
    }

    fn interval() -> Duration {
        Duration::from_secs(3600)
    }
}

pub fn is_open(which: Which) -> bool {
    Panels::read().open[which as usize]
}

/*
 * the threads that only work while a panel is open (the system numbers, the network details, the audio devices,
 * Bluetooth, the clipboard) wait here while it's closed, so a closed panel costs no wakeups at all. `changed` wakes
 * them whenever a panel opens or closes, and each looks again
 */
static OPENING: std::sync::Condvar = std::sync::Condvar::new();
static OPENING_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// waits until one of these panels is open, and returns at once if one already is
pub fn wait_until_open(which: &[Which]) {
    let mut waiting = crate::sync::lock(&OPENING_LOCK);

    // the lock is held from the look to the wait, and `changed` takes it to wake us, so an opening can't slip between
    while !which.iter().any(|which| is_open(*which)) {
        waiting = OPENING.wait(waiting).unwrap_or_else(std::sync::PoisonError::into_inner);
    }
}

/// is this panel open, and on this monitor
pub fn shown(which: Which, monitor: &Monitor) -> bool {
    let panels = Panels::read();

    panels.open[which as usize] && (panels.monitor.is_empty() || panels.monitor == monitor.name)
}

/// the colours to draw an open panel with, faded while it's just opening. None when it isn't open on this monitor
pub fn look(which: Which, monitor: &Monitor) -> Option<Theme> {
    let fade = {
        let panels = Panels::read();

        let here = panels.monitor.is_empty() || panels.monitor == monitor.name;

        if !(panels.open[which as usize] && here) {
            return None;
        }

        panels.fades[which as usize].value()
    };

    Some(theme().faded(fade))
}

// the first monitor a bar was built for, the answer when the compositor can't say which one has focus
static PRIMARY: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn note_monitor(monitor: &Monitor) {
    let _ = PRIMARY.set(monitor.name.clone());
}

/*
 * the monitor with keyboard focus, which is where a keybind should open things. read from the workspaces the
 * compositor reports (the focused workspace is on the focused monitor, and every switch is an event), so there's
 * nothing to wait for. this runs in ipc handlers, which run on the thread that draws every window
 */
pub fn focused_output() -> String {
    let workspaces = amane::Workspaces::read();

    workspaces
        .list()
        .iter()
        .find(|workspace| workspace.focused())
        .and_then(|workspace| workspace.output())
        .map(str::to_string)
        .or_else(|| PRIMARY.get().cloned())
        .unwrap_or_default()
}

/*
 * every change to the open panels goes through here: put them on the monitor (panels left open on another one
 * are closed), let `edit` decide which are open, forget a half-confirmed power button, and run the hooks for
 * whatever just opened or closed.
 *
 * only one panel is open at a time, like the dropdowns of other bars: opening one closes the one that was open. one
 * rule is easier to predict than a bar where some dropdowns replace each other and others pile up. `toggle all`
 * opens the dashboard, calendar, notifications and wallpaper picker together
 */
fn update(monitor: Option<&str>, edit: impl FnOnce(&mut [bool; COUNT])) {
    let mut panels = Panels::write();

    let before = panels.open;

    if let Some(monitor) = monitor
        && panels.monitor != monitor
    {
        panels.open = [false; COUNT];
        panels.monitor = monitor.to_string();
    }

    edit(&mut panels.open);

    panels.armed = None;

    let after = panels.open;

    for index in 0..COUNT {
        if before[index] == after[index] {
            continue;
        }

        // a panel that opens fades in from nothing, one that closes is gone at once
        panels.fades[index] = Animation::new(0.0).duration(FADE);

        if after[index] {
            panels.fades[index].to(1.0);
        }
    }

    drop(panels);

    changed(&before, &after);
}

/// a panel that has just been opened starts fresh
fn opened(which: Which) {
    match which {
        Which::Launcher => crate::launcher::reset(),
        Which::Clipboard => crate::clipboard::reset(),
        // the calendar opens on this month, whichever one the arrows were left on
        Which::Calendar => crate::calendar::reset(),
        // the picker starts on the wallpaper that's showing
        Which::Wallpapers => crate::wallpapers::Wallpapers::write().select_current(),
        _ => {}
    }
}

/// opens or closes a panel on the given monitor. a panel opened on another monitor moves the others there too
pub fn toggle(which: Which, monitor: &str) {
    let mut opening = false;

    update(Some(monitor), |open| {
        opening = !open[which as usize];

        if opening {
            *open = [false; COUNT];
        }

        open[which as usize] = opening;
    });

    if opening {
        opened(which);
    }
}

/// opens a panel on the given monitor, closing whatever else was open. unlike `toggle` it never closes it
pub fn show(which: Which, monitor: &str) {
    update(Some(monitor), |open| {
        *open = [false; COUNT];
        open[which as usize] = true;
    });

    opened(which);
}

/// for keybinds and ipc, where nothing says which monitor was meant
pub fn toggle_here(which: Which) {
    toggle(which, &focused_output());
}

pub fn show_here(which: Which) {
    show(which, &focused_output());
}

pub fn close() {
    update(None, |open| *open = [false; COUNT]);
}

/// things that run while a panel is open. looking for Bluetooth devices drains the adapter and the battery of
/// whatever is nearby, so it only happens while its panel is on screen
pub fn changed(before: &[bool; COUNT], after: &[bool; COUNT]) {
    {
        let _waking = crate::sync::lock(&OPENING_LOCK);

        OPENING.notify_all();
    }

    let bluetooth = Which::Bluetooth as usize;

    if before[bluetooth] != after[bluetooth] {
        crate::btstate::scan_with_panel();
    }

    // the dashboard shows the adapter's state and the system numbers
    let dashboard = Which::Dashboard as usize;

    if !before[dashboard] && after[dashboard] {
        crate::btstate::refresh();
        crate::sys::refresh();
    }

    let network = Which::Network as usize;

    if !before[network] && after[network] {
        crate::sys::refresh();
        crate::netinfo::refresh();
        crate::wifi::opened();
    }

    // a tray menu is let go when it closes, so the next one is read fresh and shows what the app changed since
    let tray_menu = Which::TrayMenu as usize;

    if before[tray_menu] && !after[tray_menu] {
        amane::Tray::close_menu();
    }

    // the power dropdown shows the power profile, which can change elsewhere while it's closed
    let power = Which::Power as usize;

    if !before[power] && after[power] {
        crate::profiles::refresh();
    }
}

const USAGE: &str =
    "usage: toggle dashboard|calendar|notifications|wallpapers|launcher|power|network|audio|bluetooth|clipboard|battery|system|all|close, or several names to open them together";

fn named(name: &str) -> Option<Which> {
    Some(match name {
        "dashboard" => Which::Dashboard,
        "calendar" => Which::Calendar,
        "notifications" => Which::Notifications,
        "wallpapers" => Which::Wallpapers,
        "launcher" => Which::Launcher,
        "power" => Which::Power,
        "network" => Which::Network,
        "audio" => Which::Audio,
        "bluetooth" => Which::Bluetooth,
        "clipboard" => Which::Clipboard,
        "battery" => Which::Battery,
        "system" => Which::System,
        _ => return None,
    })
}

/*
 * opens these panels together on the focused monitor, closing the rest, the way `toggle all` opens its four. made for
 * screenshots of the whole shell. panels that sit in the same place overlap, and of the ones that take the keyboard
 * (the launcher, the power dropdown) the compositor decides which gets it, so typing may not reach the launcher
 */
fn open_together(which: &[Which]) {
    update(Some(&focused_output()), |open| {
        *open = [false; COUNT];

        for panel in which {
            open[*panel as usize] = true;
        }
    });

    for panel in which {
        opened(*panel);
    }
}

pub fn ipc(arguments: &[String]) -> String {
    // several names: `toggle dashboard calendar launcher` opens those three at once
    if arguments.len() > 1 {
        let Some(which) = arguments.iter().map(|name| named(name)).collect::<Option<Vec<Which>>>() else {
            return String::from(USAGE);
        };

        open_together(&which);

        return String::from("ok");
    }

    let which = match arguments.first().map(String::as_str) {
        Some("all") => {
            open_together(&[Which::Dashboard, Which::Calendar, Which::Notifications, Which::Wallpapers]);

            return String::from("ok");
        }
        Some("close") => {
            close();

            return String::from("closed");
        }
        Some(name) => match named(name) {
            Some(which) => which,
            None => return String::from(USAGE),
        },
        None => return String::from(USAGE),
    };

    toggle_here(which);

    String::from("ok")
}

pub const GAP: i32 = 8;

/*
 * the names the compositor knows the windows by. not daru's usual `amane-panel` and `amane-bar`: its rules blur what's
 * behind those, and here nothing is see-through but the corners and the strip next to the shadow, where it would show
 */
pub const PANEL: &str = "neo-panel";
pub const BAR: &str = "neo-bar";

/// the empty window every popup panel is built on, anchored under the bar, with room for the panel's shadow
pub fn window(width: f32, height: f32, side: Horizontal) -> LayerWindow {
    window_at(width, height, side, GAP)
}

/// the same, with its own gap to the screen edge (dropdowns line up under their bar chip)
pub fn window_at(width: f32, height: f32, side: Horizontal, edge: i32) -> LayerWindow {
    let (left, right) = match side {
        Horizontal::Left => (edge, 0),
        // the panel lines up with its chip, and the shadow sticks out past it
        Horizontal::Right => (0, (edge - PANEL_SHADOW as i32).max(0)),
        _ => (0, 0),
    };

    LayerWindow::new()
        .width(width + PANEL_SHADOW)
        .height(height + PANEL_SHADOW)
        .anchor_vertical(Vertical::Top)
        .anchor_horizontal(side)
        .margin(Margin { top: GAP, right, bottom: 0, left })
        .layer(Layer::Overlay)
        .space(Zone::Respect)
        .namespace(PANEL)
}

/// the outlined body of a panel, on its shadow. it fills a window that's `PANEL_SHADOW` bigger than the panel each way
pub fn body(t: &Theme) -> Body {
    Body { t: *t, face: Rectangle::new().width(Parent).height(Parent).radius(PANEL_RADIUS).fill(t.panel).border(LINE, t.line) }
}

pub struct Body {
    t: Theme,
    face: Rectangle,
}

impl Body {
    pub fn padding(self, padding: f32) -> Self {
        Self { face: self.face.padding(padding), ..self }
    }

    /// anything else a rectangle can do, for the one panel that scrolls
    pub fn with(self, change: impl FnOnce(Rectangle) -> Rectangle) -> Self {
        Self { face: change(self.face), ..self }
    }

    pub fn child(self, content: impl Widget + 'static) -> Stack {
        let whole = || Rectangle::new().width(Parent).height(Parent);

        let (near, far) = (PANEL_SHADOW, 0.0);

        let under = whole()
            .padding(Padding { top: near, right: far, bottom: far, left: near })
            .child(whole().radius(PANEL_RADIUS).fill(self.t.shade));

        let over = whole().padding(Padding { top: far, right: near, bottom: near, left: far }).child(self.face.child(content));

        Stack::new(children![under, over]).width(Parent).height(Parent)
    }
}

/// a transparent window under the panels that closes them when you click outside
pub fn catcher(monitor: &Monitor) -> LayerWindow {
    let panels = Panels::read();

    let visible = panels.open.iter().any(|open| *open) && (panels.monitor.is_empty() || panels.monitor == monitor.name);

    drop(panels);

    LayerWindow::new()
        .width(Full)
        .height(Full)
        .layer(Layer::Top)
        .space(Zone::Respect)
        .namespace("amane-catcher")
        .visible(visible)
        // the compositor shows one stretched transparent pixel, so a fullscreen catcher costs no gpu memory
        .solid(Color::TRANSPARENT)
        .child(Rectangle::new().width(Parent).height(Parent).on_click(|_| close()))
}

/// what a panel's window is while it's closed. building the real panel would read the services behind it,
/// which keeps them polling (network commands, system stats) for a panel nobody has open.
/// the namespace is set here too, because it's read once, when the window opens
pub fn hidden(namespace: &'static str) -> LayerWindow {
    LayerWindow::new()
        .width(1.0)
        .height(1.0)
        .layer(Layer::Overlay)
        .space(Zone::Ignore)
        .namespace(namespace)
        .visible(false)
        .child(Rectangle::new().width(Parent).height(Parent))
}
