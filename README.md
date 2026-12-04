# daru

A desktop shell for [Umbriel](https://docs.noctalia.dev/umbriel/), built with [Amane](https://github.com/MystiaFin/amane).
Bar, tray, dashboard, launcher, notifications, lock screen (also when you step away), wallpaper picker, screenshot tool
and the usual dropdowns,
all coloured from the wallpaper, or from one of the colour schemes in the wallpaper picker, dark or light.

It's a personal shell, not a plug-and-play one: expect to read the source if you want to try it. 

![screenshot](media/screenshot.jpg)



https://github.com/user-attachments/assets/4ad7ae44-b271-4ada-8535-0eeb0b0ae38e



## Running it

It needs the Amane CLI from [this fork](https://github.com/beefsizzle/amane), and uses ImageMagick, wl-clipboard,
cliphist, `pactl`, NetworkManager, BlueZ, curl, jq and grim, plus satty if you want to draw on screenshots.

```sh
git clone https://github.com/beefsizzle/amane
cd amane && ./install.sh && cd ..

git clone https://github.com/beefsizzle/daru
amane target daru
amane compile
amane run
```

Panels open with `amane ipc call toggle <name>` (see `src/panels.rs`). Other apps can follow the shell's colours
too (see `src/recolor.rs`), and `amane ipc call scheme <name>|wallpaper` switches the colour scheme from a keybind,
as `amane ipc call mode light|dark|toggle` does the dark or light mode (see `src/schemes.rs`). `greetd/` holds a login
screen for greetd, with its own `install.sh`.

`amane ipc call screenshot region|screen|annotate` takes screenshots: pick a region over the frozen screen, then save,
copy, or open it in satty to draw on.

The bar's shelf shows pinned apps and every open one. A click jumps to the app's window on whatever workspace or
monitor it's on, and a right click opens its menu: pin or unpin (kept in `~/.config/amane-shell/pinned`), close,
or move it to another workspace. With several windows open, the menu lists them by title, to close or move just one.

`umbriel/config.toml` is an example Umbriel config for daru: Umbriel's own starting config with daru starting at
login, its panels on the keybinds, and blur behind its bar and panels. Copy it to `~/.config/umbriel/config.toml`.

## Server version

`server/` builds a smaller daru, for a computer by the TV: no weather, calendar, shelf, clipboard history, battery,
wallpaper picker, colour schemes or recolouring of other apps. It keeps one dark theme (see `server/src/schemes.rs`),
draws the wallpaper set with `amane ipc call wallpaper <file>` (a png or jpeg about the size of the screen), and takes
region screenshots with slurp instead of over a frozen screen. The rest is daru's own files, so it follows daru.

```sh
amane target daru/server
amane compile
amane run
```

Its keybinds are daru's, minus the clipboard, wallpaper picker, scheme and mode ones.

## LLM usage
Daru is written with the help of Claude through Claude Code. Much of the code comes from those sessions. Every change is still built, reviewed and used every day on both an intel/nvidia laptop and a full AMD desktop before it ships.

## License

[MIT](LICENSE)
