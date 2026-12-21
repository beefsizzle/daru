# daru

A desktop shell for [Umbriel](https://docs.noctalia.dev/umbriel/), built with [Amane](https://github.com/MystiaFin/amane).

It's a personal shell, not a plug-and-play one: expect to read the source if you want to try it.

![screenshot](media/screenshot.jpg)

https://github.com/user-attachments/assets/4ad7ae44-b271-4ada-8535-0eeb0b0ae38e

## Running it

You need Umbriel, Rust, and:

- **Programs:** ImageMagick, wl-clipboard, cliphist, `pactl`, NetworkManager, BlueZ, curl, jq and grim. satty is optional.
- **Fonts:** Adwaita Sans and JetBrainsMono Nerd Font.

daru builds against [this fork](https://github.com/beefsizzle/amane) of Amane:

```sh
git clone https://github.com/beefsizzle/amane
cd amane && ./install.sh && cd ..

git clone https://github.com/beefsizzle/daru
amane target daru
amane compile
amane run
```

`umbriel/config.toml` is an example Umbriel config with the autostart and keybinds. Without it, open panels with
`amane ipc call toggle launcher` (the other names are in `src/panels.rs`).

The [`neobrutalism`](https://github.com/beefsizzle/daru/tree/neobrutalism) branch is the same shell in a neobrutalist style: thick
outlines, hard shadows and bright colours. Run `git switch neobrutalism` in the daru folder before `amane compile` to use it.

![the neobrutalism branch, half in light mode and half in dark](media/neobrutalism.jpg)

## LLM usage

Daru is written with the help of Claude through Claude Code. Every change is still built, reviewed and used every day on both an intel/nvidia laptop and a full AMD desktop before it ships.

## License

[MIT](LICENSE)
