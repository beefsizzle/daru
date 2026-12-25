#!/bin/sh
# sets up daru's login screen for greetd, once per machine:   sudo greetd/install.sh [--scale 1.5] [--output DP-1]
# and puts greetd's own setup back:                          sudo greetd/install.sh --remove
#
# greetd starts Noctalia Greeter, which is gone again once you're logged in. every monitor shows the login screen, at a
# scale that fits it. --scale sets one for them all, and --output shows it on that monitor only, with the others off
# (`noctalia-greeter outputs` lists their names).
#
# the greeter runs as its own user and can't read your home folder, so the shell copies the wallpaper and its colours
# to /var/lib/daru-greeter, a folder this makes for you (add `greeter` to ~/.config/amane-shell/recolor). the rest of
# its settings are in /etc/greetd/greeter.toml and belong to root.
#
# this doesn't switch from your current login screen. it says how at the end, so it happens when you choose
set -eu

etc=/etc/greetd
data=/var/lib/daru-greeter
pam=/etc/pam.d/greetd

if [ "$(id -u)" != 0 ]; then
    echo "run this with sudo"
    exit 1
fi

user="${SUDO_USER:-}"

if [ -z "$user" ] || [ "$user" = root ]; then
    echo "run this with sudo from your own account: the folder the shell writes to belongs to you"
    exit 1
fi

here="$(cd "$(dirname "$0")" && pwd)"

# greetd's own files as they were before the first install, for --remove
backup() {
    if [ -f "$1" ] && [ ! -f "$1.before-daru" ]; then
        cp -p "$1" "$1.before-daru"
    fi
}

restore() {
    if [ -f "$1.before-daru" ]; then
        mv "$1.before-daru" "$1"
    fi
}

if [ "${1:-}" = "--remove" ]; then
    restore "$etc/config.toml"
    restore "$etc/regreet.toml"
    restore "$pam"
    rm -f "$etc/daru-login" "$etc/greeter.toml" /var/lib/noctalia-greeter/greeter.toml

    # from the ReGreet login screen this had before
    rm -f "$etc/config.toml.regreet" "$etc/daru-greeter" "$etc/daru-scale" "$etc/daru-output"
    rm -rf "$data"

    echo "removed. greetd is back to its own setup. to log in through SDDM again:"
    echo "    sudo systemctl disable greetd && sudo systemctl enable sddm"
    exit 0
fi

scale=
output=

while [ $# -gt 0 ]; do
    case "$1" in
        --scale | --output)
            if [ $# -lt 2 ]; then
                echo "$1 needs a value, like --scale 1.5 or --output DP-1"
                exit 1
            fi

            if [ "$1" = --scale ]; then scale="$2"; else output="$2"; fi

            shift 2
            ;;
        *) echo "unknown option $1. it takes --scale 1.5, --output DP-1, or --remove"; exit 1 ;;
    esac
done

if [ -n "$scale" ] && ! printf '%s' "$scale" | grep -Eq '^[1-9](\.[0-9]+)?$'; then
    echo "--scale takes a number from 1, like 1.5"
    exit 1
fi

# a monitor's name, like DP-1 or eDP-1
if [ -n "$output" ] && ! printf '%s' "$output" | grep -Eq '^[A-Za-z0-9._-]+$'; then
    echo "--output takes a monitor's name, like DP-1"
    exit 1
fi

for program in greetd noctalia-greeter-session; do
    if ! command -v "$program" >/dev/null; then
        echo "$program isn't installed: sudo pacman -S greetd noctalia-greeter"
        exit 1
    fi
done

for file in config.toml greeter.toml daru-login; do
    if [ ! -f "$here/$file" ]; then
        echo "$here/$file is missing"
        exit 1
    fi
done

backup "$etc/config.toml"
backup "$pam"

# the ReGreet login screen this had before stays, to go back to
if grep -qs 'daru-greeter' "$etc/config.toml"; then
    cp -p "$etc/config.toml" "$etc/config.toml.regreet"
fi

install -m 644 "$here/config.toml" "$here/greeter.toml" "$etc/"
install -m 755 "$here/daru-login" "$etc/"

if [ -n "$scale$output" ]; then
    {
        printf '\n[output]\n'
        [ -z "$scale" ] || printf 'scale = %s\n' "$scale"
        [ -z "$output" ] || printf 'name = "%s"\n' "$output"
    } >>"$etc/greeter.toml"
fi

install -d -o "$user" -m 755 "$data"

# the greeter remembers the session picked last. before there is one it would take the first by name
state=/var/lib/noctalia-greeter

if [ -d "$state" ] && [ ! -e "$state/sync.toml" ] && [ -f /usr/share/wayland-sessions/umbriel.desktop ]; then
    printf '[session]\nlast = "Umbriel"\n' >"$state/sync.toml"
    chown --reference="$state" "$state/sync.toml"
fi

# SDDM's login unlocks the keyring with your password, and so does this one. the leading - skips a module that isn't
# installed
if ! grep -q pam_gnome_keyring "$pam"; then
    printf '%s\n' '-auth       optional     pam_gnome_keyring.so' '-session    optional     pam_gnome_keyring.so auto_start' >>"$pam"
fi

# a shell that's running writes the wallpaper and colours now, rather than at the next start or wallpaper change.
# it listens on a socket in the user's runtime folder
uid="$(id -u "$user")"
home="$(getent passwd "$user" | cut -d: -f6)"

if [ -x "$home/.cargo/bin/amane" ] && grep -qx greeter "$home/.config/amane-shell/recolor" 2>/dev/null; then
    runuser -u "$user" -- env XDG_RUNTIME_DIR="/run/user/$uid" "$home/.cargo/bin/amane" ipc call recolor >/dev/null 2>&1 || true
fi

echo "installed. add 'greeter' to ~/.config/amane-shell/recolor and pick a wallpaper (or restart the shell), and the"
echo "login screen follows it from then on. it's there from the next boot, if greetd is what you log in with."
echo "from SDDM (it stays installed, so this works both ways):"
echo "    sudo systemctl disable sddm && sudo systemctl enable greetd"

if [ -f "$etc/config.toml.regreet" ]; then
    echo "to go back to the ReGreet login screen:"
    echo "    sudo cp $etc/config.toml.regreet $etc/config.toml"
fi
