# Ferrite

Ferrite is a small Rust-based graphical terminal emulator.

## Features

- Opens the configured default shell (or falls back to `$SHELL` / `/bin/sh`)
  inside a pseudo-terminal.
- Accepts text, common control keys, arrow/navigation keys, `Ctrl+Arrow`
  word-by-word navigation, and `Alt+Backspace` / `Alt+Delete` word deletion.
- Renders ANSI/VT-style text in the system monospace font by default, with
  discovered fonts selectable from the Command Palette. Bundled FiraCode Nerd
  Font Mono remains available as an optional font and glyph fallback.
- Resizes the terminal grid and PTY when the window is resized or font size
  changes.
- Uses a borderless window with true anti-aliased transparent rounded corners
  (flat when maximized or fullscreen), invisible edge resize handles, and one
  character's width of padding on all sides. Hover over the top-right corner
  to reveal the window controls in a fading overlay.
- Supports scrollable terminal history with an interactive scrollbar, mouse
  wheel scrolling, `Shift+PageUp`/`Shift+PageDown`/`Shift+Home`/`Shift+End`,
  and alternate screen buffers (`?47`/`?1047`/`?1049`).
- Selects visible terminal text by dragging with the left mouse button; double
  click selects a word. Right click copies a selection, or pastes clipboard text
  when nothing is selected. Hold Shift while dragging to select when a terminal
  app captures mouse input.
- `Ctrl+C` copies selected text and clears the selection. With no selection it
  sends the usual terminal interrupt. `Ctrl+V` pastes clipboard text.
- Provides a `Ctrl+Shift+P` Command Palette exposing Theme (9 built-in themes
  and corner radius), Font (family, size, line height), Scrolling (scrollback
  limit, wheel speed, scroll-on-output/input, scrollbar visibility, clear/jump
  actions), and Window (default size presets, width, height, capture current
  size, default shell) settings, persisted to `$XDG_CONFIG_HOME/ferrite/config`
  or `~/.config/ferrite/config`.
- Supports quick font zoom with `Ctrl+=` / `Ctrl+-` / `Ctrl+0`.
- Supports basic xterm mouse reporting (1000/1002/1003 with SGR 1006).

Double-click the top padding to maximize/restore. Press `Super+Shift+F` to toggle
native borderless fullscreen.

This is a lightweight terminal emulator and does not yet provide full Unicode
font shaping.

The optional bundled FiraCode Nerd Font is distributed under the SIL Open Font
License 1.1; see `assets/FiraCode-OFL.txt`.

## Development

```sh
cargo run
```

The default shell can be set in settings / the Command Palette, falling back
to `$SHELL` or `/bin/sh`.

To install a per-user desktop entry and icon (needed for app-icon matching on
Wayland/KDE), build the release binary and run:

```sh
cargo build --release
./scripts/install-user-desktop.sh
```
