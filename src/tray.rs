use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::thread;

use amane::{Button, Color, Service, Tray, TrayItem, TrayStatus};

use crate::panels::{self, Which};
use crate::theme::{contrast, hex};

/*
 * the system tray. amane's Tray service is the StatusNotifierWatcher: apps register with it, and it reads their icons
 * and menus. what's left here is which icons the bar shows and what a click on one does
 */

/// the icons to show. an app with nothing to tell (Passive) asks to be hidden
pub fn shown(tray: &Tray) -> impl Iterator<Item = &TrayItem> {
    tray.items().iter().filter(|item| item.status() != TrayStatus::Passive)
}

// an icon and the text colour it's drawn next to
type Asked = (PathBuf, String);

// the icons looked at so far, so each is only looked at once for a text colour
static ASKED: LazyLock<Mutex<HashSet<Asked>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/*
 * apps send a white icon meant for a dark panel, and don't know when the panel is light, so it was white on white. an
 * icon of one colour that's far from the text's gets a copy in the text's colour, and one with colours of its own is
 * left as it is. the copies are made in the background, and this holds the ones that are done
 */
#[derive(Default)]
struct Copies {
    made: HashMap<Asked, PathBuf>,
}

impl Service for Copies {
    fn new() -> Self {
        Self::default()
    }

    fn listen() {}
}

/// the picture to draw for a tray icon: its own, or the copy that shows on this panel once there is one
pub fn picture(icon: &Path, text: Color) -> PathBuf {
    let asked = (icon.to_path_buf(), hex(text));

    if let Some(copy) = Copies::read().made.get(&asked) {
        return copy.clone();
    }

    if crate::sync::lock(&ASKED).insert(asked.clone()) {
        thread::spawn(move || {
            if let Some(copy) = copy_in(&asked.0, text) {
                Copies::write().made.insert(asked, copy);
            }
        });
    }

    icon.to_path_buf()
}

// the icon in the text's colour, when it wouldn't show in its own
fn copy_in(icon: &Path, text: Color) -> Option<PathBuf> {
    let own = one_colour(&pixels(icon)?)?;

    // black on white is 21, and the text itself is about 15 from its panel
    if contrast(own, text) < 7.0 {
        return None;
    }

    let name = crate::cache::fnv(format!("{}{}", icon.display(), hex(text)).as_bytes());

    let file = crate::cache::runtime_dir()?.join(format!("tray-{name:x}.png"));

    // colorize leaves the transparency alone, so only the shape is kept
    let made = magick(icon).args(["-fill", &hex(text), "-colorize", "100"]).arg(format!("png:{}", file.display())).status().is_ok_and(|status| status.success());

    made.then_some(file)
}

// the icon's pixels as red, green, blue and alpha
fn pixels(icon: &Path) -> Option<Vec<u8>> {
    let output = magick(icon).args(["-depth", "8", "rgba:-"]).stdout(Stdio::piped()).output().ok()?;

    output.status.success().then_some(output.stdout)
}

// a drawn icon is a few pixels wide in its file, so it's drawn at four times its size to stay sharp on any screen
fn magick(icon: &Path) -> Command {
    let mut command = Command::new("magick");

    command.args(["-background", "none", "-density", "384"]).arg(icon).args(["-resize", "64x64"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

    command
}

// the colour of an icon that only has one. its soft edges are left out, they can be darker than the rest
fn one_colour(pixels: &[u8]) -> Option<Color> {
    let mut least = [u8::MAX; 3];
    let mut most = [u8::MIN; 3];

    for [red, green, blue, alpha] in pixels.as_chunks::<4>().0 {
        if *alpha < 200 {
            continue;
        }

        for (channel, value) in [red, green, blue].into_iter().enumerate() {
            least[channel] = least[channel].min(*value);
            most[channel] = most[channel].max(*value);
        }
    }

    // also false for an icon without a single solid pixel
    let same = least.iter().zip(most).all(|(least, most)| *least <= most && most - least < 40);

    same.then(|| Color::rgb(most[0], most[1], most[2]))
}

pub fn click(id: u32, button: Button, monitor: &str) {
    let item = Tray::read().items().iter().find(|item| item.id() == id).map(|item| (item.has_menu(), item.is_menu()));

    // the app quit between the bar being drawn and the click
    let Some((has_menu, is_menu)) = item else { return };

    let wants_menu = matches!(button, Button::Right) || (matches!(button, Button::Left) && is_menu);

    if wants_menu {
        // a second click on the same icon closes its menu. a click on another icon opens that one's instead
        if panels::is_open(Which::TrayMenu) && crate::traymenu::is_menu_of(id) {
            panels::close();

            return;
        }

        if has_menu {
            crate::traymenu::open(id, monitor);

            return;
        }

        // no dbusmenu: ContextMenu below asks the app to draw its own
    }

    match button {
        Button::Left => Tray::activate(id),
        Button::Right => Tray::context_menu(id),
        Button::Middle => Tray::secondary_activate(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_icon_of_one_colour_has_one() {
        let white = [250, 250, 250, 255, 252, 252, 252, 255];

        assert_eq!(one_colour(&white).map(hex), Some(String::from("#fcfcfc")));

        // the soft edge and the empty pixels don't count
        let edged = [252, 252, 252, 255, 90, 90, 90, 80, 0, 0, 0, 0];

        assert_eq!(one_colour(&edged).map(hex), Some(String::from("#fcfcfc")));

        // a colourful icon, one with a dark part, and an empty one
        assert_eq!(one_colour(&[250, 250, 250, 255, 40, 180, 170, 255]).map(hex), None);
        assert_eq!(one_colour(&[250, 250, 250, 255, 20, 20, 20, 255]).map(hex), None);
        assert_eq!(one_colour(&[0, 0, 0, 0]).map(hex), None);
    }
}
