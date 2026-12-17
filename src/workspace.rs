use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{
    pty::{PtySession, UserEvent},
    selection::TextSelection,
    settings::Settings,
    terminal::Terminal,
    window_chrome::content_grid,
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::EventLoopProxy,
};

pub struct Pane {
    pub terminal: Terminal,
    pub session: PtySession,
    pub selection: TextSelection,
    pub directory: Option<PathBuf>,
}

#[derive(Clone, Copy)]
pub enum Axis {
    Columns,
    Rows,
}

enum Tile {
    Pane(u64),
    Split(Axis, Box<Tile>, Box<Tile>),
}

impl Tile {
    fn first(&self) -> u64 {
        match self {
            Self::Pane(id) => *id,
            Self::Split(_, a, _) => a.first(),
        }
    }

    fn split(&mut self, id: u64, new: u64, axis: Axis) -> bool {
        match self {
            Self::Pane(current) if *current == id => {
                *self = Self::Split(axis, Box::new(Self::Pane(id)), Box::new(Self::Pane(new)));
                true
            }
            Self::Pane(_) => false,
            Self::Split(_, a, b) => a.split(id, new, axis) || b.split(id, new, axis),
        }
    }

    fn remove(self, id: u64) -> Option<Self> {
        match self {
            Self::Pane(current) => (current != id).then_some(self),
            Self::Split(axis, a, b) => match (a.remove(id), b.remove(id)) {
                (Some(a), Some(b)) => Some(Self::Split(axis, Box::new(a), Box::new(b))),
                (a, b) => a.or(b),
            },
        }
    }

    fn layout(&self, rect: Rect, result: &mut Vec<(u64, Rect)>) {
        match self {
            Self::Pane(id) => result.push((*id, rect)),
            Self::Split(axis, a, b) => {
                let (mut left, mut right) = (rect, rect);
                match axis {
                    Axis::Columns => {
                        left.width = rect.width / 2;
                        right.x += (left.width + 1).min(rect.width);
                        right.width = rect.width.saturating_sub(left.width + 1);
                    }
                    Axis::Rows => {
                        left.height = rect.height / 2;
                        right.y += (left.height + 1).min(rect.height);
                        right.height = rect.height.saturating_sub(left.height + 1);
                    }
                }
                a.layout(left, result);
                b.layout(right, result);
            }
        }
    }

