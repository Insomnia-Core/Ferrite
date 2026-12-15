# Termite

Termite is a small Rust-based graphical terminal emulator.

## Features

- Opens the shell from `$SHELL` (or `/bin/sh`) inside a pseudo-terminal.
- Accepts text, common control keys, and arrow/navigation keys.
- Renders an 8×8 bitmap font and ANSI/VT-style text colors and cursor controls.
- Resizes the terminal grid and PTY when the window is resized.

This is an early MVP, not a complete xterm-compatible terminal. It does not yet
provide scrollback, mouse reporting, alternate screen buffers, or full Unicode
font shaping.

## Development

```sh
cargo run
```

The shell is selected from `$SHELL`, falling back to `/bin/sh`.
