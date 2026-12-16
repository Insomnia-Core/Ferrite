<div align="center">
  <img src="assets/app-icon.png" alt="Ferrite app icon" width="96">

# Ferrite

**A lightweight, Rust-based terminal emulator for Linux**

[![Release](https://img.shields.io/github/v/release/Insomnia-Core/Ferrite?style=flat-square)](https://github.com/Insomnia-Core/Ferrite/releases)
[![Platform](https://img.shields.io/badge/platform-Linux-blue.svg?style=flat-square)](#platform-support)
</div>

Ferrite opens a clean, focused window around your usual shell. It is lightweight,
borderless, and designed to feel at home on Linux desktops.

<p align="center">
  <img src="assets/screenshot.jpg" alt="Ferrite terminal running a simple echo command" width="800">
</p>

## Contents

- [Platform support](#platform-support)
- [Installation](#installation)
- [Features](#features)
- [Shortcuts](#shortcuts)
- [Configuration](#configuration)
- [Development](#development)
- [Contributing](#contributing)

## Platform support

| Platform | Status |
| --- | --- |
| Linux (x86_64) | Supported |
| Windows | In development |
| macOS | In development |

## Installation

### Linux

Install the latest release for your user account:

```sh
curl -fsSL https://raw.githubusercontent.com/Insomnia-Core/Ferrite/main/scripts/install.sh | sh
```

Then open **Ferrite** from your applications menu or run `~/.local/bin/ferrite`.
Running the installer again updates an existing installation.

On the first launch each day, Ferrite checks GitHub for a newer release in
the background. Choose **Yes** to install it for the next launch or **No**
to skip it for the day. Ferrite records the local date as `last_update_check`
in its [configuration file](#configuration).

To run Ferrite without installing it, download `Ferrite-<version>-x86_64.AppImage` from the
[latest Ferrite release](https://github.com/Insomnia-Core/Ferrite/releases/latest),
then make it executable and run it:

```sh
chmod +x Ferrite-*-x86_64.AppImage
./Ferrite-*-x86_64.AppImage
```

Ferrite requires an x86_64 Linux desktop.

## Features

- **Ready to use right away** — opens your usual shell automatically, so you
  can start typing commands as soon as the window appears.
- **Clean, borderless window** — soft rounded corners, with the buttons to
  minimize, maximize, and close tucked away in the top-right corner until you
  hover over them. Drag any edge of the window to resize it.
- **Colors that look right** — colored text and formatting from your
  commands are shown properly.
- **Works with full-screen apps** — programs that take over the whole screen
  (like text editors and pagers) work as expected, and you come back to your
  earlier output afterwards.
- **Resize any way you like** — make the window bigger or smaller, and the
  text area adjusts to fit.
- **Scroll back in time** — look through earlier output with the mouse wheel
  or the scrollbar on the right.
- **Easy text selection** — drag to select text, double-click to select a
  whole word, and right-click to copy what you selected (or to paste).
- **Make it yours** — press `Ctrl+Shift+P` to change the colors (9 built-in
  themes), the font and text size, how scrolling behaves, and the window
  size. Your choices are remembered for next time.
- **Bigger or smaller text, instantly** — zoom the text in and out without
  opening any settings.
- **Mouse-friendly programs work too** — programs that read mouse clicks and
  movement inside the terminal are supported.

Ferrite is still improving, so some complex text and symbols may not display
perfectly yet.

## Shortcuts

### Keyboard

| Shortcut | What it does |
| --- | --- |
| `Ctrl+Shift+P` | Open (or close) the settings panel |
| `Super+Shift+F` | Switch full screen on or off |
| `Ctrl+=` or `Ctrl++` | Make the text bigger |
| `Ctrl+-` or `Ctrl+_` | Make the text smaller |
| `Ctrl+0` | Put the text back to its normal size |
| `Ctrl+Shift+C` | Copy selected text |
| `Ctrl+Shift+V` | Paste |
| `Shift+PageUp` / `Shift+PageDown` | Scroll up or down a page through earlier output |
| `Shift+Home` / `Shift+End` | Jump to the oldest output, or back to the newest |
| `Ctrl+Left` / `Ctrl+Right` | Move the cursor one word at a time |
| `Alt+Backspace` / `Alt+Delete` | Delete the word behind / in front of the cursor |

`Super` is the key with the Windows (or Command) logo.

While the settings panel is open: use `↑` / `↓` (or `Ctrl+P` / `Ctrl+N`) to
move through the list, `←` / `→` to change a setting, `Tab` / `Shift+Tab` to
switch between the Theme, Font, Scrolling, and Window groups, `Enter` to
choose, and `Esc` to go back or close the panel.

All other keys — including the arrow keys, `Home`, `End`, `PageUp`,
`PageDown`, and `Ctrl` plus a letter — work in your shell and programs as
usual.

### Mouse and window

| Action | What it does |
| --- | --- |
| Drag | Select text; hold near the top or bottom to scroll while selecting |
| Double-click text | Select a word |
| Right-click | Copy the selected text, or paste if nothing is selected |
| Hold `Shift` while dragging | Select text when a program is using the mouse |
| Mouse wheel | Scroll through earlier output |
| Double-click the empty strip at the top | Maximize the window, or restore it |
| Hover over the top-right corner | Show the minimize, maximize, and close buttons |
| Drag a window edge | Resize the window |

## Configuration

Ferrite stores settings at `$XDG_CONFIG_HOME/ferrite/config`, or
`~/.config/ferrite/config` when `XDG_CONFIG_HOME` is unset.

The default shell can be changed through **Settings** in the command palette.
If no shell is configured, Ferrite uses `$SHELL`, then `/bin/sh`.

The optional bundled FiraCode Nerd Font is distributed under the SIL Open Font
License 1.1. See [FiraCode-OFL.txt](assets/FiraCode-OFL.txt).

## Development

### Prerequisites

- Rust and Cargo
- Linux development tools and libraries required by the dependencies in
  [Cargo.toml](Cargo.toml)

### Build and run

```sh
cargo run
```

Create an optimized build:

```sh
cargo build --release
```

Run the standard Rust checks:

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

### Desktop integration

To install a per-user desktop entry and icon, build the release binary and run:

```sh
cargo build --release
./scripts/install-user-desktop.sh
```

This is useful for Wayland and KDE app-icon matching.

## Contributing

Contributions are welcome. Before submitting a pull request:

1. Create a focused, self-contained change.
2. Run `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
   and `cargo test`.
3. Describe the behavior changed and include screenshots for visual changes.

For bug reports and feature requests, open a
[GitHub issue](https://github.com/Insomnia-Core/Ferrite/issues).
