use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Command;

pub const BUNDLED_FONT_NAME: &str = "FiraCode Nerd Font Mono";
pub const JETBRAINS_MONO_NERD_FONT_NAME: &str = "JetBrainsMono Nerd Font";
const SETTINGS_VERSION: u32 = 2;
pub const SYSTEM_DEFAULT_SHELL_NAME: &str = "System Default";
pub const CORNER_RADIUS_PRESETS: &[u32] = &[0, 8, 12, 16, 20];
pub const LINE_HEIGHT_PRESETS: &[u32] = &[100, 110, 120, 130, 140, 150];
pub const SCROLLBACK_PRESETS: &[usize] = &[0, 500, 1000, 5000, 10000, 25000, 50000];
pub const MIN_FONT_SIZE: u32 = 10;
pub const MAX_FONT_SIZE: u32 = 36;
pub const DEFAULT_FONT_SIZE: u32 = if cfg!(target_os = "macos") { 15 } else { 20 };
pub const MIN_SCROLL_SPEED: u32 = 1;
pub const MAX_SCROLL_SPEED: u32 = 10;
pub const DEFAULT_WINDOW_WIDTH: u32 = if cfg!(target_os = "macos") { 1024 } else { 800 };
pub const DEFAULT_WINDOW_HEIGHT: u32 = if cfg!(target_os = "macos") { 720 } else { 600 };
pub const MIN_WINDOW_WIDTH: u32 = 400;
pub const MAX_WINDOW_WIDTH: u32 = 3840;
pub const MIN_WINDOW_HEIGHT: u32 = 300;
pub const MAX_WINDOW_HEIGHT: u32 = 2160;
pub const WINDOW_SIZE_PRESETS: &[(u32, u32)] = &[
    (640, 480),
    (800, 600),
    (960, 640),
    (1024, 720),
    (1200, 800),
    (1280, 720),
    (1440, 900),
    (1600, 1000),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub bg: u32,
    pub fg: u32,
    pub cursor: u32,
    pub ansi: [u32; 16],
    pub border: u32,
    pub palette_bg: u32,
    pub palette_surface: u32,
    pub palette_selected: u32,
    pub palette_accent: u32,
    pub palette_muted: u32,
    pub scrollbar: u32,
    pub scrollbar_hover: u32,
}

