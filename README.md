# Termite

Termite is a small Rust-based graphical terminal emulator.

## Features

- Opens the shell from `$SHELL` (or `/bin/sh`) inside a pseudo-terminal.
- Accepts text, common control keys, and arrow/navigation keys.
- Renders ANSI/VT-style text with bundled FiraCode Nerd Font Mono at 20 px,
  including Powerline and Nerd Font icons.
- Resizes the terminal grid and PTY when the window is resized.
- Uses a borderless window with invisible edge resize handles and a reserved
  top drag strip. The top-right controls fade in on hover.
- Supports basic xterm mouse reporting (1000/1002/1003 with SGR 1006).

Double-click the top strip to maximize/restore. Press `Super+Shift+F` to toggle
native borderless fullscreen. Window transparency stays disabled because the
software surface is opaque.

This is an early MVP, not a complete xterm-compatible terminal. It does not yet
provide scrollback, text selection, alternate screen buffers, or full Unicode
font shaping.

The bundled FiraCode Nerd Font is distributed under the SIL Open Font License
1.1; see `assets/FiraCode-OFL.txt`.

## Development

```sh
cargo run
```

The shell is selected from `$SHELL`, falling back to `/bin/sh`.
