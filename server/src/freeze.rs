use std::process::{Command, Stdio};

use crate::compositor::{self, Shot};

/*
 * stands in for daru's freeze.rs, which compositor.rs hands region screenshots to. daru picks the region over a
 * frozen copy of the screen; here slurp picks it over the live one, and grim takes it. annotating isn't kept, so it
 * takes a plain region too
 */
pub fn region(_shot: Shot) {
    std::thread::spawn(|| {
        let Ok(picked) = Command::new("slurp").stderr(Stdio::null()).output() else {
            compositor::announce("", "Screenshot failed", "slurp, which picks the region, isn't installed");

            return;
        };

        // nothing picked, as with escape
        let geometry = String::from_utf8_lossy(&picked.stdout).trim().to_string();

        if !picked.status.success() || geometry.is_empty() {
            return;
        }

        let Some(file) = compositor::new_file() else { return };

        let taken = Command::new("grim").args(["-g", &geometry]).arg(&file).stderr(Stdio::null()).status();

        if taken.is_ok_and(|status| status.success()) {
            compositor::finish(&file);
        }
    });
}
