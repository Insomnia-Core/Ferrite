use vte::{Params, Parser, Perform};

use crate::settings::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermColor {
    DefaultFg,
    DefaultBg,
    Ansi(u8),
    Indexed(u8),
    Rgb(u8, u8, u8),
}

impl TermColor {
    pub fn resolve(self, theme: &Theme, bold: bool) -> u32 {
        match self {
            Self::DefaultFg => {
                if bold {
                    brighten(theme.fg)
                } else {
                    theme.fg
                }
            }
            Self::DefaultBg => theme.bg,
            Self::Ansi(index) => {
                if bold && index < 8 {
                    theme.ansi[(index + 8) as usize]
                } else {
                    theme.ansi[(index as usize).min(15)]
                }
            }
            Self::Indexed(index) => color_256(u16::from(index), theme),
            Self::Rgb(red, green, blue) => rgb(u16::from(red), u16::from(green), u16::from(blue)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: TermColor::DefaultFg,
            bg: TermColor::DefaultBg,
            bold: false,
        }
    }
}

pub struct Terminal {
    parser: Parser,
    screen: Screen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseModes {
    pub button_press: bool,
    pub button_motion: bool,
    pub any_motion: bool,
    pub sgr_encoding: bool,
}

impl MouseModes {
    pub fn enabled(self) -> bool {
        self.button_press || self.button_motion || self.any_motion
    }

    pub fn reports_motion(self, button_down: bool) -> bool {
        self.any_motion || (self.button_motion && button_down)
    }
}

impl Terminal {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            parser: Parser::new(),
            screen: Screen::new(cols, rows),
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.parser.advance(&mut self.screen, *byte);
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.screen.resize(cols, rows);
    }

    pub fn cols(&self) -> usize {
        self.screen.cols
    }

    pub fn rows(&self) -> usize {
        self.screen.rows
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.screen.cursor_x, self.screen.cursor_y)
    }

    pub fn cell(&self, col: usize, row: usize) -> Cell {
        self.screen.cells[row * self.screen.cols + col]
    }

    pub fn mouse_modes(&self) -> MouseModes {
        self.screen.mouse_modes
    }
}

struct Screen {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
    cursor_x: usize,
    cursor_y: usize,
    saved_cursor: (usize, usize),
    wrap_pending: bool,
    foreground: TermColor,
    background: TermColor,
    bold: bool,
    mouse_modes: MouseModes,
}