pub const THEMES: &[Theme] = &[
    Theme {
        id: "ferrite-dark",
        name: "Ferrite Dark",
        bg: 0x050505,
        fg: 0xe0e0e0,
        cursor: 0xe0e0e0,
        ansi: [
            0x000000, 0x929292, 0xb0b0b0, 0xd0d0d0, 0x808080, 0xa0a0a0, 0xbcbcbc, 0xe0e0e0,
            0x666666, 0xb8b8b8, 0xd4d4d4, 0xebebeb, 0xaaaaaa, 0xc6c6c6, 0xdedede, 0xffffff,
        ],
        border: 0x303030,
        palette_bg: 0x151515,
        palette_surface: 0x202020,
        palette_selected: 0x353535,
        palette_accent: 0xd8d8d8,
        palette_muted: 0xa0a0a0,
        scrollbar: 0x585858,
        scrollbar_hover: 0x969696,
    },
    Theme {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        bg: 0x1e1e2e,
        fg: 0xcdd6f4,
        cursor: 0xf5e0dc,
        ansi: [
            0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
            0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
        ],
        border: 0x45475a,
        palette_bg: 0x181825,
        palette_surface: 0x313244,
        palette_selected: 0x45475a,
        palette_accent: 0x89b4fa,
        palette_muted: 0xa6adc8,
        scrollbar: 0x585b70,
        scrollbar_hover: 0x89b4fa,
    },
    Theme {
        id: "tokyo-night",
        name: "Tokyo Night",
        bg: 0x1a1b26,
        fg: 0xc0caf5,
        cursor: 0xc0caf5,
        ansi: [
            0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
            0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
        ],
        border: 0x292e42,
        palette_bg: 0x16161e,
        palette_surface: 0x24283b,
        palette_selected: 0x2e3450,
        palette_accent: 0x7aa2f7,
        palette_muted: 0x787c99,
        scrollbar: 0x414868,
        scrollbar_hover: 0x7aa2f7,
    },
    Theme {
        id: "dracula",
        name: "Dracula",
        bg: 0x282a36,
        fg: 0xf8f8f2,
        cursor: 0xf8f8f2,
        ansi: [
            0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
            0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
        ],
        border: 0x44475a,
        palette_bg: 0x21222c,
        palette_surface: 0x343746,
        palette_selected: 0x44475a,
        palette_accent: 0xbd93f9,
        palette_muted: 0x6272a4,
        scrollbar: 0x6272a4,
        scrollbar_hover: 0xbd93f9,
    },
    Theme {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        bg: 0x282828,
        fg: 0xebdbb2,
        cursor: 0xebdbb2,
        ansi: [
            0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
            0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
        ],
        border: 0x504945,
        palette_bg: 0x1d2021,
        palette_surface: 0x3c3836,
        palette_selected: 0x504945,
        palette_accent: 0xfe8019,
        palette_muted: 0xa89984,
        scrollbar: 0x665c54,
        scrollbar_hover: 0xfe8019,
    },
    Theme {
        id: "nord",
        name: "Nord",
        bg: 0x2e3440,
        fg: 0xd8dee9,
        cursor: 0xd8dee9,
        ansi: [
            0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
            0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
        ],
        border: 0x434c5e,
        palette_bg: 0x242933,
        palette_surface: 0x3b4252,
        palette_selected: 0x4c566a,
        palette_accent: 0x88c0d0,
        palette_muted: 0x81a1c1,
        scrollbar: 0x4c566a,
        scrollbar_hover: 0x88c0d0,
    },
    Theme {
        id: "solarized-dark",
        name: "Solarized Dark",
        bg: 0x002b36,
        fg: 0x839496,
        cursor: 0x93a1a1,
        ansi: [
            0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
            0x586e75, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
        ],
        border: 0x0e4756,
        palette_bg: 0x00212b,
        palette_surface: 0x073642,
        palette_selected: 0x0f4959,
        palette_accent: 0x268bd2,
        palette_muted: 0x657b83,
        scrollbar: 0x586e75,
        scrollbar_hover: 0x2aa198,
    },
    Theme {
        id: "one-dark",
        name: "One Dark",
        bg: 0x282c34,
        fg: 0xabb2bf,
        cursor: 0x528bff,
        ansi: [
            0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
            0x5c6370, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
        ],
        border: 0x3e4452,
        palette_bg: 0x21252b,
        palette_surface: 0x2c313c,
        palette_selected: 0x3b4252,
        palette_accent: 0x61afef,
        palette_muted: 0x7f848e,
        scrollbar: 0x4b5263,
        scrollbar_hover: 0x61afef,
    },
    Theme {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        bg: 0xeff1f5,
        fg: 0x4c4f69,
        cursor: 0xdc8a78,
        ansi: [
            0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be,
            0x6c6f85, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0x4c4f69,
        ],
        border: 0xbcc0cc,
        palette_bg: 0xe6e9ef,
        palette_surface: 0xdce0e8,
        palette_selected: 0xccd0da,
        palette_accent: 0x1e66f5,
        palette_muted: 0x6c6f85,
        scrollbar: 0x9ca0b0,
        scrollbar_hover: 0x1e66f5,
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontOption {
    pub name: String,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellOption {
    pub name: String,
    pub path: Option<String>,
}

impl ShellOption {
    pub fn system_default() -> Self {
        Self {
            name: SYSTEM_DEFAULT_SHELL_NAME.to_owned(),
            path: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub theme_index: usize,
    pub corner_radius: u32,
    pub font_family: String,
    pub font_size: u32,
    pub line_height_percent: u32,
    pub scrollback_limit: usize,
    pub scroll_speed: u32,
    pub scroll_on_output: bool,
    pub scroll_on_input: bool,
    pub show_scrollbar: bool,
    pub window_width: u32,
    pub window_height: u32,
    pub default_shell: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::default_for_fonts(&discover_fonts())
    }
}

impl Settings {
    fn default_for_fonts(fonts: &[FontOption]) -> Self {
        let preferred_font = if cfg!(target_os = "macos") {
            fonts.first()
        } else {
            fonts
                .iter()
                .find(|font| font.path.is_some())
                .or_else(|| fonts.first())
        };
        let font_family = preferred_font
            .map(|font| font.name.clone())
            .unwrap_or_else(|| BUNDLED_FONT_NAME.to_owned());
        Self {
            theme_index: 0,
            corner_radius: crate::window_chrome::CORNER_RADIUS,
            font_family,
            font_size: DEFAULT_FONT_SIZE,
            line_height_percent: 100,
            scrollback_limit: 5000,
            scroll_speed: 3,
            scroll_on_output: false,
            scroll_on_input: true,
            show_scrollbar: true,
            window_width: DEFAULT_WINDOW_WIDTH,
            window_height: DEFAULT_WINDOW_HEIGHT,
            default_shell: None,
        }
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme_index.min(THEMES.len() - 1)]
    }

    pub fn step_theme(&mut self, delta: isize) {
        let len = THEMES.len() as isize;
        let current = self.theme_index as isize;
        self.theme_index = ((current + delta).rem_euclid(len)) as usize;
    }

    pub fn step_corner_radius(&mut self, delta: isize) {
        self.corner_radius = step_preset(CORNER_RADIUS_PRESETS, self.corner_radius, delta);
    }

    pub fn step_font_size(&mut self, delta: i32) {
        self.font_size = self
            .font_size
            .saturating_add_signed(delta)
            .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    }

    pub fn reset_font_size(&mut self) {
        self.font_size = DEFAULT_FONT_SIZE;
    }

    pub fn step_line_height(&mut self, delta: isize) {
        self.line_height_percent =
            step_preset(LINE_HEIGHT_PRESETS, self.line_height_percent, delta);
    }

    pub fn step_font_family(&mut self, fonts: &[FontOption], delta: isize) {
        if fonts.is_empty() {
            return;
        }
        let current = fonts
            .iter()
            .position(|font| font.name.eq_ignore_ascii_case(&self.font_family))
            .unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(fonts.len() as isize) as usize;
        self.font_family = fonts[next].name.clone();
    }

    pub fn step_scrollback_limit(&mut self, delta: isize) {
        self.scrollback_limit = step_preset(SCROLLBACK_PRESETS, self.scrollback_limit, delta);
    }

    pub fn step_scroll_speed(&mut self, delta: i32) {
        self.scroll_speed = self
            .scroll_speed
            .saturating_add_signed(delta)
            .clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
    }

    pub fn step_window_size_preset(&mut self, delta: isize) {
        let current = (self.window_width, self.window_height);
        let idx = WINDOW_SIZE_PRESETS
            .iter()
            .position(|&preset| preset == current)
            .unwrap_or_else(|| {
                WINDOW_SIZE_PRESETS
                    .iter()
                    .position(|&(w, h)| w > current.0 || (w == current.0 && h > current.1))
                    .unwrap_or(WINDOW_SIZE_PRESETS.len() - 1)
            }) as isize;
        let next = (idx + delta).rem_euclid(WINDOW_SIZE_PRESETS.len() as isize) as usize;
        let (w, h) = WINDOW_SIZE_PRESETS[next];
        self.window_width = w;
        self.window_height = h;
    }

    pub fn step_window_width(&mut self, delta: i32) {
        self.window_width = self
            .window_width
            .saturating_add_signed(delta)
            .clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
    }

    pub fn step_window_height(&mut self, delta: i32) {
        self.window_height = self
            .window_height
            .saturating_add_signed(delta)
            .clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
    }

    pub fn set_window_size(&mut self, width: u32, height: u32) {
        self.window_width = width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
        self.window_height = height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
    }

    pub fn reset_window_size(&mut self) {
        self.window_width = DEFAULT_WINDOW_WIDTH;
        self.window_height = DEFAULT_WINDOW_HEIGHT;
    }

    pub fn set_default_shell(&mut self, shell: Option<String>) {
        self.default_shell = shell.map(|s| s.trim().to_owned()).filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("default")
                && !s.eq_ignore_ascii_case(SYSTEM_DEFAULT_SHELL_NAME)
        });
    }

    pub fn step_default_shell(&mut self, shells: &[ShellOption], delta: isize) {
        if shells.is_empty() {
            return;
        }
        let current = shells
            .iter()
            .position(|shell| shell.path == self.default_shell)
            .unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(shells.len() as isize) as usize;
        self.default_shell = shells[next].path.clone();
    }

    pub fn default_shell_label(&self) -> String {
        match &self.default_shell {
            None => SYSTEM_DEFAULT_SHELL_NAME.to_owned(),
            Some(path) => shell_display_name(path),
        }
    }

    pub fn parse(text: &str, fonts: &[FontOption]) -> Self {
        let mut settings = Self::default_for_fonts(fonts);
        let mut version = 1;
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "version" => {
                    if let Ok(parsed) = value.parse::<u32>() {
                        version = parsed;
                    }
                }
                "theme" => {
                    if let Some(index) = THEMES.iter().position(|theme| {
                        theme.id.eq_ignore_ascii_case(value)
                            || theme.name.eq_ignore_ascii_case(value)
                    }) {
                        settings.theme_index = index;
                    }
                }
                "corner_radius" => {
                    if let Ok(radius) = value.parse::<u32>() {
                        settings.corner_radius = radius.min(24);
                    }
                }
                "font_family" => {
                    if let Some(font) = fonts
                        .iter()
                        .find(|font| font.name.eq_ignore_ascii_case(value))
                    {
                        settings.font_family = font.name.clone();
                    }
                }
                "font_size" => {
                    if let Ok(size) = value.parse::<u32>() {
                        settings.font_size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                    }
                }
                "line_height_percent" => {
                    if let Ok(pct) = value.parse::<u32>() {
                        settings.line_height_percent = pct.clamp(90, 200);
                    }
                }
                "scrollback_limit" => {
                    if let Ok(limit) = value.parse::<usize>() {
                        settings.scrollback_limit = limit.min(100_000);
                    }
                }
                "scroll_speed" => {
                    if let Ok(speed) = value.parse::<u32>() {
                        settings.scroll_speed = speed.clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
                    }
                }
                "scroll_on_output" => {
                    if let Ok(flag) = value.parse::<bool>() {
                        settings.scroll_on_output = flag;
                    }
                }
                "scroll_on_input" => {
                    if let Ok(flag) = value.parse::<bool>() {
                        settings.scroll_on_input = flag;
                    }
                }
                "show_scrollbar" => {
                    if let Ok(flag) = value.parse::<bool>() {
                        settings.show_scrollbar = flag;
                    }
                }
                "window_width" => {
                    if let Ok(width) = value.parse::<u32>() {
                        settings.window_width = width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
                    }
                }
                "window_height" => {
                    if let Ok(height) = value.parse::<u32>() {
                        settings.window_height = height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
                    }
                }
                "default_shell" => {
                    settings.set_default_shell(Some(value.to_owned()));
                }
                _ => {}
            }
        }
        // Older Ferrite configs recorded the bundled font as the default. Move
        // those configs to the system monospace once, while preserving an
        // explicitly selected bundled font in configs written by this version.
        if version < SETTINGS_VERSION && settings.font_family == BUNDLED_FONT_NAME {
            settings.font_family = Self::default_for_fonts(fonts).font_family;
        }
        settings
    }

    pub fn serialize(&self) -> String {
        format!(
            "version={}\ntheme={}\ncorner_radius={}\nfont_family={}\nfont_size={}\nline_height_percent={}\nscrollback_limit={}\nscroll_speed={}\nscroll_on_output={}\nscroll_on_input={}\nshow_scrollbar={}\nwindow_width={}\nwindow_height={}\ndefault_shell={}\n",
            SETTINGS_VERSION,
            self.theme().id,
            self.corner_radius,
            self.font_family,
            self.font_size,
            self.line_height_percent,
            self.scrollback_limit,
            self.scroll_speed,
            self.scroll_on_output,
            self.scroll_on_input,
            self.show_scrollbar,
            self.window_width,
            self.window_height,
            self.default_shell.as_deref().unwrap_or(""),
        )
    }

    pub fn load(fonts: &[FontOption]) -> Self {
        let Some(path) = config_path() else {
            return Self::default_for_fonts(fonts);
        };
        match fs::read_to_string(path) {
            Ok(content) => Self::parse(&content, fonts),
            Err(_) => Self::default_for_fonts(fonts),
        }
    }

    pub fn save(&self) {
        if let Some(path) = config_path() {
            // Another window may have checked for updates since this one opened.
            let _ = edit_config(&path, |_, date| Some((self.serialize(), date.to_owned())));
        }
    }
}

