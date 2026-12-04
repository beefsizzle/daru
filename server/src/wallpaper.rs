use std::time::Duration;

use amane::Service;

/*
 * stands in for daru's wallpaper.rs: one picture, set by hand with `amane ipc call wallpaper <file>` and kept in
 * ~/.local/state/amane-shell/wallpaper over a restart. there's no picker and no screen-sized copy, so it should be
 * a png or jpeg about the size of the screen: Amane reads nothing else, and decodes the whole file
 */
pub struct Wallpaper {
    pub shown: String, // the file that's drawn, empty for none
}

impl Service for Wallpaper {
    fn new() -> Self {
        let shown = std::fs::read_to_string(state_file()).unwrap_or_default().trim().to_string();

        Self { shown }
    }

    fn interval() -> Duration {
        Duration::from_secs(3600)
    }

    // it only changes through `ipc`
    fn listen() {}
}

fn state_file() -> std::path::PathBuf {
    crate::cache::state_dir().join("wallpaper")
}

/// `amane ipc call wallpaper <file>`, or `none` for a plain background
pub fn ipc(arguments: &[String]) -> String {
    let path = arguments.join(" ");

    let shown = match path.as_str() {
        "" => return String::from("usage: wallpaper <file>|none"),
        "none" => String::new(),
        path => match std::fs::canonicalize(path) {
            Ok(path) => path.to_string_lossy().into_owned(),
            Err(_) => return format!("no such file: {path}"),
        },
    };

    let _ = std::fs::create_dir_all(crate::cache::state_dir());

    if std::fs::write(state_file(), &shown).is_err() {
        return String::from("couldn't save it");
    }

    Wallpaper::write().shown = shown;

    String::from("ok")
}
