<div align="center">
  <img src="assets/app-icon.png" alt="Ferrite app icon" width="96">

# Ferrite

**A lightweight, Rust-based terminal emulator for Linux and macOS**

[![Release](https://img.shields.io/github/v/release/Insomnia-Core/Ferrite?style=flat-square)](https://github.com/Insomnia-Core/Ferrite/releases)
</div>

Ferrite opens your usual shell in a focused window. On macOS, the compact
title bar uses the active terminal theme's background color.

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
| macOS (Apple silicon and Intel) | Supported |

## Installation

The current release is [Ferrite v1.1.1](https://github.com/Insomnia-Core/Ferrite/releases/tag/v1.1.1).

### Linux

On 64-bit Ubuntu 22.04 or newer and Debian 12 or newer, add the signed Ferrite
repository once, then install Ferrite with APT:

```sh
curl -fsSLO https://insomnia-core.github.io/Ferrite/ferrite-archive-keyring.asc
sudo install -Dm644 ferrite-archive-keyring.asc /etc/apt/keyrings/ferrite.asc
echo 'deb [arch=amd64 signed-by=/etc/apt/keyrings/ferrite.asc] https://insomnia-core.github.io/Ferrite/ stable main' |
  sudo tee /etc/apt/sources.list.d/ferrite.list >/dev/null
sudo apt update
sudo apt install ferrite
```

Open **Ferrite** from your applications menu or run `ferrite`. Updates are
delivered through APT.

For other Linux distributions or to install without administrator access, use
the per-user installer:

```sh
curl -fsSL https://raw.githubusercontent.com/Insomnia-Core/Ferrite/main/scripts/install.sh | sh
```

Then open **Ferrite** from your applications menu or run `~/.local/bin/ferrite`.
Running the installer again updates an existing installation.

To run Ferrite without installing it, download `Ferrite-1.1.1-x86_64.AppImage` from the
[latest Ferrite release](https://github.com/Insomnia-Core/Ferrite/releases/latest),
then make it executable and run it:

```sh
chmod +x Ferrite-1.1.1-x86_64.AppImage
./Ferrite-1.1.1-x86_64.AppImage
```

Ferrite requires an x86_64 Linux desktop.

### macOS

Install with Homebrew on Apple silicon or Intel:

```sh
brew tap insomnia-core/ferrite https://github.com/Insomnia-Core/Ferrite.git
brew trust --cask insomnia-core/ferrite/ferrite
brew install --cask insomnia-core/ferrite/ferrite
```

Homebrew installs Ferrite in `/Applications` by default. Choose **No** if
Ferrite offers an in-app update and run `brew upgrade --cask insomnia-core/ferrite/ferrite`
to update your Homebrew installation. The release bundles are ad hoc signed, so
macOS Gatekeeper may block the first launch.

#### Standalone installer

Install the latest release for your user account. The installer downloads the
bundle for your Mac, verifies it, and installs it in `~/Applications`:

```sh
curl -fsSL https://raw.githubusercontent.com/Insomnia-Core/Ferrite/main/scripts/install-macos.sh | sh
open "$HOME/Applications/Ferrite.app"
```

Running the same installer again updates that copy. Ferrite starts your usual
shell as a login shell when launched from Finder.

### Updates

Ferrite checks GitHub for a newer release on the first launch each day for
macOS and Linux installations outside APT. Choose **Yes** to install the update
for the next launch or **No** to skip it for the day. On macOS, Ferrite updates
the app bundle you launched; its enclosing folder must be writable by your
user. The date of the check is stored as `last_update_check` in the
[configuration file](#configuration).

## Features

- **Ready to use right away** — opens your usual shell automatically, so you
  can start typing commands as soon as the window appears.
- **Window controls** — macOS uses native traffic-light buttons in the themed
  title bar. On Linux, hover over the top-right corner for window controls.
  Drag a window edge to resize.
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
- **Make it yours** — change the colors (9 built-in themes), font and text
  size, scrolling behavior, and window size in the macOS Settings menu or Linux settings panel. Your
  choices are remembered for next time. Ferrite Dark uses a near-black background
  and a grayscale ANSI palette. Fresh macOS installs use the bundled FiraCode Nerd
  Font, which includes icons for shell prompts.
- **Bigger or smaller text, instantly** — zoom the text in and out without
  opening any settings.
- **Mouse-friendly programs work too** — programs that read mouse clicks and
  movement inside the terminal are supported.

Ferrite is still improving, so some complex text and symbols may not display
perfectly yet.

## Shortcuts

### Keyboard

| macOS | What it does |
| --- | --- |
| `Cmd+,` | Open the Settings menu |
| `Cmd+T` | Open a tab |
| `Cmd+D` / `Cmd+Shift+D` | Split right or down |
| `Cmd+]` | Focus the next pane |
| `Cmd+F` / `Cmd+G` / `Cmd+Shift+G` | Find text and move between matches |
| `Cmd+Click` | Open a URL or an existing local path |
| `Cmd+A` | Select all text, including retained scrollback |
| `Cmd+Shift+C` | Copy just the visible rows |
| `Cmd+K` | Clear scrollback while keeping the active screen |
| `Ctrl+Cmd+F` or `Cmd+Shift+F` | Toggle full screen |
| `Cmd+=` / `Cmd+-` / `Cmd+0` | Increase, decrease, or reset text size |
| `Cmd+C` / `Cmd+V` | Copy selected text or paste |
| `Ctrl+C` | Interrupt the foreground command |
| `Cmd+M` | Minimize the window |
| `Cmd+W` / `Cmd+Shift+W` | Close the focused pane or the entire window |
| `Cmd+Q` | Quit Ferrite |

| Linux | What it does |
| --- | --- |
| `Ctrl+Shift+P` | Open (or close) the settings panel |
| `Super+Shift+F` | Switch full screen on or off |
| `Ctrl+=` or `Ctrl++` | Make the text bigger |
| `Ctrl+-` or `Ctrl+_` | Make the text smaller |
| `Ctrl+0` | Put the text back to its normal size |
| `Ctrl+Shift+C` | Copy selected text |
| `Ctrl+Shift+V` | Paste |

| Both platforms | What it does |
| --- | --- |
| `Shift+PageUp` / `Shift+PageDown` | Scroll up or down a page through earlier output |
| `Shift+Home` / `Shift+End` | Jump to the oldest output, or back to the newest |
| `Ctrl+Left` / `Ctrl+Right` | Move the cursor one word at a time |
| `Alt+Backspace` / `Alt+Delete` | Delete the word behind / in front of the cursor |

`Super` is the key with the Windows (or Command) logo.

In the Linux settings panel, use `↑` / `↓` (or `Ctrl+P` / `Ctrl+N`) to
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
| Double-click the title bar (macOS) or the top inset (Linux) | Maximize the window, or restore it |
| Hover over the top-right corner (Linux) | Show the minimize, maximize, and close buttons |
| Drag a window edge | Resize the window |

## Configuration

Ferrite stores settings at `$XDG_CONFIG_HOME/ferrite/config`, or
`~/.config/ferrite/config` when `XDG_CONFIG_HOME` is unset.

On macOS, choose **Settings → Default Shell** for future sessions. Use **Window → Keep on Top** to keep Ferrite visible while working in another app. On Linux, choose the default shell in the settings panel.
If no shell is configured, Ferrite uses `$SHELL`. If it is unset, macOS uses the
account's login shell and Linux uses `/bin/sh`.

Choose **Settings → Font** on macOS or **Select Font Family** on Linux to use the bundled
JetBrainsMono Nerd Font. FiraCode Nerd Font Mono and JetBrainsMono Nerd Font
are distributed under the SIL Open Font License 1.1.
[FiraCode license](assets/FiraCode-OFL.txt) ·
[JetBrainsMono license](assets/JetBrainsMono-OFL.txt).

### macOS tabs, splits, and shell integration

Ferrite gives each pane its own shell and scrollback. New tabs and splits start
in the focused shell’s working directory. On relaunch, Ferrite restores the tabs,
split layout, and working directories with fresh shells. Scrollback and running
processes belong to the original sessions. Use **Edit → Find** to search the
focused pane, including retained scrollback. Search matches are case-sensitive.

The window title follows the current local shell directory. **View → Previous
Prompt** and **Next Prompt** use OSC 133 prompt marks emitted by your shell.
For Zsh, source [ferrite.zsh](scripts/shell-integration/ferrite.zsh) from
`~/.zshrc` using its local path. Other shells can emit the same OSC 133 A
sequence before each prompt.

## Development

### Prerequisites

- Rust and Cargo
- On Linux, the development tools and libraries required by the dependencies in
  [Cargo.toml](Cargo.toml)
- On macOS, the Xcode Command Line Tools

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

### Linux desktop integration

To install a per-user desktop entry and icon, build the release binary and run:

```sh
cargo build --release
./scripts/install-user-desktop.sh
```

This is useful for Wayland and KDE app-icon matching.

### Build the macOS app from source

```sh
./scripts/build-macos-app.sh
open target/macos/Ferrite.app
```

The script builds for the installed Rust toolchain's host architecture and ad
hoc signs the app bundle.

## Contributing

Contributions are welcome. Before submitting a pull request:

1. Create a focused, self-contained change.
2. Run `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
   and `cargo test`.
3. Describe the behavior changed and include screenshots for visual changes.

For bug reports and feature requests, open a
[GitHub issue](https://github.com/Insomnia-Core/Ferrite/issues).