pub fn claim_update_check(today: &str) -> bool {
    let Some(path) = config_path() else {
        return false;
    };
    claim_update_check_at(&path, today)
}

fn claim_update_check_at(path: &Path, today: &str) -> bool {
    edit_config(path, |settings, date| {
        (date != today).then(|| (settings, today.to_owned()))
    })
    .unwrap_or(false)
}

// Serialize concurrent launches and settings saves, without rewriting user
// preferences or comments just to record a check.
fn edit_config(
    path: &Path,
    edit: impl FnOnce(String, &str) -> Option<(String, String)>,
) -> std::io::Result<bool> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("config.lock"))?;
    lock.lock()?;
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let mut settings = String::new();
    let mut date = "";
    for line in content.lines() {
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "last_update_check" {
                date = value.trim();
                continue;
            }
        }
        settings.push_str(line);
        settings.push('\n');
    }
    let Some((mut settings, date)) = edit(settings, date) else {
        return Ok(false);
    };
    if !date.is_empty() {
        settings.push_str(&format!("last_update_check={date}\n"));
    }
    fs::write(path, settings)?;
    Ok(true)
}

fn step_preset<T: Copy + Ord>(presets: &[T], current: T, delta: isize) -> T {
    if presets.is_empty() {
        return current;
    }
    let idx = presets
        .iter()
        .position(|&item| item == current)
        .unwrap_or_else(|| {
            presets
                .iter()
                .position(|&item| item > current)
                .unwrap_or(presets.len() - 1)
        }) as isize;
    let next = (idx + delta).rem_euclid(presets.len() as isize) as usize;
    presets[next]
}

