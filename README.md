# Termite

Termite is a small Rust-based graphical terminal emulator.

## Status

The initial MVP targets a single interactive shell with a PTY, common ANSI
control sequences, keyboard input, and window resizing.

## Development

```sh
cargo run
```

The shell is selected from `$SHELL`, falling back to `/bin/sh`.
