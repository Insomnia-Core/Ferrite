# Termite

Termite is a small Rust-based graphical terminal emulator.

## Features

- Opens the shell from `$SHELL` (or `/bin/sh`) inside a pseudo-terminal.
- Accepts text, common control keys, and arrow/navigation keys.
- Renders ANSI/VT-style text with the bundled Fira Code monospace font at 20 px.
- Resizes the terminal grid and PTY when the window is resized.

This is an early MVP, not a complete xterm-compatible terminal. It does not yet
provide scrollback, mouse reporting, alternate screen buffers, or full Unicode
font shaping.

The bundled Fira Code font is distributed under the SIL Open Font License 1.1;
see `assets/FiraCode-OFL.txt`.

## Development

```sh
cargo run
```

The shell is selected from `$SHELL`, falling back to `/bin/sh`.