    fn encode(&self, panes: &HashMap<u64, Pane>, active: u64, text: &mut String) {
        match self {
            Self::Pane(id) => {
                text.push(if *id == active { 'A' } else { 'P' });
                if let Some(directory) = &panes[id].directory {
                    use std::fmt::Write;
                    for byte in directory.as_os_str().as_encoded_bytes() {
                        let _ = write!(text, "{byte:02x}");
                    }
                }
                text.push(' ');
            }
            Self::Split(axis, a, b) => {
                text.push_str(match axis {
                    Axis::Columns => "C ",
                    Axis::Rows => "R ",
                });
                a.encode(panes, active, text);
                b.encode(panes, active, text);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn size(self) -> PhysicalSize<u32> {
        PhysicalSize::new(self.width, self.height)
    }
    pub fn local(self, point: PhysicalPosition<f64>) -> PhysicalPosition<f64> {
        PhysicalPosition::new(point.x - f64::from(self.x), point.y - f64::from(self.y))
    }
    pub fn contains(self, point: PhysicalPosition<f64>) -> bool {
        let p = self.local(point);
        p.x >= 0.0 && p.y >= 0.0 && p.x < f64::from(self.width) && p.y < f64::from(self.height)
    }
}

struct Tab {
    tile: Tile,
    focused: u64,
}

pub struct Workspace {
    pub panes: HashMap<u64, Pane>,
    tabs: Vec<Tab>,
    pub tab: usize,
    pub active: u64,
    next_id: u64,
    proxy: EventLoopProxy<UserEvent>,
    saved: String,
}

impl Workspace {
    pub fn new(
        proxy: EventLoopProxy<UserEvent>,
        settings: &Settings,
        size: PhysicalSize<u32>,
        cell: (u32, u32),
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut workspace = Self {
            panes: HashMap::new(),
            tabs: Vec::new(),
            tab: 0,
            active: 0,
            next_id: 0,
            proxy,
            saved: String::new(),
        };
        if crate::MACOS {
            if let Some(text) = Self::state_path()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .filter(|text| text.len() < 128 * 1024)
            {
                let mut lines = text.lines();
                let header = lines
                    .next()
                    .and_then(|line| line.strip_prefix("ferrite-session-1 "));
                if let Some(index) = header.and_then(|value| value.parse::<usize>().ok()) {
                    for line in lines.take(16) {
                        let mut focused = None;
                        let mut tokens = line.split_whitespace();
                        if let Some(tile) =
                            workspace.decode(&mut tokens, 0, &mut focused, settings, size, cell)
                        {
                            workspace.tabs.push(Tab {
                                focused: focused.unwrap_or_else(|| tile.first()),
                                tile,
                            });
                        }
                    }
                    if !workspace.tabs.is_empty() {
                        workspace.select_tab(index);
                    }
                    let mut used = Vec::new();
                    for tab in &workspace.tabs {
                        tab.tile.layout(
                            Rect {
                                x: 0,
                                y: 0,
                                width: 0,
                                height: 0,
                            },
                            &mut used,
                        );
                    }
                    workspace
                        .panes
                        .retain(|id, _| used.iter().any(|(used_id, _)| id == used_id));
                }
            }
        }
        if workspace.tabs.is_empty() {
            workspace.add(None, settings, size, cell)?;
        }
        workspace.resize(size, cell, settings);
        Ok(workspace)
    }

    fn spawn(
        &mut self,
        directory: Option<PathBuf>,
        settings: &Settings,
        size: PhysicalSize<u32>,
        cell: (u32, u32),
    ) -> Result<u64, Box<dyn std::error::Error>> {
        let id = self.next_id;
        self.next_id += 1;
        let directory = directory.filter(|path| path.is_absolute() && path.is_dir());
        let (cols, rows) = content_grid(size, cell);
        let mut terminal = Terminal::new(cols, rows);
        terminal.set_scrollback_limit(settings.scrollback_limit);
        terminal.set_scroll_on_output(settings.scroll_on_output);
        let session = PtySession::new(
            cols as u16,
            rows as u16,
            size,
            settings.default_shell.as_deref(),
            self.proxy.clone(),
            id,
            directory.as_deref(),
        )?;
        self.panes.insert(
            id,
            Pane {
                terminal,
                session,
                selection: TextSelection::default(),
                directory,
            },
        );
        Ok(id)
    }

    pub fn add(
        &mut self,
        axis: Option<Axis>,
        settings: &Settings,
        size: PhysicalSize<u32>,
        cell: (u32, u32),
    ) -> Result<(), Box<dyn std::error::Error>> {
        if (self.tabs.len() >= 16 && axis.is_none()) || self.panes.len() >= 64 {
            return Ok(());
        }
        if let Some(axis) = axis {
            let rect = self
                .layout(size, cell)
                .into_iter()
                .find(|(id, _)| *id == self.active)
                .unwrap()
                .1;
            let (available, minimum) = match axis {
                Axis::Columns => (rect.width, cell.0.saturating_mul(12)),
                Axis::Rows => (rect.height, cell.1.saturating_mul(8)),
            };
            if available < minimum {
                return Ok(());
            }
        }
        let directory = self
            .panes
            .get(&self.active)
            .and_then(|pane| pane.directory.clone());
        let id = self.spawn(directory, settings, size, cell)?;
        if let Some(axis) = axis {
            self.tabs[self.tab].tile.split(self.active, id, axis);
            self.tabs[self.tab].focused = id;
        } else {
            self.tab = self.tabs.len();
            self.tabs.push(Tab {
                tile: Tile::Pane(id),
                focused: id,
            });
        }
        self.active = id;
        Ok(())
    }

    fn tab_layout(
        &self,
        tab: usize,
        size: PhysicalSize<u32>,
        _cell: (u32, u32),
    ) -> Vec<(u64, Rect)> {
        let mut result = Vec::new();
        self.tabs[tab].tile.layout(
            Rect {
                x: 0,
                y: 0,
                width: size.width,
                height: size.height,
            },
            &mut result,
        );
        result
    }

    pub fn layout(&self, size: PhysicalSize<u32>, cell: (u32, u32)) -> Vec<(u64, Rect)> {
        self.tab_layout(self.tab, size, cell)
    }

    pub fn labels(&self) -> Vec<String> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let id = tab.focused;
                self.panes[&id]
                    .directory
                    .as_deref()
                    .and_then(Path::file_name)
                    .map_or_else(
                        || format!("Terminal {}", index + 1),
                        |name| name.to_string_lossy().into_owned(),
                    )
            })
            .collect()
    }

