use std::collections::VecDeque;
use std::ops::Range;

use vte::{Params, Parser, Perform};

use crate::selection::{CellPosition, SelectionRange};
use crate::settings::Theme;

const DEFAULT_SCROLLBACK_LIMIT: usize = 5000;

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

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        for byte in bytes {
            self.parser.advance(&mut self.screen, *byte);
        }
        std::mem::take(&mut self.screen.replies)
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.screen.resize(cols, rows);
    }

    pub fn take_directory(&mut self) -> Option<std::path::PathBuf> {
        self.screen.directory.take()
    }

    pub fn find(
        &mut self,
        query: &str,
        previous: Option<SelectionRange>,
        backwards: bool,
    ) -> Option<(SelectionRange, usize, usize)> {
        if query.is_empty() {
            return None;
        }
        let start = self.screen.buffer_top();
        let mut matches = Vec::new();
        let history = if self.in_alt_screen() {
            0
        } else {
            self.scrollback_len()
        };
        let needle: Vec<char> = query.chars().collect();
        if needle.len() > self.cols() {
            return None;
        }
        let mut fallback = None;
        let mut chosen = None;
        let mut count = 0;
        for row in 0..history + self.rows() {
            matches.clear();
            matches.extend((0..self.cols()).map(|col| self.screen.buffer_cell(col, row).ch));
            for (col, cells) in matches.windows(needle.len()).enumerate() {
                if cells != needle {
                    continue;
                }
                let first = CellPosition {
                    col,
                    row: start + row,
                };
                let last = CellPosition {
                    col: col + needle.len() - 1,
                    ..first
                };
                count += 1;
                let entry = (SelectionRange::new(first, last), count);
                let beyond = previous.is_none_or(|range| {
                    let pos = (first.row, first.col);
                    let previous = (range.start.row, range.start.col);
                    if backwards {
                        pos < previous
                    } else {
                        pos > previous
                    }
                });
                if fallback.is_none() || backwards {
                    fallback = Some(entry);
                }
                if beyond && (chosen.is_none() || backwards) {
                    chosen = Some(entry);
                }
            }
        }
        let (range, index) = chosen.or(fallback)?;
        self.reveal_row(range.start.row);
        Some((range, index, count))
    }

    fn reveal_row(&mut self, row: usize) {
        let top = self.screen.viewport_top();
        if row < top || row >= top + self.rows() {
            let offset = (self.screen.buffer_top() + self.scrollback_len()).saturating_sub(row);
            self.set_scroll_offset(offset);
        }
    }

    pub fn jump_to_prompt(&mut self, backwards: bool) {
        if self.in_alt_screen() {
            return;
        }
        let top = self.screen.viewport_top();
        let first = self.screen.buffer_top();
        let row = if backwards {
            self.screen
                .prompts
                .iter()
                .rev()
                .copied()
                .find(|&row| row >= first && row < top)
        } else {
            self.screen.prompts.iter().copied().find(|&row| row > top)
        };
        if let Some(row) = row {
            self.set_scroll_offset((first + self.scrollback_len()).saturating_sub(row));
        } else if !backwards {
            self.scroll_to_bottom();
        }
    }

    pub fn open_target(
        &self,
        cell: CellPosition,
        directory: Option<&std::path::Path>,
    ) -> Option<std::ffi::OsString> {
        let row: Vec<char> = (0..self.cols())
            .map(|col| self.visible_cell(col, cell.row).ch)
            .collect();
        let separator = |ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`');
        if separator(*row.get(cell.col)?) {
            return None;
        }
        let first = row[..cell.col]
            .iter()
            .rposition(|&ch| separator(ch))
            .map_or(0, |n| n + 1);
        let end = row[cell.col..]
            .iter()
            .position(|&ch| separator(ch))
            .map_or(row.len(), |n| cell.col + n);
        let token: String = row[first..end].iter().collect();
        let trimmed = token
            .trim_start_matches(['(', '[', '{'])
            .trim_end_matches(['.', ',', ';', ')', ']', '}']);
        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
            return Some(trimmed.into());
        }
        use std::path::Path;
        let target = [token.as_str(), trimmed]
            .into_iter()
            .filter(|value| !value.is_empty())
            .find_map(|value| {
                let path = Path::new(value);
                let candidate = if path.is_absolute() {
                    path.to_path_buf()
                } else if let Ok(relative) = path.strip_prefix("~") {
                    std::path::PathBuf::from(std::env::var_os("HOME")?).join(relative)
                } else {
                    directory?.join(path)
                };
                candidate
                    .canonicalize()
                    .ok()
                    .map(|absolute| absolute.into_os_string())
            });
        target
    }

    pub fn cols(&self) -> usize {
        self.screen.cols
    }

    pub fn rows(&self) -> usize {
        self.screen.rows
    }

    #[cfg(test)]
    pub fn cursor(&self) -> (usize, usize) {
        (self.screen.cursor_x, self.screen.cursor_y)
    }

    #[cfg(test)]
    pub fn cell(&self, col: usize, row: usize) -> Cell {
        self.screen.cells[row * self.screen.cols + col]
    }

    pub fn visible_cell(&self, col: usize, row: usize) -> Cell {
        self.screen.visible_cell(col, row)
    }

    pub fn visible_cursor(&self) -> Option<(usize, usize)> {
        self.screen.visible_cursor()
    }

    pub fn scroll_lines(&mut self, delta: isize) {
        self.screen.scroll_lines(delta);
    }

    pub fn scroll_to_top(&mut self) {
        self.screen.scroll_to_top();
    }

    pub fn scroll_to_bottom(&mut self) {
        self.screen.scroll_offset = 0;
    }

    pub fn set_scroll_offset(&mut self, offset: usize) {
        self.screen.set_scroll_offset(offset);
    }

    pub fn clear_scrollback(&mut self) {
        self.screen.clear_scrollback();
    }

    pub fn scroll_offset(&self) -> usize {
        self.screen.scroll_offset
    }

    pub fn scrollback_len(&self) -> usize {
        self.screen.scrollback.len()
    }

    pub fn is_scrolled(&self) -> bool {
        self.screen.scroll_offset > 0
    }

    pub fn in_alt_screen(&self) -> bool {
        self.screen.alt_screen.is_some()
    }

    pub fn set_scrollback_limit(&mut self, limit: usize) {
        self.screen.set_scrollback_limit(limit);
    }

    pub fn set_scroll_on_output(&mut self, enabled: bool) {
        self.screen.scroll_on_output = enabled;
    }

    pub fn mouse_modes(&self) -> MouseModes {
        self.screen.mouse_modes
    }

    pub fn bracketed_paste_enabled(&self) -> bool {
        self.screen.bracketed_paste
    }

    pub fn buffer_position(&self, cell: CellPosition) -> CellPosition {
        CellPosition {
            row: cell.row + self.screen.viewport_top(),
            ..cell
        }
    }

    pub fn visible_selection(&self, range: SelectionRange) -> Option<SelectionRange> {
        let top = self.screen.viewport_top();
        let mut visible = range.clip_rows(top..top + self.rows(), self.cols())?;
        visible.start.row -= top;
        visible.end.row -= top;
        Some(visible)
    }

    #[cfg(target_os = "macos")]
    pub fn visible_text(&self) -> String {
        self.selected_text(SelectionRange::new(
            self.buffer_position(CellPosition { col: 0, row: 0 }),
            self.buffer_position(CellPosition {
                col: self.cols() - 1,
                row: self.rows() - 1,
            }),
        ))
    }

    #[cfg(target_os = "macos")]
    pub fn all_text_range(&self) -> SelectionRange {
        let first = self.screen.buffer_top();
        let history = if self.in_alt_screen() {
            0
        } else {
            self.scrollback_len()
        };
        SelectionRange::new(
            CellPosition { col: 0, row: first },
            CellPosition {
                col: self.cols() - 1,
                row: first + history + self.rows() - 1,
            },
        )
    }

    pub fn selected_text(&self, range: SelectionRange) -> String {
        let start = self.screen.buffer_top();
        let history = if self.in_alt_screen() {
            0
        } else {
            self.scrollback_len()
        };
        let Some(range) = range.clip_rows(start..start + history + self.rows(), self.cols()) else {
            return String::new();
        };
        let start_col = range.start.col.min(self.cols() - 1);
        let end_col = range.end.col.min(self.cols() - 1);
        let mut output = String::new();

        for row in range.start.row..=range.end.row {
            let first_col = if row == range.start.row { start_col } else { 0 };
            let last_col = if row == range.end.row {
                end_col
            } else {
                self.screen.cols - 1
            };
            let mut line = (first_col..=last_col)
                .map(|col| self.screen.buffer_cell(col, row - start).ch)
                .collect::<String>();
            while line.ends_with(' ') {
                line.pop();
            }
            output.push_str(&line);
            if row < range.end.row {
                output.push('\n');
            }
        }

        output
    }

    pub fn word_range_at(&self, position: CellPosition) -> Option<SelectionRange> {
        if position.col >= self.screen.cols || position.row >= self.screen.rows {
            return None;
        }
        let is_word = |col| {
            let ch = self.screen.visible_cell(col, position.row).ch;
            ch.is_alphanumeric() || ch == '_'
        };
        if !is_word(position.col) {
            return None;
        }

        let mut start_col = position.col;
        while start_col > 0 && is_word(start_col - 1) {
            start_col -= 1;
        }
        let mut end_col = position.col;
        while end_col + 1 < self.screen.cols && is_word(end_col + 1) {
            end_col += 1;
        }
        Some(SelectionRange::new(
            self.buffer_position(CellPosition {
                col: start_col,
                row: position.row,
            }),
            self.buffer_position(CellPosition {
                col: end_col,
                row: position.row,
            }),
        ))
    }
}

struct SavedScreen {
    cells: Vec<Cell>,
    cols: usize,
    rows: usize,
    cursor_x: usize,
    cursor_y: usize,
    saved_cursor: (usize, usize),
    wrap_pending: bool,
    scroll_region: Range<usize>,
}

struct Screen {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
    cursor_x: usize,
    cursor_y: usize,
    saved_cursor: (usize, usize),
    cursor_visible: bool,
    wrap_pending: bool,
    replies: Vec<u8>,
    foreground: TermColor,
    background: TermColor,
    bold: bool,
    mouse_modes: MouseModes,
    bracketed_paste: bool,
    scrollback: VecDeque<Vec<Cell>>,
    // Keep buffer row numbers stable when old scrollback lines are dropped.
    history_start: usize,
    scrollback_limit: usize,
    scroll_offset: usize,
    scroll_on_output: bool,
    scroll_region: Range<usize>,
    alt_screen: Option<SavedScreen>,
    directory: Option<std::path::PathBuf>,
    prompts: VecDeque<usize>,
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
            cursor_visible: true,
            wrap_pending: false,
            replies: Vec::new(),
            foreground: TermColor::DefaultFg,
            background: TermColor::DefaultBg,
            bold: false,
            mouse_modes: MouseModes::default(),
            bracketed_paste: false,
            scrollback: VecDeque::new(),
            history_start: 0,
            scrollback_limit: DEFAULT_SCROLLBACK_LIMIT,
            scroll_offset: 0,
            scroll_on_output: false,
            scroll_region: 0..rows,
            alt_screen: None,
            directory: None,
            prompts: VecDeque::new(),
        }
    }

    fn visible_cell(&self, col: usize, row: usize) -> Cell {
        if self.alt_screen.is_some() || self.scroll_offset == 0 {
            return self.cells[row * self.cols + col];
        }
        self.buffer_cell(col, self.scrollback.len() - self.scroll_offset + row)
    }

    fn buffer_top(&self) -> usize {
        if self.alt_screen.is_some() {
            0
        } else {
            self.history_start
        }
    }

    fn viewport_top(&self) -> usize {
        if self.alt_screen.is_some() {
            0
        } else {
            self.history_start + self.scrollback.len() - self.scroll_offset
        }
    }

    fn buffer_cell(&self, col: usize, row: usize) -> Cell {
        if self.alt_screen.is_some() {
            return self.cells[row * self.cols + col];
        }
        if row < self.scrollback.len() {
            self.scrollback[row].get(col).copied().unwrap_or_default()
        } else {
            let live_row = row - self.scrollback.len();
            self.cells[live_row * self.cols + col]
        }
    }

    fn visible_cursor(&self) -> Option<(usize, usize)> {
        if !self.cursor_visible {
            return None;
        }
        let offset = if self.alt_screen.is_some() {
            0
        } else {
            self.scroll_offset
        };
        let y = self.cursor_y + offset;
        if y < self.rows {
            Some((self.cursor_x, y))
        } else {
            None
        }
    }

    fn scroll_lines(&mut self, delta: isize) {
        if self.alt_screen.is_some() {
            return;
        }
        if delta > 0 {
            self.scroll_offset = self
                .scroll_offset
                .saturating_add(delta as usize)
                .min(self.scrollback.len());
        } else if delta < 0 {
            self.scroll_offset = self.scroll_offset.saturating_sub(delta.unsigned_abs());
        }
    }

    fn scroll_to_top(&mut self) {
        if self.alt_screen.is_none() {
            self.scroll_offset = self.scrollback.len();
        }
    }

    fn set_scroll_offset(&mut self, offset: usize) {
        if self.alt_screen.is_none() {
            self.scroll_offset = offset.min(self.scrollback.len());
        }
    }

    fn clear_scrollback(&mut self) {
        self.history_start += self.scrollback.len();
        self.scrollback.clear();
        self.scroll_offset = 0;
    }

    fn set_scrollback_limit(&mut self, limit: usize) {
        self.scrollback_limit = limit;
        while self.scrollback.len() > limit {
            self.scrollback.pop_front();
            self.history_start += 1;
        }
        self.scroll_offset = self.scroll_offset.min(self.scrollback.len());
    }

    fn push_scrollback_row(&mut self, row: usize) {
        if self.scrollback_limit == 0 {
            self.history_start += 1;
            return;
        }
        let start = row * self.cols;
        self.scrollback
            .push_back(self.cells[start..start + self.cols].to_vec());
        if self.scrollback.len() > self.scrollback_limit {
            self.scrollback.pop_front();
            self.history_start += 1;
        }
    }

    fn enter_alt_screen(&mut self) {
        if self.alt_screen.is_some() {
            return;
        }
        let saved_cells = std::mem::replace(
            &mut self.cells,
            vec![Cell::default(); self.cols * self.rows],
        );
        self.alt_screen = Some(SavedScreen {
            cells: saved_cells,
            cols: self.cols,
            rows: self.rows,
            cursor_x: self.cursor_x,
            cursor_y: self.cursor_y,
            saved_cursor: self.saved_cursor,
            wrap_pending: self.wrap_pending,
            scroll_region: std::mem::replace(&mut self.scroll_region, 0..self.rows),
        });
        self.cursor_x = 0;
        self.cursor_y = 0;
        self.wrap_pending = false;
        self.scroll_offset = 0;
    }

    fn leave_alt_screen(&mut self) {
        let Some(saved) = self.alt_screen.take() else {
            return;
        };
        let target_cols = self.cols;
        let target_rows = self.rows;
        self.cols = saved.cols;
        self.rows = saved.rows;
        self.cells = saved.cells;
        self.cursor_x = saved.cursor_x;
        self.cursor_y = saved.cursor_y;
        self.saved_cursor = saved.saved_cursor;
        self.wrap_pending = saved.wrap_pending;
        self.scroll_region = saved.scroll_region;
        self.scroll_offset = 0;
        self.resize(target_cols, target_rows);
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }

        let overflow = if self.alt_screen.is_none() && rows < self.rows && self.cursor_y >= rows {
            (self.cursor_y + 1) - rows
        } else {
            0
        };
        if overflow > 0 {
            for row in 0..overflow {
                self.push_scrollback_row(row);
            }
        }

        let mut cells = vec![self.blank_cell(); cols * rows];
        let copy_cols = cols.min(self.cols);
        let copy_rows = rows.min(self.rows.saturating_sub(overflow));
        for row in 0..copy_rows {
            let old_start = (row + overflow) * self.cols;
            let new_start = row * cols;
            cells[new_start..new_start + copy_cols]
                .copy_from_slice(&self.cells[old_start..old_start + copy_cols]);
        }

        self.cols = cols;
        self.rows = rows;
        self.cells = cells;
        self.cursor_x = self.cursor_x.min(cols - 1);
        self.cursor_y = self.cursor_y.saturating_sub(overflow).min(rows - 1);
        self.saved_cursor.0 = self.saved_cursor.0.min(cols - 1);
        self.saved_cursor.1 = self.saved_cursor.1.min(rows - 1);
        self.wrap_pending = false;
        self.scroll_region = 0..rows;
        self.scroll_offset = self.scroll_offset.min(self.scrollback.len());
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
        if self.cursor_y + 1 == self.scroll_region.end {
            self.scroll_up();
        } else {
            self.cursor_y = (self.cursor_y + 1).min(self.rows - 1);
        }
    }

    fn scroll_up(&mut self) {
        if self.scroll_region.start == 0 && self.alt_screen.is_none() {
            self.push_scrollback_row(0);
            if self.scroll_offset > 0 {
                if self.scroll_on_output {
                    self.scroll_offset = 0;
                } else {
                    self.scroll_offset = (self.scroll_offset + 1).min(self.scrollback.len());
                }
            }
        }
        let start = self.scroll_region.start * self.cols;
        let end = self.scroll_region.end * self.cols;
        self.cells.copy_within(start + self.cols..end, start);
        let blank = self.blank_cell();
        self.cells[end - self.cols..end].fill(blank);
    }

    fn set_scroll_region(&mut self, params: &[u16]) {
        let top = Self::param_or(params, 0, 1) - 1;
        let bottom = Self::param_or(params, 1, self.rows).min(self.rows);
        if top >= bottom || (bottom - top == 1 && self.rows > 1) {
            return;
        }
        self.scroll_region = top..bottom;
        self.move_cursor(0, 0);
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
            2 => self.clear_screen_range(0, self.cells.len()),
            3 => self.clear_scrollback(),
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

    fn edit_chars(&mut self, count: usize, insert: bool) {
        let count = count.max(1).min(self.cols - self.cursor_x);
        let start = self.cursor_y * self.cols + self.cursor_x;
        let end = (self.cursor_y + 1) * self.cols;
        if insert {
            self.cells.copy_within(start..end - count, start + count);
        } else {
            self.cells.copy_within(start + count..end, start);
        }
        let blank = self.blank_cell();
        let blank_start = if insert { start } else { end - count };
        self.cells[blank_start..blank_start + count].fill(blank);
        self.wrap_pending = false;
    }

    fn erase_chars(&mut self, count: usize) {
        let end = (self.cursor_x + count.max(1)).min(self.cols);
        self.clear_line_range(self.cursor_y, self.cursor_x, end);
    }

    fn report_status(&mut self, prefix: &[u8], params: &[u16]) {
        match (prefix, params) {
            (b"", [5]) => self.replies.extend_from_slice(b"\x1b[0n"),
            (b"" | b"?", [6]) => {
                let prefix = if prefix == b"?" { "?" } else { "" };
                let row = self.cursor_y + 1;
                let col = self.cursor_x + 1;
                self.replies
                    .extend_from_slice(format!("\x1b[{prefix}{row};{col}R").as_bytes());
            }
            _ => {}
        }
    }
}

fn local_directory(uri: &[u8]) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let uri = std::str::from_utf8(uri).ok()?.strip_prefix("file://")?;
    let slash = uri.find('/')?;
    if !uri[..slash].is_empty() && !uri[..slash].eq_ignore_ascii_case("localhost") {
        return None;
    }
    let mut bytes = Vec::new();
    let mut input = uri[slash..].bytes();
    while let Some(byte) = input.next() {
        let byte = if byte == b'%' {
            (input.next()? as char).to_digit(16)? as u8 * 16
                + (input.next()? as char).to_digit(16)? as u8
        } else {
            byte
        };
        if byte == 0 {
            return None;
        }
        bytes.push(byte);
    }
    Some(std::ffi::OsString::from_vec(bytes).into())
}

impl Perform for Screen {
    fn osc_dispatch(&mut self, params: &[&[u8]], _: bool) {
        match params {
            [b"7", uri, ..] => {
                if let Some(path) = local_directory(uri) {
                    self.directory = Some(path);
                }
            }
            [b"133", b"A", ..] if self.alt_screen.is_none() => {
                let row = self.history_start + self.scrollback.len() + self.cursor_y;
                if self.prompts.back() != Some(&row) {
                    self.prompts.push_back(row);
                }
                while self.prompts.len() > 50_000
                    || self
                        .prompts
                        .front()
                        .is_some_and(|row| *row < self.history_start)
                {
                    self.prompts.pop_front();
                }
            }
            _ => {}
        }
    }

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
        if intermediates == b"?" && matches!(action, 'h' | 'l') {
            let enabled = action == 'h';
            for mode in &params {
                match mode {
                    25 => self.cursor_visible = enabled,
                    47 | 1047 | 1049 => {
                        if enabled {
                            self.enter_alt_screen();
                        } else {
                            self.leave_alt_screen();
                        }
                    }
                    1000 => self.mouse_modes.button_press = enabled,
                    1002 => self.mouse_modes.button_motion = enabled,
                    1003 => self.mouse_modes.any_motion = enabled,
                    1006 => self.mouse_modes.sgr_encoding = enabled,
                    2004 => self.bracketed_paste = enabled,
                    _ => {}
                }
            }
            return;
        }
        if action == 'n' {
            self.report_status(intermediates, &params);
            return;
        }
        if !intermediates.is_empty() {
            return;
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
            '@' => self.edit_chars(Self::param_or(&params, 0, 1), true),
            'P' => self.edit_chars(Self::param_or(&params, 0, 1), false),
            'X' => self.erase_chars(Self::param_or(&params, 0, 1)),
            'm' => self.set_sgr(&params),
            'r' => self.set_scroll_region(&params),
            's' if params == [0] => self.saved_cursor = (self.cursor_x, self.cursor_y),
            'u' if params == [0] => self.move_cursor(self.saved_cursor.0, self.saved_cursor.1),
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        if ignore || !intermediates.is_empty() {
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
                self.alt_screen = None;
                self.clear_scrollback();
                self.cells.fill(Cell::default());
                self.cursor_x = 0;
                self.cursor_y = 0;
                self.saved_cursor = (0, 0);
                self.cursor_visible = true;
                self.wrap_pending = false;
                self.scroll_region = 0..self.rows;
                self.foreground = TermColor::DefaultFg;
                self.background = TermColor::DefaultBg;
                self.bold = false;
                self.bracketed_paste = false;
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
    fn search_reveals_scrollback_and_wraps() {
        let mut terminal = Terminal::new(12, 2);
        terminal.feed(b"needle one\r\nother\r\nneedle two\r\nlast");
        let (first, index, count) = terminal.find("needle", None, false).unwrap();
        assert_eq!((index, count), (1, 2));
        assert!(terminal.visible_selection(first).is_some());
        let (second, index, _) = terminal.find("needle", Some(first), false).unwrap();
        assert_eq!(index, 2);
        assert_eq!(
            terminal.find("needle", Some(second), false).unwrap().0,
            first
        );
    }

    #[test]
    fn shell_markers_decode_local_paths_and_navigate_history() {
        let mut terminal = Terminal::new(32, 2);
        terminal.feed(b"\x1b]7;file://localhost/private/tmp/space%20here\x07");
        assert_eq!(
            terminal.take_directory().unwrap(),
            std::path::Path::new("/private/tmp/space here")
        );
        terminal.feed(b"\x1b]7;file://remote/private/tmp\x07");
        assert!(terminal.take_directory().is_none());
        terminal.feed(b"\x1b]133;A\x07first\r\noutput\r\n\x1b]133;A\x07second\r\nlast");
        terminal.jump_to_prompt(true);
        assert!(terminal.scroll_offset() > 0);
        terminal.jump_to_prompt(false);
        assert_eq!(terminal.scroll_offset(), 0);
    }

    #[test]
    fn open_target_resolves_only_web_urls_and_existing_paths() {
        let mut terminal = Terminal::new(60, 2);
        terminal.feed(b"(https://example.com/), .\r\ncustom:unknown");
        let cell = |col, row| CellPosition { col, row };
        assert_eq!(
            terminal.open_target(cell(7, 0), None).unwrap(),
            "https://example.com/"
        );
        assert!(terminal.open_target(cell(2, 1), None).is_none());
        assert!(terminal
            .open_target(cell(24, 0), Some(std::path::Path::new("/")))
            .is_some());
    }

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
    fn cursor_reports_use_live_coordinates_even_when_hidden_or_scrolled_back() {
        let mut terminal = Terminal::new(16, 5);
        terminal.feed(b"shell output\r\n\r\n\r\n\r\n\r\nprompt\r\n\x1b[?25l");
        terminal.scroll_to_top();

        assert_eq!(terminal.visible_cursor(), None);
        assert!(terminal.feed(b"\x1b[6").is_empty());
        assert_eq!(
            terminal.feed(b"n\x1b[2;4H\x1b[?6n\x1b[5n"),
            b"\x1b[5;1R\x1b[?2;4R\x1b[0n"
        );
        assert!(terminal.feed(b"\x1b[?25h").is_empty());
        terminal.scroll_to_bottom();
        assert_eq!(terminal.visible_cursor(), Some((3, 1)));
    }

    #[test]
    fn keyboard_protocol_sequences_do_not_restore_the_saved_cursor() {
        let mut terminal = Terminal::new(16, 5);
        terminal.feed(b"old output\r\nshell prompt\r\n\x1b[?1049h");
        terminal.feed(b"\x1b[>5u\x1b[?u");
        terminal.feed(b"\x1b[<1u\x1b[?1049l\x1b[>4;2m\x1b[>5u\x1b[?u\x1b[Jlogo");

        assert_eq!(terminal.cell(0, 0).ch, 'o');
        assert_eq!(terminal.cell(0, 1).ch, 's');
        assert_eq!(terminal.cell(0, 2).ch, 'l');

        terminal.feed(b"\x1b[s\x1b[H\x1b[u");
        assert_eq!(terminal.cursor(), (4, 2));
    }

    #[test]
    fn insert_delete_and_erase_characters_edit_only_the_current_line() {
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"abcdefgh\x1b[1;3H\x1b[2@");
        assert_eq!(
            (0..8).map(|x| terminal.cell(x, 0).ch).collect::<String>(),
            "ab  cdef"
        );
        terminal.feed(b"\x1b[2P");
        assert_eq!(
            (0..8).map(|x| terminal.cell(x, 0).ch).collect::<String>(),
            "abcdef  "
        );
        terminal.feed(b"\x1b[2X");
        assert_eq!(
            (0..8).map(|x| terminal.cell(x, 0).ch).collect::<String>(),
            "ab  ef  "
        );
    }

    #[test]
    fn selected_text_copies_across_rows_and_omits_trailing_padding() {
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"hello   \r\nworld   ");
        let range = SelectionRange::new(
            crate::selection::CellPosition { col: 1, row: 0 },
            crate::selection::CellPosition { col: 4, row: 1 },
        );

        assert_eq!(terminal.selected_text(range), "ello\nworld");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn menu_text_ranges_follow_viewport_and_retained_history() {
        let mut terminal = Terminal::new(6, 2);
        terminal.set_scrollback_limit(2);
        terminal.feed(b"old\r\none\r\ntwo\r\nthree\r\nfour");
        terminal.scroll_lines(1);
        assert_eq!(terminal.visible_text(), "two\nthree");
        assert_eq!(
            terminal.selected_text(terminal.all_text_range()),
            "one\ntwo\nthree\nfour"
        );
        terminal.feed(b"\x1b[?1049halt");
        assert_eq!(
            terminal.selected_text(terminal.all_text_range()),
            terminal.visible_text()
        );
        assert!(!terminal.visible_text().contains("two"));
    }

    #[test]
    fn selection_keeps_its_rows_when_scrollback_evicts_old_lines() {
        let mut terminal = Terminal::new(4, 2);
        terminal.set_scrollback_limit(2);
        terminal.feed(b"one\r\ntwo\r\ntri\r\nfour");
        terminal.scroll_to_top();
        let first = terminal.buffer_position(CellPosition { col: 1, row: 0 });
        let last = terminal.buffer_position(CellPosition { col: 1, row: 1 });
        let range = SelectionRange::new(first, last);
        terminal.scroll_to_bottom();
        assert_eq!(terminal.visible_selection(range), None);
        assert_eq!(terminal.selected_text(range), "ne\ntw");
        terminal.feed(b"\r\nfive");
        assert_eq!(terminal.selected_text(range), "tw");
        terminal.feed(b"\r\nsix");
        assert_eq!(terminal.selected_text(range), "");
    }

    #[test]
    fn word_range_at_selects_alphanumeric_and_underscore_runs() {
        let mut terminal = Terminal::new(16, 1);
        terminal.feed(b"one two_test!");

        assert_eq!(
            terminal.word_range_at(crate::selection::CellPosition { col: 7, row: 0 }),
            Some(SelectionRange::new(
                crate::selection::CellPosition { col: 4, row: 0 },
                crate::selection::CellPosition { col: 11, row: 0 },
            ))
        );
        assert!(terminal
            .word_range_at(crate::selection::CellPosition { col: 3, row: 0 })
            .is_none());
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
    fn scroll_margins_keep_the_inline_footer_out_of_the_scrolling_region() {
        let mut terminal = Terminal::new(8, 5);
        terminal.feed(b"first\r\nsecond\r\nold\r\nfooter\r\ninput");
        // An inline TUI appends its header at the bottom of the region above its input.
        terminal.feed(b"\x1b[1;3r\x1b[3;1H\r\nmini\x1b[r");

        assert_eq!(terminal.scrollback_len(), 1);
        assert_eq!(terminal.cell(0, 0).ch, 's');
        assert_eq!(terminal.cell(0, 1).ch, 'o');
        assert_eq!(terminal.cell(0, 2).ch, 'm');
        assert_eq!(terminal.cell(0, 3).ch, 'f');
        assert_eq!(terminal.cell(0, 4).ch, 'i');
        assert_eq!(terminal.cursor(), (0, 0));

        terminal.feed(b"\x1b[2;4r\x1b[5;1H\n");
        assert_eq!(terminal.cursor(), (0, 4));
        terminal.feed(b"\x1b[4;1H\nnew");
        assert_eq!(terminal.scrollback_len(), 1);
        assert_eq!(terminal.cell(0, 0).ch, 's');
        assert_eq!(terminal.cell(0, 1).ch, 'm');
        assert_eq!(terminal.cell(0, 2).ch, 'f');
        assert_eq!(terminal.cell(0, 3).ch, 'n');
        assert_eq!(terminal.cell(0, 4).ch, 'i');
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

    #[test]
    fn tracks_bracketed_paste_mode() {
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"\x1b[?2004h");
        assert!(terminal.bracketed_paste_enabled());
        terminal.feed(b"\x1b[?2004l");
        assert!(!terminal.bracketed_paste_enabled());
    }

    #[test]
    fn captures_scrollback_and_supports_visible_scrolling() {
        let mut terminal = Terminal::new(4, 2);
        terminal.set_scrollback_limit(3);
        terminal.feed(b"1111\r\n2222\r\n3333\r\n4444\r\n5555");

        // Scrollback holds 3 lines: 1111, 2222, 3333. Live holds 4444, 5555.
        assert_eq!(terminal.scrollback_len(), 3);
        assert_eq!(terminal.visible_cell(0, 0).ch, '4');
        assert_eq!(terminal.visible_cell(0, 1).ch, '5');
        assert_eq!(terminal.visible_cursor(), Some((3, 1)));

        terminal.scroll_lines(2);
        assert_eq!(terminal.scroll_offset(), 2);
        assert_eq!(terminal.visible_cell(0, 0).ch, '2');
        assert_eq!(terminal.visible_cell(0, 1).ch, '3');
        assert_eq!(terminal.visible_cursor(), None);

        // With scroll_on_output disabled, new output keeps the viewport anchored on line 2 & 3.
        terminal.feed(b"\r\n6666");
        assert_eq!(terminal.scrollback_len(), 3);
        assert_eq!(terminal.scroll_offset(), 3);
        assert_eq!(terminal.visible_cell(0, 0).ch, '2');
        assert_eq!(terminal.visible_cell(0, 1).ch, '3');

        // With scroll_on_output enabled, new output jumps back to bottom.
        terminal.set_scroll_on_output(true);
        terminal.feed(b"\r\n7777");
        assert_eq!(terminal.scroll_offset(), 0);
        assert_eq!(terminal.visible_cell(0, 0).ch, '6');
        assert_eq!(terminal.visible_cell(0, 1).ch, '7');

        // CSI 3 J clears scrollback.
        terminal.scroll_to_top();
        assert_eq!(terminal.scroll_offset(), 3);
        terminal.feed(b"\x1b[3J");
        assert_eq!(terminal.scrollback_len(), 0);
        assert_eq!(terminal.scroll_offset(), 0);
    }

    #[test]
    fn alt_screen_preserves_primary_screen_and_ignores_scrollback() {
        let mut terminal = Terminal::new(4, 2);
        terminal.feed(b"home\r\nline");
        terminal.feed(b"\x1b[?1049h");
        assert!(terminal.in_alt_screen());
        assert_eq!(terminal.visible_cell(0, 0).ch, ' ');

        terminal.feed(b"alt1\r\nalt2\r\nalt3");
        assert_eq!(terminal.scrollback_len(), 0);
        terminal.scroll_lines(1);
        assert_eq!(terminal.scroll_offset(), 0);

        terminal.feed(b"\x1b[?1049l");
        assert!(!terminal.in_alt_screen());
        assert_eq!(terminal.visible_cell(0, 0).ch, 'h');
        assert_eq!(terminal.visible_cell(0, 1).ch, 'l');
    }
}
