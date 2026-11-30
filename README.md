# sway-display-deck

A keyboard-driven terminal app to arrange and configure displays on [sway](https://swaywm.org).
It does the same job as the "Displays" page of GNOME or KDE, but inside a terminal, so it fits a setup where every setting panel is a TUI.

```
╭ Arrangement ─────────────────────────────────────────────────────────────╮
│   ┏━━━━━━━━━━━━━━━━━━━━┓╭────────────────────────────────────────╮       │
│   ┃       eDP-1        ┃│                                        │       │
│   ┃  Built-in display  ┃│               HDMI-A-1                 │       │
│   ┃ 1920×1080 @ 60 Hz  ┃│    Samsung Electric Company U28E590    │       │
│   ┃      scale 1       ┃│        3840×2160 @ 60.00 Hz            │       │
│   ┗━━━━━━━━━━━━━━━━━━━━┛│              scale 1.5                 │       │
│                         ╰────────────────────────────────────────╯       │
╰──────────────────────────────────────────────────────────────────────────╯
╭ Built-in display · eDP-1 ────────────────────────────────────────────────╮
│› Enabled                     ‹ on ›                                      │
│  Resolution                    1920×1080                                 │
│  Refresh rate                  60.05 Hz                                  │
│  Scale                         1    looks like 1920×1080  (+/- fine)     │
│  Rotation                      Normal                                    │
│  Turn off when lid is closed   on     only while another screen is on    │
╰──────────────────────────────────────────────────────────────────────────╯
```

## What it can do

- Arrange the screens: put the selected one on any side of the others with the arrow keys, and align it to the top, middle or bottom (or left, center, right).
- Resolution and refresh rate, using the real modes the monitor reports.
- Scale, with presets and fine steps of 0.05, always showing the resulting size (for example, a 4K monitor at 1.5 "looks like 2560×1440").
- Rotation and flipping.
- Turn a screen on or off (it never lets you turn off the last one).
- Adaptive sync (VRR), hidden on screens where sway refuses it.
- Turn the laptop screen off when the lid is closed, but only when another screen is on. Without an external screen nothing changes, so the system keeps suspending as usual.

Changes are a draft until you apply them. After applying, the app asks if you want to keep the new settings and reverts by itself after 15 seconds, so a mode that leaves the screen black fixes itself without touching anything.

Kept settings are saved, so they come back after a reboot. Screens plugged in or unplugged while the app is open show up right away.

## Keys

| Key | Action |
|---|---|
| `tab` `shift+tab` `[` `]` | select the next / previous screen |
| `←` `↑` `↓` `→` | put the screen on that side of the others |
| `a` | cycle the alignment |
| `j` `k` | move between settings |
| `h` `l` | previous / next value |
| `enter` | open the list of values (or toggle) |
| `space` | toggle on / off |
| `+` `-` | fine scale |
| `w` `ctrl+s` | apply |
| `u` | discard unapplied changes |
| `?` | help |
| `q` `esc` | quit |

## How it works with sway

The app talks to sway through the same IPC socket that `swaymsg` uses (`$SWAYSOCK`). In other words, it sends the same `output ...` commands you would write in the sway config, and they take effect immediately.

To make settings permanent, it writes `~/.config/sway/outputs`, which has to be included by the sway config:

```
include ~/.config/sway/outputs
```

Screens are saved by their identifier (`make model serial`) and not by the port name, so a monitor keeps its settings even when it is plugged into another port. The only exception is two identical monitors, which share the identifier. In that case the port name is used.

The lid option adds two `bindswitch` lines to the same file. They call `sway-display-deck lid close` and `sway-display-deck lid open`, which can also be run by hand.

The full state used by the app (including screens that are not connected right now) is in `~/.config/sway-display-deck/saved.toml`.

## Colors

The app reads its colors from `~/.config/sway-display-deck/theme.toml` and reloads them while open, so a theme switch shows up without restarting it. If the file does not exist, it uses the terminal palette.

```toml
primary = "#bd93f9"
on_primary = "#282a36"
text = "#f8f8f2"
muted = "#c0c0d0"
border = "#6272a4"
dim = "#4d4f66"
accent = "#ff79c6"
error = "#ff5555"
popup = "#3e4153"
```

## Building

It is plain Rust with only four dependencies (ratatui, serde, serde_json and toml). With Rust installed:

```sh
cargo build --release
install -m755 target/release/sway-display-deck ~/.local/bin/
```

If you do not want a Rust toolchain on the system, the official Docker image works fine:

```sh
docker run --rm -u "$(id -u):$(id -g)" -e CARGO_HOME=/src/.cargo-home \
    -v "$PWD:/src" -w /src rust:1-slim cargo build --release
```

The binary only links against glibc, so the one built in the Debian-based image runs on any distro with the same or a newer glibc.

To open it in its own terminal window, any launcher works, for example `foot -e sway-display-deck`.

## License

MIT