pub(crate) fn config_path() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("ferrite").join("config"));
    }
    env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("ferrite")
            .join("config")
    })
}

pub fn discover_fonts() -> Vec<FontOption> {
    let mut seen = HashSet::new();
    let mut discovered = Vec::new();
    let preferred = system_default_monospace_font();
    if let Some(font) = &preferred {
        seen.insert(font.name.to_ascii_lowercase());
        discovered.push(font.clone());
    }
    for dir in font_search_dirs() {
        scan_font_dir(&dir, 0, &mut seen, &mut discovered);
    }

    let mut seen_paths = HashSet::new();
    discovered.retain(|font| {
        let Some(path) = &font.path else {
            return true;
        };
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        seen_paths.insert(canonical)
    });

    if preferred.is_some() {
        discovered[1..].sort_by_key(|font| font.name.to_lowercase());
    } else {
        discovered.sort_by_key(|font| font.name.to_lowercase());
    }

    let mut fonts = discovered;
    if seen.insert(BUNDLED_FONT_NAME.to_ascii_lowercase()) {
        let bundled_font = FontOption {
            name: BUNDLED_FONT_NAME.to_owned(),
            path: None,
        };
        if cfg!(target_os = "macos") {
            fonts.insert(0, bundled_font);
        } else {
            fonts.push(bundled_font);
        }
    }
    if seen.insert(JETBRAINS_MONO_NERD_FONT_NAME.to_ascii_lowercase()) {
        fonts.push(FontOption {
            name: JETBRAINS_MONO_NERD_FONT_NAME.to_owned(),
            path: None,
        });
    }
    fonts
}

