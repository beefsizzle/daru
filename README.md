# daru

daru is a desktop shell for the [Umbriel](https://docs.noctalia.dev/umbriel/) compositor: a bar, a launcher, bluetooth/wifi/clipboard/etc panels, notifications and a lock screen. It is built with [Amane](https://github.com/MystiaFin/amane) and takes its colours from your wallpaper.

This is a personal project. It has no settings window at all, so expect to edit text files and fork/read the source.

![daru on a desktop](media/screenshot.jpg)

https://github.com/user-attachments/assets/4ad7ae44-b271-4ada-8535-0eeb0b0ae38e

## If you really want to try it out

Install these first:

- **Umbriel** 1.0 or newer
- **Rust**, with `~/.cargo/bin` on your `PATH`
- **Programs:** ImageMagick 7, wl-clipboard, cliphist, `pactl`, NetworkManager, BlueZ, curl, jq and grim
- **Fonts:** Adwaita Sans and JetBrainsMono Nerd Font

## Install daru

1. Install Amane from [this fork](https://github.com/beefsizzle/amane). daru does not build with the original.

   ```sh
   git clone https://github.com/beefsizzle/amane
   cd amane && ./install.sh && cd ..
   ```

   The script uses `sudo` to install the libraries Amane needs on Arch, Debian and Fedora. On other systems, it lists what to install yourself.

2. Download and build daru.

   ```sh
   git clone https://github.com/beefsizzle/daru
   amane target daru
   amane compile
   ```

3. Set up Umbriel. [`umbriel/config.toml`](umbriel/config.toml) is an example config that starts daru when you log in and sets the keybinds. If you have no Umbriel config of your own, copy it:

   ```sh
   mkdir -p ~/.config/umbriel
   cp -i daru/umbriel/config.toml ~/.config/umbriel/
   ```

   If you already have one, copy over the `autostart` list and the keybinds that run `amane`.

4. Log in to Umbriel. To start daru without logging in again, run `amane run`.

## First steps

These keys are from the example config:

| Key | Opens |
|---|---|
| `Super+Space` | Launcher |
| `Super+Shift+W` | Wallpaper picker, which shows the images in `~/Pictures/Wallpapers` |
| `Super+Shift+/` | List of all keybinds |

## Neobrutalist version

The [`neobrutalism`](https://github.com/beefsizzle/daru/tree/neobrutalism) branch is the same shell with thick outlines, hard shadows and bright colours. To switch to it:

```sh
git -C daru switch neobrutalism
amane compile
amane restart
```

![The neobrutalism branch, half in light mode and half in dark mode](media/neobrutalism.jpg)

## LLM usage

daru is written with the help of Claude, through Claude Code. Every change is built, reviewed and used every day on an Intel/Nvidia laptop and an all-AMD desktop before it ships.

## License

[MIT](LICENSE)