    fn tab_for(&self, id: u64) -> Option<usize> {
        let size = PhysicalSize::new(0, 0);
        (0..self.tabs.len()).find(|&index| {
            self.tab_layout(index, size, (0, 0))
                .iter()
                .any(|(candidate, _)| *candidate == id)
        })
    }

    pub fn focus(&mut self, id: u64) {
        if let Some(tab) = self.tab_for(id) {
            self.active = id;
            self.tab = tab;
            self.tabs[tab].focused = id;
        }
    }

    pub fn select_tab(&mut self, index: usize) {
        self.tab = index.min(self.tabs.len() - 1);
        self.active = self.tabs[self.tab].focused;
    }

    pub fn cycle_tab(&mut self, delta: isize) {
        self.select_tab((self.tab as isize + delta).rem_euclid(self.tabs.len() as isize) as usize);
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let Some(tab) = self.tab_for(id) else {
            return false;
        };
        self.panes.remove(&id);
        let previous = self.tabs.remove(tab);
        if let Some(tile) = previous.tile.remove(id) {
            let focused = if previous.focused == id {
                tile.first()
            } else {
                previous.focused
            };
            self.tabs.insert(tab, Tab { tile, focused });
        }
        if self.tabs.is_empty() {
            return true;
        }
        if id == self.active {
            self.select_tab(tab);
        } else if let Some(index) = self.tab_for(self.active) {
            self.tab = index;
        }
        false
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>, cell: (u32, u32), settings: &Settings) {
        for index in 0..self.tabs.len() {
            for (id, rect) in self.tab_layout(index, size, cell) {
                let pane = self.panes.get_mut(&id).unwrap();
                pane.terminal
                    .set_scrollback_limit(settings.scrollback_limit);
                pane.terminal
                    .set_scroll_on_output(settings.scroll_on_output);
                let (cols, rows) = content_grid(rect.size(), cell);
                if (pane.terminal.cols(), pane.terminal.rows()) != (cols, rows) {
                    pane.terminal.resize(cols, rows);
                    if let Err(error) = pane.session.resize(cols as u16, rows as u16, rect.size()) {
                        eprintln!("Could not resize shell: {error}");
                    }
                }
            }
        }
    }

    fn state_path() -> Option<PathBuf> {
        Some(crate::settings::config_path()?.with_file_name("macos-session"))
    }

    pub fn save(&mut self) {
        if !crate::MACOS || self.tabs.is_empty() {
            return;
        }
        let mut text = format!("ferrite-session-1 {}\n", self.tab);
        for tab in &self.tabs {
            tab.tile.encode(&self.panes, tab.focused, &mut text);
            text.push('\n');
        }
        if text == self.saved {
            return;
        }
        if let Some(path) = Self::state_path() {
            let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
            let result = std::fs::create_dir_all(path.parent().unwrap())
                .and_then(|()| std::fs::write(&temporary, &text))
                .and_then(|()| std::fs::rename(&temporary, path));
            if result.is_ok() {
                self.saved = text;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn decode(
        &mut self,
        tokens: &mut std::str::SplitWhitespace<'_>,
        depth: usize,
        active: &mut Option<u64>,
        settings: &Settings,
        size: PhysicalSize<u32>,
        cell: (u32, u32),
    ) -> Option<Tile> {
        if depth > 12 || self.panes.len() >= 64 {
            return None;
        }
        let token = tokens.next()?;
        if token == "C" || token == "R" {
            let a = self.decode(tokens, depth + 1, active, settings, size, cell)?;
            let b = self.decode(tokens, depth + 1, active, settings, size, cell)?;
            return Some(Tile::Split(
                if token == "C" {
                    Axis::Columns
                } else {
                    Axis::Rows
                },
                Box::new(a),
                Box::new(b),
            ));
        }
        let (kind, hex) = token.split_at_checked(1)?;
        if kind != "P" && kind != "A" {
            return None;
        }
        let directory = (0..hex.len())
            .step_by(2)
            .map(|offset| u8::from_str_radix(hex.get(offset..offset + 2)?, 16).ok())
            .collect::<Option<Vec<_>>>()
            .and_then(|bytes| {
                use std::os::unix::ffi::OsStringExt;
                (!bytes.is_empty() && !bytes.contains(&0))
                    .then(|| PathBuf::from(std::ffi::OsString::from_vec(bytes)))
            });
        let id = self.spawn(directory, settings, size, cell).ok()?;
        if kind == "A" {
            *active = Some(id);
        }
        Some(Tile::Pane(id))
    }
}