#[cfg(target_os = "linux")]
fn system_default_monospace_font() -> Option<FontOption> {
    let output = Command::new("fc-match")
        .args(["-f", "%{family}\\n%{file}\\n", "monospace"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let output = String::from_utf8(output.stdout).ok()?;
    let mut lines = output.lines();
    let name = lines.next()?.split(',').next()?.trim();
    let path = PathBuf::from(lines.next()?.trim());
    if name.is_empty() || !path.is_file() {
        return None;
    }

    Some(FontOption {
        name: name.to_owned(),
        path: Some(path),
    })
}

#[cfg(not(target_os = "linux"))]
fn system_default_monospace_font() -> Option<FontOption> {
    None
}

fn font_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "linux")]
    {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(data_home) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            dirs.push(PathBuf::from(data_home).join("fonts"));
        } else if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            dirs.push(PathBuf::from(home).join(".local/share/fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
    }
    dirs
}

fn scan_font_dir(dir: &Path, depth: usize, seen: &mut HashSet<String>, out: &mut Vec<FontOption>) {
    const MAX_DEPTH: usize = 5;
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            scan_font_dir(&path, depth + 1, seen, out);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("ttf") && !ext.eq_ignore_ascii_case("otf") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_regular_monospace_stem(stem) {
            continue;
        }
        let display = format_font_name(stem);
        if display.is_empty() {
            continue;
        }
        if seen.insert(display.to_ascii_lowercase()) {
            out.push(FontOption {
                name: display,
                path: Some(path),
            });
        }
    }
}

