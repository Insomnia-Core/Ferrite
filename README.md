# Ferrite

Ferrite is a small, rust based terminal for Linux. It opens your usual shell in a
clean window, ready for you to type commands.

![Ferrite terminal running a simple echo command](assets/screenshot.jpg)

## Releases

**Linux:** Download the latest Linux build from the
[Ferrite releases page](https://github.com/ThenulSahansa/Ferrite/releases)
— look for the `Ferrite-<version>-x86_64.AppImage` file. Make it executable
and run it:

```sh
chmod +x Ferrite-*-x86_64.AppImage
./Ferrite-*-x86_64.AppImage
```

This needs an x86_64 Linux desktop.

Windows and macOS builds are still under development and are not available
yet.

## Features

- **Ready to use right away** — opens your usual shell automatically, so you
  can start typing commands as soon as the window appears.
- **Clean, borderless window** — soft rounded corners, with the buttons to
  minimise, maximise, and close tucked away in the top-right corner until you
  hover over them. Drag any edge of the window to resize it.
- **Colours that look right** — coloured text and formatting from your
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
- **Make it yours** — press `Ctrl+Shift+P` to change the colours (9 built-in
  themes), the font and text size, how scrolling behaves, and the window
  size. Your choices are remembered for next time.
- **Bigger or smaller text, instantly** — zoom the text in and out without
  opening any settings.
- **Mouse-friendly programs work too** — programs that read mouse clicks and
  movement inside the terminal are supported.

Ferrite is lightweight and still improving, so some complex text and symbols
may not display perfectly yet.

The optional bundled FiraCode Nerd Font is distributed under the SIL Open Font
License 1.1; see `assets/FiraCode-OFL.txt`.

## Shortcuts

### Keyboard

| Shortcut | What it does |
| --- | --- |
| `Ctrl+Shift+P` | Open (or close) the settings panel |
| `Super+Shift+F` | Switch full screen on or off |
| `Ctrl+=` or `Ctrl++` | Make the text bigger |
| `Ctrl+-` or `Ctrl+_` | Make the text smaller |
| `Ctrl+0` | Put the text back to its normal size |
| `Ctrl+C` | Copy the selected text — or, if nothing is selected, stop the current command as usual |
| `Ctrl+V` | Paste |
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
| Drag | Select text |
| Double-click text | Select a word |
| Right-click | Copy the selected text, or paste if nothing is selected |
| Hold `Shift` while dragging | Select text even when a program is using the mouse |
| Mouse wheel | Scroll through earlier output |
| Double-click the empty strip at the top | Maximise the window, or restore it |
| Hover over the top-right corner | Show the minimise, maximise, and close buttons |
| Drag a window edge | Resize the window |

Settings are saved to `$XDG_CONFIG_HOME/ferrite/config`, or
`~/.config/ferrite/config` if that variable is not set.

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

***<center>Made with ❤️</center>***
