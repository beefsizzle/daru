/*
 * daru for a server on a TV: the same shell without the weather, calendar, shelf, clipboard history, battery,
 * wallpaper picker, colour schemes and recolouring of other apps, and with a plain region screenshot. build it with
 * `amane target <daru>/server` and `amane compile`.
 *
 * everything it keeps is daru's own file, used as it is, so a fix there reaches here on the next build. only the bar
 * is a copy, and schemes.rs, wallpaper.rs and freeze.rs stand in for daru's. some of the borrowed files have parts
 * only daru uses
 */
mod bar;
mod freeze;
mod schemes;
mod wallpaper;

#[allow(dead_code)]
#[path = "../../src/btpanel.rs"]
mod btpanel;
#[allow(dead_code)]
#[path = "../../src/btstate.rs"]
mod btstate;
#[allow(dead_code)]
#[path = "../../src/cache.rs"]
mod cache;
#[allow(dead_code)]
#[path = "../../src/clock.rs"]
mod clock;
#[allow(dead_code)]
#[path = "../../src/compositor.rs"]
mod compositor;
#[allow(dead_code)]
#[path = "../../src/dashboard.rs"]
mod dashboard;
#[allow(dead_code)]
#[path = "../../src/focus.rs"]
mod focus;
#[allow(dead_code)]
#[path = "../../src/icons.rs"]
mod icons;
#[allow(dead_code)]
#[path = "../../src/idle.rs"]
mod idle;
#[allow(dead_code)]
#[path = "../../src/launcher.rs"]
mod launcher;
#[allow(dead_code)]
#[path = "../../src/layouts.rs"]
mod layouts;
#[allow(dead_code)]
#[path = "../../src/lockscreen.rs"]
mod lockscreen;
#[allow(dead_code)]
#[path = "../../src/logind.rs"]
mod logind;
#[allow(dead_code)]
#[path = "../../src/netinfo.rs"]
mod netinfo;
#[allow(dead_code)]
#[path = "../../src/netpanel.rs"]
mod netpanel;
#[allow(dead_code)]
#[path = "../../src/nixupdates.rs"]
mod nixupdates;
#[allow(dead_code)]
#[path = "../../src/notify.rs"]
mod notify;
#[allow(dead_code)]
#[path = "../../src/panels.rs"]
mod panels;
#[allow(dead_code)]
#[path = "../../src/power.rs"]
mod power;
#[allow(dead_code)]
#[path = "../../src/profiles.rs"]
mod profiles;
#[allow(dead_code)]
#[path = "../../src/screensaver.rs"]
mod screensaver;
#[allow(dead_code)]
#[path = "../../src/sound.rs"]
mod sound;
#[allow(dead_code)]
#[path = "../../src/sync.rs"]
mod sync;
#[allow(dead_code)]
#[path = "../../src/sys.rs"]
mod sys;
#[allow(dead_code)]
#[path = "../../src/sysinfo.rs"]
mod sysinfo;
#[allow(dead_code)]
#[path = "../../src/system.rs"]
mod system;
#[allow(dead_code)]
#[path = "../../src/theme.rs"]
mod theme;
#[allow(dead_code)]
#[path = "../../src/tray.rs"]
mod tray;
#[allow(dead_code)]
#[path = "../../src/traymenu.rs"]
mod traymenu;
#[allow(dead_code)]
#[path = "../../src/ui.rs"]
mod ui;
#[allow(dead_code)]
#[path = "../../src/volume.rs"]
mod volume;
#[allow(dead_code)]
#[path = "../../src/wifi.rs"]
mod wifi;

// panels.rs starts these panels fresh as they open, and the server has none of them
mod calendar {
    pub fn reset() {}
}

mod clipboard {
    pub fn reset() {}
}

mod wallpapers {
    pub struct Wallpapers;

    impl Wallpapers {
        pub fn write() -> Self {
            Self
        }

        pub fn select_current(&mut self) {}
    }
}

use amane::{App, Color, Layer, LayerWindow, Parent, Rectangle, Service, Zone};

use crate::theme::TEXT_FONT;

// glibc's malloc tuning, see main
#[cfg(target_env = "gnu")]
unsafe extern "C" {
    fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
}

#[cfg(target_env = "gnu")]
const M_ARENA_MAX: std::ffi::c_int = -8;