fn is_regular_monospace_stem(stem: &str) -> bool {
    const MONO_HINTS: &[&str] = &[
        "mono",
        "code",
        "hack",
        "consola",
        "menlo",
        "courier",
        "cascadia",
        "jetbrains",
        "iosevka",
        "inconsolata",
        "meslo",
        "victor",
        "geistmono",
        "firacode",
        "firamono",
        "sourcecodepro",
    ];
    const EXCLUDE: &[&str] = &[
        "bold",
        "italic",
        "oblique",
        "light",
        "thin",
        "medium",
        "semibold",
        "extralight",
        "extrabold",
        "black",
        "condensed",
        "emoji",
        "signwriting",
        "typewriter",
    ];
    let lower = stem.to_ascii_lowercase();
    MONO_HINTS.iter().any(|hint| lower.contains(hint))
        && !EXCLUDE.iter().any(|bad| lower.contains(bad))
}

fn format_font_name(stem: &str) -> String {
    let base = match stem.find('[') {
        Some(idx) => &stem[..idx],
        None => stem,
    };
    let base = base
        .strip_suffix("-Regular")
        .or_else(|| base.strip_suffix("_Regular"))
        .or_else(|| base.strip_suffix("Regular"))
        .unwrap_or(base)
        .trim_end_matches(['-', '_']);

    if base == "JetBrainsMonoNerdFont" {
        return JETBRAINS_MONO_NERD_FONT_NAME.to_owned();
    }

    let chars: Vec<char> = base.chars().collect();
    let mut out = String::with_capacity(base.len() + 8);
    for i in 0..chars.len() {
        let ch = chars[i];
        if ch == '-' || ch == '_' {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            continue;
        }
        if i > 0 && ch.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).is_some_and(|c| c.is_ascii_lowercase());
            if (prev.is_ascii_lowercase() || (prev.is_ascii_uppercase() && next_is_lower))
                && !out.ends_with(' ')
                && !out.is_empty()
            {
                out.push(' ');
            }
        }
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shell_display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_owned()
}

fn parse_etc_shells(content: &str) -> Vec<String> {
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(ToOwned::to_owned)
        .collect()
}