impl Screen {
    fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cols,
            rows,
            cells: vec![Cell::default(); cols * rows],
            cursor_x: 0,
            cursor_y: 0,
            saved_cursor: (0, 0),
            wrap_pending: false,
            foreground: TermColor::DefaultFg,
            background: TermColor::DefaultBg,
            bold: false,
            mouse_modes: MouseModes::default(),
        }
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }

        let mut cells = vec![self.blank_cell(); cols * rows];
        let copy_cols = cols.min(self.cols);
        let copy_rows = rows.min(self.rows);
        for row in 0..copy_rows {
            let old_start = row * self.cols;
            let new_start = row * cols;
            cells[new_start..new_start + copy_cols]
                .copy_from_slice(&self.cells[old_start..old_start + copy_cols]);
        }

        self.cols = cols;
        self.rows = rows;
        self.cells = cells;
        self.cursor_x = self.cursor_x.min(cols - 1);
        self.cursor_y = self.cursor_y.min(rows - 1);
        self.saved_cursor.0 = self.saved_cursor.0.min(cols - 1);
        self.saved_cursor.1 = self.saved_cursor.1.min(rows - 1);
        self.wrap_pending = false;
    }

    fn blank_cell(&self) -> Cell {
        Cell {
            ch: ' ',
            fg: self.foreground,
            bg: self.background,
            bold: self.bold,
        }
    }

    fn clear_line_range(&mut self, row: usize, start: usize, end: usize) {
        let blank = self.blank_cell();
        let start = start.min(self.cols);
        let end = end.min(self.cols);
        if start < end {
            self.cells[row * self.cols + start..row * self.cols + end].fill(blank);
        }
    }

    fn clear_screen_range(&mut self, start: usize, end: usize) {
        let blank = self.blank_cell();
        let len = self.cells.len();
        self.cells[start.min(len)..end.min(len)].fill(blank);
    }

    fn line_feed(&mut self) {
        self.wrap_pending = false;
        if self.cursor_y + 1 < self.rows {
            self.cursor_y += 1;
        } else {
            self.scroll_up();
        }
    }

    fn scroll_up(&mut self) {
        if self.rows > 1 {
            self.cells.copy_within(self.cols.., 0);
        }
        let blank = self.blank_cell();
        let last_row = (self.rows - 1) * self.cols;
        self.cells[last_row..].fill(blank);
    }

    fn print_char(&mut self, ch: char) {
        if self.wrap_pending {
            self.cursor_x = 0;
            self.line_feed();
        }
        let index = self.cursor_y * self.cols + self.cursor_x;
        self.cells[index] = Cell {
            ch,
            fg: self.foreground,
            bg: self.background,
            bold: self.bold,
        };
        if self.cursor_x + 1 == self.cols {
            self.wrap_pending = true;
        } else {
            self.cursor_x += 1;
        }
    }

    fn move_cursor(&mut self, x: usize, y: usize) {
        self.cursor_x = x.min(self.cols - 1);
        self.cursor_y = y.min(self.rows - 1);
        self.wrap_pending = false;
    }

    fn params(params: &Params) -> Vec<u16> {
        let values = params
            .iter()
            .map(|subparams| subparams.first().copied().unwrap_or(0))
            .collect::<Vec<_>>();
        if values.is_empty() {
            vec![0]
        } else {
            values
        }
    }

    fn param_or(params: &[u16], index: usize, default: usize) -> usize {
        params
            .get(index)
            .copied()
            .filter(|value| *value != 0)
            .map(usize::from)
            .unwrap_or(default)
    }

    fn set_sgr(&mut self, params: &[u16]) {
        let mut index = 0;
        while index < params.len() {
            match params[index] {
                0 => {
                    self.foreground = TermColor::DefaultFg;
                    self.background = TermColor::DefaultBg;
                    self.bold = false;
                }
                1 => self.bold = true,
                22 => self.bold = false,
                30..=37 => self.foreground = TermColor::Ansi((params[index] - 30) as u8),
                39 => self.foreground = TermColor::DefaultFg,
                40..=47 => self.background = TermColor::Ansi((params[index] - 40) as u8),
                49 => self.background = TermColor::DefaultBg,
                90..=97 => self.foreground = TermColor::Ansi((params[index] - 90 + 8) as u8),
                100..=107 => self.background = TermColor::Ansi((params[index] - 100 + 8) as u8),
                38 | 48 if params.get(index + 1) == Some(&5) => {
                    if let Some(color) = params.get(index + 2).copied() {
                        let color = TermColor::Indexed(color.min(255) as u8);
                        if params[index] == 38 {
                            self.foreground = color;
                        } else {
                            self.background = color;
                        }
                        index += 2;
                    }
                }
                38 | 48 if params.get(index + 1) == Some(&2) => {
                    if let (Some(red), Some(green), Some(blue)) = (
                        params.get(index + 2),
                        params.get(index + 3),
                        params.get(index + 4),
                    ) {
                        let color = TermColor::Rgb(
                            (*red).min(255) as u8,
                            (*green).min(255) as u8,
                            (*blue).min(255) as u8,
                        );
                        if params[index] == 38 {
                            self.foreground = color;
                        } else {
                            self.background = color;
                        }
                        index += 4;
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }

    fn erase_display(&mut self, mode: usize) {
        let cursor = self.cursor_y * self.cols + self.cursor_x;
        match mode {
            0 => self.clear_screen_range(cursor, self.cells.len()),
            1 => self.clear_screen_range(0, cursor + 1),
            2 | 3 => self.clear_screen_range(0, self.cells.len()),
            _ => {}
        }
    }

    fn erase_line(&mut self, mode: usize) {
        match mode {
            0 => self.clear_line_range(self.cursor_y, self.cursor_x, self.cols),
            1 => self.clear_line_range(self.cursor_y, 0, self.cursor_x + 1),
            2 => self.clear_line_range(self.cursor_y, 0, self.cols),
            _ => {}
        }
    }
}

impl Perform for Screen {
    fn print(&mut self, ch: char) {
        self.print_char(ch);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' | 0x0b | 0x0c => self.line_feed(),
            b'\r' => {
                self.cursor_x = 0;
                self.wrap_pending = false;
            }
            b'\x08' => {
                self.cursor_x = self.cursor_x.saturating_sub(1);
                self.wrap_pending = false;
            }
            b'\t' => {
                let next_tab = ((self.cursor_x / 8) + 1) * 8;
                self.cursor_x = next_tab.min(self.cols - 1);
                self.wrap_pending = false;
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if ignore {
            return;
        }
        let params = Self::params(params);
        if intermediates.contains(&b'?') && matches!(action, 'h' | 'l') {
            let enabled = action == 'h';
            for mode in &params {
                match mode {
                    1000 => self.mouse_modes.button_press = enabled,
                    1002 => self.mouse_modes.button_motion = enabled,
                    1003 => self.mouse_modes.any_motion = enabled,
                    1006 => self.mouse_modes.sgr_encoding = enabled,
                    _ => {}
                }
            }
        }
        match action {
            'A' => self.move_cursor(
                self.cursor_x,
                self.cursor_y.saturating_sub(Self::param_or(&params, 0, 1)),
            ),
            'B' => self.move_cursor(
                self.cursor_x,
                (self.cursor_y + Self::param_or(&params, 0, 1)).min(self.rows - 1),
            ),
            'C' => self.move_cursor(
                (self.cursor_x + Self::param_or(&params, 0, 1)).min(self.cols - 1),
                self.cursor_y,
            ),
            'D' => self.move_cursor(
                self.cursor_x.saturating_sub(Self::param_or(&params, 0, 1)),
                self.cursor_y,
            ),
            'E' => self.move_cursor(
                0,
                (self.cursor_y + Self::param_or(&params, 0, 1)).min(self.rows - 1),
            ),
            'F' => self.move_cursor(
                0,
                self.cursor_y.saturating_sub(Self::param_or(&params, 0, 1)),
            ),
            'G' | '`' => self.move_cursor(
                Self::param_or(&params, 0, 1).saturating_sub(1),
                self.cursor_y,
            ),
            'd' => self.move_cursor(
                self.cursor_x,
                Self::param_or(&params, 0, 1).saturating_sub(1),
            ),
            'H' | 'f' => self.move_cursor(
                Self::param_or(&params, 1, 1).saturating_sub(1),
                Self::param_or(&params, 0, 1).saturating_sub(1),
            ),
            'J' => self.erase_display(Self::param_or(&params, 0, 0)),
            'K' => self.erase_line(Self::param_or(&params, 0, 0)),
            'm' => self.set_sgr(&params),
            's' => self.saved_cursor = (self.cursor_x, self.cursor_y),
            'u' => self.move_cursor(self.saved_cursor.0, self.saved_cursor.1),
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], ignore: bool, byte: u8) {
        if ignore {
            return;
        }
        match byte {
            b'7' => self.saved_cursor = (self.cursor_x, self.cursor_y),
            b'8' => self.move_cursor(self.saved_cursor.0, self.saved_cursor.1),
            b'D' => self.line_feed(),
            b'E' => {
                self.cursor_x = 0;
                self.line_feed();
            }
            b'c' => {
                self.cells.fill(Cell::default());
                self.cursor_x = 0;
                self.cursor_y = 0;
                self.wrap_pending = false;
                self.foreground = TermColor::DefaultFg;
                self.background = TermColor::DefaultBg;
                self.bold = false;
            }
            _ => {}
        }
    }
}

fn color_256(index: u16, theme: &Theme) -> u32 {
    match index {
        0..=15 => theme.ansi[index as usize],
        16..=231 => {
            let index = index - 16;
            let red = index / 36;
            let green = (index % 36) / 6;
            let blue = index % 6;
            rgb(
                cube_component(red),
                cube_component(green),
                cube_component(blue),
            )
        }
        232..=255 => {
            let gray = 8 + (index - 232) * 10;
            rgb(gray, gray, gray)
        }
        _ => 0,
    }
}

fn cube_component(value: u16) -> u16 {
    if value == 0 {
        0
    } else {
        55 + value * 40
    }
}

fn rgb(red: u16, green: u16, blue: u16) -> u32 {
    (u32::from(red.min(255)) << 16) | (u32::from(green.min(255)) << 8) | u32::from(blue.min(255))
}

fn brighten(color: u32) -> u32 {
    let red = ((color >> 16) & 0xff).saturating_add(48).min(255);
    let green = ((color >> 8) & 0xff).saturating_add(48).min(255);
    let blue = (color & 0xff).saturating_add(48).min(255);
    (red << 16) | (green << 8) | blue
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::THEMES;

    #[test]
    fn prints_text_and_applies_ansi_colors() {
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"\x1b[31mR\x1b[0mN");
        let default_theme = &THEMES[0];

        assert_eq!(terminal.cell(0, 0).ch, 'R');
        assert_eq!(terminal.cell(0, 0).fg, TermColor::Ansi(1));
        assert_eq!(
            terminal.cell(0, 0).fg.resolve(default_theme, false),
            default_theme.ansi[1]
        );
        assert_eq!(terminal.cell(1, 0).ch, 'N');
        assert_eq!(terminal.cell(1, 0).fg, TermColor::DefaultFg);
        assert_eq!(
            terminal.cell(1, 0).fg.resolve(default_theme, false),
            default_theme.fg
        );
    }

    #[test]
    fn positions_cursor_and_erases_a_line() {
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"abcdef\x1b[1;3H\x1b[K");

        assert_eq!(terminal.cell(0, 0).ch, 'a');
        assert_eq!(terminal.cell(1, 0).ch, 'b');
        assert_eq!(terminal.cell(2, 0).ch, ' ');
        assert_eq!(terminal.cursor(), (2, 0));
    }

    #[test]
    fn wraps_and_scrolls_when_the_grid_fills() {
        let mut terminal = Terminal::new(3, 2);
        terminal.feed(b"abcdefg");

        assert_eq!(terminal.cell(0, 0).ch, 'd');
        assert_eq!(terminal.cell(1, 0).ch, 'e');
        assert_eq!(terminal.cell(2, 0).ch, 'f');
        assert_eq!(terminal.cell(0, 1).ch, 'g');
    }

    #[test]
    fn resize_preserves_visible_cells_and_clamps_cursor() {
        let mut terminal = Terminal::new(4, 2);
        terminal.feed(b"test");
        terminal.resize(2, 1);

        assert_eq!(terminal.cell(0, 0).ch, 't');
        assert_eq!(terminal.cell(1, 0).ch, 'e');
        assert_eq!(terminal.cursor(), (1, 0));
    }

    #[test]
    fn parses_extended_colors() {
        let mut terminal = Terminal::new(4, 1);
        terminal.feed(b"\x1b[38;2;12;34;56mX");

        assert_eq!(terminal.cell(0, 0).fg, TermColor::Rgb(12, 34, 56));
        assert_eq!(terminal.cell(0, 0).fg.resolve(&THEMES[0], false), 0x0c2238);
    }

    #[test]
    fn tracks_private_mouse_reporting_modes() {
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"\x1b[?1000;1006h");
        assert_eq!(
            terminal.mouse_modes(),
            MouseModes {
                button_press: true,
                button_motion: false,
                any_motion: false,
                sgr_encoding: true,
            }
        );

        terminal.feed(b"\x1b[?1000l");
        assert!(!terminal.mouse_modes().enabled());
        assert!(terminal.mouse_modes().sgr_encoding);
    }
}