fn main() {
    // as daru does: two malloc arenas between the shell's many idle threads (see daru's main.rs)
    #[cfg(target_env = "gnu")]
    // SAFETY: a plain glibc setting, made before any other thread exists
    unsafe {
        mallopt(M_ARENA_MAX, 2);
    }

    // Vulkan alone, without Mesa's GL stack next to it, unless a backend was chosen
    if std::env::var_os("WGPU_BACKEND").is_none() {
        // SAFETY: this is the first thing main does, no other thread is reading the environment yet
        unsafe { std::env::set_var("WGPU_BACKEND", "vulkan") };
    }

    // starts listening for lock requests and suspend
    drop(logind::Logind::read());

    // starts answering games, players and Moonlight when they ask to keep the session awake
    drop(screensaver::ScreenSaver::read());

    App::new()
        .font(TEXT_FONT)
        .idle(idle::LOCK, amane::Lock::start, || {})
        .idle(idle::SCREENS_OFF, idle::screens_off, idle::screens_on)
        .ipc("toggle", panels::ipc)
        .ipc("wallpaper", wallpaper::ipc)
        // `amane ipc call screenshot region|screen`, for the compositor's keybinds (see compositor.rs)
        .ipc("screenshot", |arguments| {
            let Some(shot) = arguments.first().and_then(|name| compositor::Shot::parse(name)) else {
                return String::from("usage: screenshot region|screen");
            };

            compositor::take(shot);

            String::from("ok")
        })
        // `amane ipc call launcher-grid [n]` opens the launcher on the all-apps grid, with the nth app chosen
        .ipc("launcher-grid", |arguments| {
            panels::show_here(panels::Which::Launcher);

            launcher::open_grid_now(arguments.first().and_then(|text| text.parse().ok()).unwrap_or(0));

            String::from("ok")
        })
        // `amane ipc call launcher-search fire` opens the launcher with a search already typed
        .ipc("launcher-search", |arguments| {
            let text = arguments.join(" ");

            panels::show_here(panels::Which::Launcher);

            {
                let mut launcher = launcher::Launcher::write();

                launcher.query = text.clone();
                launcher.selected = 0;
            }

            amane::TextInput::set_text("launcher-query", &text);

            String::from("ok")
        })
        .ipc("lock", |_| {
            amane::Lock::start();

            String::from("locked")
        })
        .ipc("sleep", |_| {
            amane::spawn(power::SUSPEND);

            String::from("suspending")
        })
        // `amane ipc call tray-menu 0` opens the menu of the first tray icon
        .ipc("tray-menu", |arguments| {
            let index: usize = arguments.first().and_then(|text| text.parse().ok()).unwrap_or(0);

            let item = tray::shown(&amane::Tray::read()).nth(index).map(|item| (item.id(), item.has_menu()));

            match item {
                Some((id, true)) => {
                    traymenu::open(id, &panels::focused_output());

                    String::from("ok")
                }
                Some(_) => String::from("that icon has no menu"),
                None => String::from("no such tray icon"),
            }
        })
        .window_per_monitor(wallpaper_window)
        .window_per_monitor(bar::view)
        .window_per_monitor(panels::catcher)
        .window_per_monitor(dashboard::view)
        .window_per_monitor(notify::center)
        .window_per_monitor(traymenu::view)
        .window_per_monitor(launcher::view)
        .window_per_monitor(power::view)
        .window_per_monitor(netpanel::view)
        .window_per_monitor(sound::view)
        .window_per_monitor(btpanel::view)
        .window_per_monitor(system::view)
        .lock(lockscreen::view)
        .window_per_monitor(notify::toast_0)
        .window_per_monitor(notify::toast_1)
        .window_per_monitor(notify::toast_2)
        .run();
}

/*
 * the wallpaper, drawn by the compositor from one buffer in shared memory (LayerWindow::picture), so the shell keeps
 * no gpu memory for it. the black child only shows while the file first decodes, or when there's no wallpaper
 */
fn wallpaper_window(_: &amane::Monitor) -> LayerWindow {
    let shown = wallpaper::Wallpaper::read().shown.clone();

    let window = LayerWindow::new()
        .width(amane::Full)
        .height(amane::Full)
        .layer(Layer::Background)
        .space(Zone::Ignore)
        .namespace("amane-wallpaper");

    let base = Rectangle::new().width(Parent).height(Parent).fill(Color::BLACK);

    if shown.is_empty() { window.child(base) } else { window.picture(&shown).child(base) }
}