pub fn discover_shells() -> Vec<ShellOption> {
    let mut candidates = Vec::new();

    #[cfg(unix)]
    {
        if let Ok(etc_shells) = fs::read_to_string("/etc/shells") {
            candidates.extend(parse_etc_shells(&etc_shells));
        }
        if let Some(env_shell) = env::var_os("SHELL").and_then(|s| s.into_string().ok()) {
            let trimmed = env_shell.trim();
            if !trimmed.is_empty() {
                candidates.push(trimmed.to_owned());
            }
        }
        for common in [
            "/bin/sh",
            "/bin/bash",
            "/usr/bin/bash",
            "/bin/zsh",
            "/usr/bin/zsh",
            "/usr/bin/fish",
            "/bin/fish",
            "/usr/bin/dash",
            "/usr/bin/nu",
            "/usr/bin/pwsh",
        ] {
            candidates.push(common.to_owned());
        }
    }

    #[cfg(windows)]
    {
        if let Some(comspec) = env::var_os("COMSPEC").and_then(|s| s.into_string().ok()) {
            let trimmed = comspec.trim();
            if !trimmed.is_empty() {
                candidates.push(trimmed.to_owned());
            }
        }
        for common in ["cmd.exe", "powershell.exe", "pwsh.exe"] {
            candidates.push(common.to_owned());
        }
    }

    let mut seen: HashSet<(String, PathBuf)> = HashSet::new();
    let mut discovered = Vec::new();
    for candidate in candidates {
        let path = Path::new(&candidate);
        #[cfg(unix)]
        if !path.is_file() {
            continue;
        }
        #[cfg(windows)]
        if !path.is_file() && candidate.contains(['/', '\\']) {
            continue;
        }
        let name = shell_display_name(&candidate);
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let key = (name.to_ascii_lowercase(), canonical);
        if seen.insert(key) {
            discovered.push(ShellOption {
                name,
                path: Some(candidate),
            });
        }
    }

    discovered.sort_by_key(|a| a.name.to_lowercase());

    let mut shells = Vec::with_capacity(discovered.len() + 1);
    shells.push(ShellOption::system_default());
    shells.extend(discovered);
    shells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_launches_check_once_per_day_and_preserve_settings() {
        let dir = env::temp_dir().join(format!("ferrite-update-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config");
        fs::write(&path, "# my settings\nfont_size=24\n").unwrap();
        std::thread::scope(|scope| {
            let launches: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| claim_update_check_at(&path, "2026-12-16")))
                .collect();
            let checks = launches
                .into_iter()
                .map(|t| t.join().unwrap())
                .filter(|v| *v)
                .count();
            assert_eq!(checks, 1);
        });
        assert!(claim_update_check_at(&path, "2026-12-17"));
        assert!(!claim_update_check_at(&path, "2026-12-17"));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# my settings\nfont_size=24\nlast_update_check=2026-12-17\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_parse_and_serialize_round_trip() {
        let fonts = vec![
            FontOption {
                name: BUNDLED_FONT_NAME.to_owned(),
                path: None,
            },
            FontOption {
                name: "Hack".to_owned(),
                path: Some(PathBuf::from("/usr/share/fonts/Hack-Regular.ttf")),
            },
        ];

        let settings = Settings {
            theme_index: 2,
            corner_radius: 16,
            font_family: "Hack".to_owned(),
            font_size: 16,
            line_height_percent: 120,
            scrollback_limit: 10000,
            scroll_speed: 5,
            scroll_on_output: true,
            scroll_on_input: false,
            show_scrollbar: false,
            window_width: 1280,
            window_height: 720,
            default_shell: Some("/usr/bin/zsh".to_owned()),
        };

        let serialized = settings.serialize();
        let reparsed = Settings::parse(&serialized, &fonts);
        assert_eq!(reparsed, settings);

        let default_shell_empty = Settings::parse("default_shell=\n", &fonts);
        assert_eq!(default_shell_empty.default_shell, None);
    }

    #[test]
    fn settings_parse_clamps_invalid_values_and_falls_back_gracefully() {
        let fonts = vec![FontOption {
            name: BUNDLED_FONT_NAME.to_owned(),
            path: None,
        }];
        let input = "\
            # comment\n\
            theme=does-not-exist\n\
            corner_radius=999\n\
            font_family=MissingFont\n\
            font_size=2\n\
            line_height_percent=500\n\
            scrollback_limit=9999999\n\
            scroll_speed=0\n\
            scroll_on_output=not-a-bool\n\
            window_width=100\n\
            window_height=99999\n";
        let parsed = Settings::parse(input, &fonts);

        assert_eq!(parsed.theme_index, 0);
        assert_eq!(parsed.corner_radius, 24);
        assert_eq!(parsed.font_family, BUNDLED_FONT_NAME);
        assert_eq!(parsed.font_size, MIN_FONT_SIZE);
        assert_eq!(parsed.line_height_percent, 200);
        assert_eq!(parsed.scrollback_limit, 100_000);
        assert_eq!(parsed.scroll_speed, MIN_SCROLL_SPEED);
        assert!(!parsed.scroll_on_output);
        assert_eq!(parsed.window_width, MIN_WINDOW_WIDTH);
        assert_eq!(parsed.window_height, MAX_WINDOW_HEIGHT);
    }

    #[test]
    fn system_monospace_is_the_default_and_legacy_firacode_defaults_migrate() {
        let fonts = vec![
            FontOption {
                name: "System Mono".to_owned(),
                path: Some(PathBuf::from("/usr/share/fonts/SystemMono.ttf")),
            },
            FontOption {
                name: BUNDLED_FONT_NAME.to_owned(),
                path: None,
            },
        ];
        assert_eq!(
            Settings::default_for_fonts(&fonts).font_family,
            "System Mono"
        );
        assert_eq!(
            Settings::parse("font_family=FiraCode Nerd Font Mono\n", &fonts).font_family,
            "System Mono"
        );
        assert_eq!(
            Settings::parse("version=2\nfont_family=FiraCode Nerd Font Mono\n", &fonts).font_family,
            BUNDLED_FONT_NAME
        );
    }

    #[test]
    fn stepping_helpers_cycle_presets_and_themes() {
        let mut settings = Settings::default();
        assert_eq!(settings.theme().id, "ferrite-dark");
        settings.step_theme(1);
        assert_eq!(settings.theme().id, "catppuccin-mocha");
        settings.step_theme(-1);
        assert_eq!(settings.theme().id, "ferrite-dark");
        settings.step_theme(-1);
        assert_eq!(settings.theme().id, THEMES.last().unwrap().id);

        settings.corner_radius = 12;
        settings.step_corner_radius(1);
        assert_eq!(settings.corner_radius, 16);
        settings.step_corner_radius(-2);
        assert_eq!(settings.corner_radius, 8);

        settings.line_height_percent = 100;
        settings.step_line_height(1);
        assert_eq!(settings.line_height_percent, 110);
        settings.step_line_height(-1);
        assert_eq!(settings.line_height_percent, 100);

        settings.scrollback_limit = 5000;
        settings.step_scrollback_limit(1);
        assert_eq!(settings.scrollback_limit, 10000);
        settings.step_scrollback_limit(-1);
        assert_eq!(settings.scrollback_limit, 5000);

        settings.step_font_size(4);
        assert_eq!(settings.font_size, DEFAULT_FONT_SIZE + 4);
        settings.step_font_size(-100);
        assert_eq!(settings.font_size, MIN_FONT_SIZE);
        settings.reset_font_size();
        assert_eq!(settings.font_size, DEFAULT_FONT_SIZE);

        settings.step_scroll_speed(100);
        assert_eq!(settings.scroll_speed, MAX_SCROLL_SPEED);
        settings.step_scroll_speed(-100);
        assert_eq!(settings.scroll_speed, MIN_SCROLL_SPEED);

        let fonts = vec![
            FontOption {
                name: BUNDLED_FONT_NAME.to_owned(),
                path: None,
            },
            FontOption {
                name: "Hack".to_owned(),
                path: None,
            },
        ];
        settings.step_font_family(&fonts, 1);
        assert_eq!(settings.font_family, "Hack");
        settings.step_font_family(&fonts, -1);
        assert_eq!(settings.font_family, BUNDLED_FONT_NAME);

        settings.set_window_size(800, 600);
        settings.step_window_size_preset(1);
        assert_eq!((settings.window_width, settings.window_height), (960, 640));
        settings.step_window_width(40);
        assert_eq!(settings.window_width, 1000);
        settings.step_window_height(-40);
        assert_eq!(settings.window_height, 600);
        settings.reset_window_size();
        assert_eq!(
            (settings.window_width, settings.window_height),
            (DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)
        );

        let shells = vec![
            ShellOption::system_default(),
            ShellOption {
                name: "bash".to_owned(),
                path: Some("/bin/bash".to_owned()),
            },
            ShellOption {
                name: "zsh".to_owned(),
                path: Some("/usr/bin/zsh".to_owned()),
            },
        ];
        assert_eq!(settings.default_shell_label(), SYSTEM_DEFAULT_SHELL_NAME);
        settings.step_default_shell(&shells, 1);
        assert_eq!(settings.default_shell.as_deref(), Some("/bin/bash"));
        assert_eq!(settings.default_shell_label(), "bash");
        settings.step_default_shell(&shells, 1);
        assert_eq!(settings.default_shell.as_deref(), Some("/usr/bin/zsh"));
        assert_eq!(settings.default_shell_label(), "zsh");
        settings.step_default_shell(&shells, 1);
        assert_eq!(settings.default_shell, None);
        assert_eq!(settings.default_shell_label(), SYSTEM_DEFAULT_SHELL_NAME);
        settings.step_default_shell(&shells, -1);
        assert_eq!(settings.default_shell.as_deref(), Some("/usr/bin/zsh"));
    }

    #[test]
    fn discover_fonts_keeps_installed_and_bundled_fonts_available() {
        let fonts = discover_fonts();
        assert!(!fonts.is_empty());
        let bundled = fonts
            .iter()
            .position(|font| font.name == BUNDLED_FONT_NAME)
            .expect("bundled font should remain available as a fallback/option");
        assert!(fonts[bundled].path.is_none());
        assert!(fonts.iter().any(|font| font.path.is_some()));
        if cfg!(target_os = "macos") {
            assert_eq!(
                Settings::default_for_fonts(&fonts).font_family,
                BUNDLED_FONT_NAME
            );
        }

        assert_eq!(format_font_name("IBMPlexMono-Regular"), "IBM Plex Mono");
        assert_eq!(format_font_name("Hack-Regular"), "Hack");
        assert_eq!(format_font_name("UbuntuMono[wght]"), "Ubuntu Mono");
    }

    #[test]
    fn discover_shells_includes_system_default_first_and_parses_etc_shells() {
        let parsed = parse_etc_shells("# comment\n  \n/bin/sh\n/usr/bin/zsh \n");
        assert_eq!(parsed, vec!["/bin/sh", "/usr/bin/zsh"]);

        let shells = discover_shells();
        assert!(!shells.is_empty());
        assert_eq!(shells[0], ShellOption::system_default());
    }
}
