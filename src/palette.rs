use std::time::{Duration, Instant};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::settings::{
    discover_shells, FontOption, Settings, ShellOption, DEFAULT_FONT_SIZE, DEFAULT_WINDOW_HEIGHT,
    DEFAULT_WINDOW_WIDTH, SCROLLBACK_PRESETS, THEMES, WINDOW_SIZE_PRESETS,
};

pub const PALETTE_MAX_VISIBLE_ROWS: usize = 8;
const BACKDROP_DURATION: Duration = Duration::from_millis(320);

struct BackdropTransition {
    from: f32,
    started: Instant,
}

impl BackdropTransition {
    fn amount(&self, now: Instant, to: f32) -> f32 {
        let time = now.saturating_duration_since(self.started).as_secs_f32()
            / BACKDROP_DURATION.as_secs_f32();
        if time >= 1.0 {
            return to;
        }
        // Normalize the exponential ease-out to reach the target at the deadline.
        let decay = -6.0_f32;
        let progress = (decay * time).exp_m1() / decay.exp_m1();
        self.from + (to - self.from) * progress
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteCategory {
    All,
    Theme,
    Font,
    Scrolling,
    Window,
}

impl PaletteCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Theme => "Theme",
            Self::Font => "Font",
            Self::Scrolling => "Scrolling",
            Self::Window => "Window",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Theme,
            Self::Theme => Self::Font,
            Self::Font => Self::Scrolling,
            Self::Scrolling => Self::Window,
            Self::Window => Self::All,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::All => Self::Window,
            Self::Theme => Self::All,
            Self::Font => Self::Theme,
            Self::Scrolling => Self::Font,
            Self::Window => Self::Scrolling,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteView {
    Root,
    ThemePicker {
        original_theme: usize,
    },
    FontFamilyPicker {
        original_font: String,
    },
    ScrollbackPicker {
        original_limit: usize,
    },
    WindowSizePicker {
        original_width: u32,
        original_height: u32,
    },
    ShellPicker {
        original_shell: Option<String>,
    },
}

impl PaletteView {
    pub fn breadcrumb(&self) -> &'static str {
        match self {
            Self::Root => ">",
            Self::ThemePicker { .. } => "Theme >",
            Self::FontFamilyPicker { .. } => "Font >",
            Self::ScrollbackPicker { .. } => "Scrolling >",
            Self::WindowSizePicker { .. } | Self::ShellPicker { .. } => "Window >",
        }
    }

    pub fn is_root(&self) -> bool {
        matches!(self, Self::Root)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    SelectTheme,
    NextTheme,
    CornerRadius,
    SelectFontFamily,
    FontSize,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    LineHeight,
    ScrollbackLimit,
    ScrollSpeed,
    ScrollOnOutput,
    ScrollOnInput,
    ShowScrollbar,
    ClearScrollback,
    ScrollToTop,
    ScrollToBottom,
    DefaultWindowSize,
    DefaultWindowWidth,
    DefaultWindowHeight,
    UseCurrentWindowSize,
    ApplyDefaultWindowSize,
    ResetDefaultWindowSize,
    DefaultShell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollCommand {
    ClearScrollback,
    ScrollToTop,
    ScrollToBottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    UseCurrentSize,
    ResizeToDefault,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct PaletteOutcome {
    pub settings_changed: bool,
    pub save_settings: bool,
    pub scroll_command: Option<ScrollCommand>,
    pub window_command: Option<WindowCommand>,
    pub needs_redraw: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteRow {
    pub category: PaletteCategory,
    pub title: String,
    pub value: Option<String>,
    pub adjustable: bool,
    pub active: bool,
    pub swatches: Option<[u32; 5]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryKind {
    Root(PaletteAction),
    ThemeOption(usize),
    FontOption(usize),
    ScrollbackOption(usize),
    WindowSizeOption(u32, u32),
    ShellOption(usize),
}

struct RootSpec {
    action: PaletteAction,
    category: PaletteCategory,
    title: &'static str,
    keywords: &'static str,
}

const ROOT_SPECS: &[RootSpec] = &[
    RootSpec {
        action: PaletteAction::SelectTheme,
        category: PaletteCategory::Theme,
        title: "Select Color Theme",
        keywords: "theme color palette dark light scheme",
    },
    RootSpec {
        action: PaletteAction::NextTheme,
        category: PaletteCategory::Theme,
        title: "Next Color Theme",
        keywords: "theme cycle switch next color",
    },
    RootSpec {
        action: PaletteAction::CornerRadius,
        category: PaletteCategory::Theme,
        title: "Window Corner Radius",
        keywords: "theme rounded corners border radius",
    },
    RootSpec {
        action: PaletteAction::SelectFontFamily,
        category: PaletteCategory::Font,
        title: "Select Font Family",
        keywords: "font family typeface monospace",
    },
    RootSpec {
        action: PaletteAction::FontSize,
        category: PaletteCategory::Font,
        title: "Font Size",
        keywords: "font size zoom scale px",
    },
    RootSpec {
        action: PaletteAction::IncreaseFontSize,
        category: PaletteCategory::Font,
        title: "Increase Font Size",
        keywords: "font zoom in larger bigger",
    },
    RootSpec {
        action: PaletteAction::DecreaseFontSize,
        category: PaletteCategory::Font,
        title: "Decrease Font Size",
        keywords: "font zoom out smaller",
    },
    RootSpec {
        action: PaletteAction::ResetFontSize,
        category: PaletteCategory::Font,
        title: "Reset Font Size",
        keywords: "font default reset",
    },
    RootSpec {
        action: PaletteAction::LineHeight,
        category: PaletteCategory::Font,
        title: "Line Height",
        keywords: "font spacing leading height",
    },
    RootSpec {
        action: PaletteAction::ScrollbackLimit,
        category: PaletteCategory::Scrolling,
        title: "Scrollback History Limit",
        keywords: "scrolling scrollback buffer history lines",
    },
    RootSpec {
        action: PaletteAction::ScrollSpeed,
        category: PaletteCategory::Scrolling,
        title: "Scroll Wheel Speed",
        keywords: "scrolling speed lines wheel mouse",
    },
    RootSpec {
        action: PaletteAction::ScrollOnOutput,
        category: PaletteCategory::Scrolling,
        title: "Scroll on Output",
        keywords: "scrolling auto bottom output",
    },
    RootSpec {
        action: PaletteAction::ScrollOnInput,
        category: PaletteCategory::Scrolling,
        title: "Scroll on Input",
        keywords: "scrolling auto bottom typing input",
    },
    RootSpec {
        action: PaletteAction::ShowScrollbar,
        category: PaletteCategory::Scrolling,
        title: "Show Scrollbar",
        keywords: "scrolling scrollbar visibility thumb",
    },
    RootSpec {
        action: PaletteAction::ClearScrollback,
        category: PaletteCategory::Scrolling,
        title: "Clear Scrollback Buffer",
        keywords: "scrolling clear erase reset history",
    },
    RootSpec {
        action: PaletteAction::ScrollToTop,
        category: PaletteCategory::Scrolling,
        title: "Scroll to Top",
        keywords: "scrolling top oldest home",
    },
    RootSpec {
        action: PaletteAction::ScrollToBottom,
        category: PaletteCategory::Scrolling,
        title: "Scroll to Bottom",
        keywords: "scrolling bottom latest live end",
    },
    RootSpec {
        action: PaletteAction::DefaultWindowSize,
        category: PaletteCategory::Window,
        title: "Default Window Size",
        keywords: "window default size dimensions width height preset",
    },
    RootSpec {
        action: PaletteAction::DefaultWindowWidth,
        category: PaletteCategory::Window,
        title: "Default Window Width",
        keywords: "window default width px size",
    },
    RootSpec {
        action: PaletteAction::DefaultWindowHeight,
        category: PaletteCategory::Window,
        title: "Default Window Height",
        keywords: "window default height px size",
    },
    RootSpec {
        action: PaletteAction::UseCurrentWindowSize,
        category: PaletteCategory::Window,
        title: "Use Current Window Size",
        keywords: "window save current size default",
    },
    RootSpec {
        action: PaletteAction::ApplyDefaultWindowSize,
        category: PaletteCategory::Window,
        title: "Resize Window to Default Size",
        keywords: "window apply resize default size",
    },
    RootSpec {
        action: PaletteAction::ResetDefaultWindowSize,
        category: PaletteCategory::Window,
        title: "Reset Default Window Size",
        keywords: "window reset default 800 600",
    },
    RootSpec {
        action: PaletteAction::DefaultShell,
        category: PaletteCategory::Window,
        title: "Default Shell",
        keywords: "window terminal default shell bash zsh fish sh command profile",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl UiRect {
    pub fn contains(self, pos: PhysicalPosition<f64>) -> bool {
        pos.x >= f64::from(self.x)
            && pos.x < f64::from(self.x + self.width)
            && pos.y >= f64::from(self.y)
            && pos.y < f64::from(self.y + self.height)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteLayout {
    pub modal: UiRect,
    pub search: UiRect,
    pub tabs: Option<[(PaletteCategory, UiRect); 5]>,
    pub list: UiRect,
    pub row_height: u32,
    row_gap: u32,
    pub visible_rows: usize,
    pub footer: UiRect,
}

impl PaletteLayout {
    pub fn compute(
        window_size: PhysicalSize<u32>,
        row_count: usize,
        show_tabs: bool,
        scale: u32,
    ) -> Self {
        let padding = 12 * scale;
        let search_height = 34 * scale;
        let tabs_height = if show_tabs { 28 * scale } else { 0 };
        let tabs_gap = if show_tabs { 8 * scale } else { 0 };
        let row_height = 34 * scale;
        let footer_height = 22 * scale;
        let list_gap = 8 * scale;

        let win_w = window_size.width.max(1);
        let win_h = window_size.height.max(1);
        let modal_width = win_w
            .saturating_sub(24 * scale)
            .clamp(240 * scale, 580 * scale)
            .min(win_w);
        let modal_x = (win_w.saturating_sub(modal_width)) / 2;

        let inner_w = modal_width.saturating_sub(padding * 2);
        let available_h = win_h.saturating_sub(padding * 2);
        let fixed_overhead = padding * 2
            + search_height
            + tabs_gap
            + tabs_height
            + list_gap
            + footer_height
            + 6 * scale;
        let max_rows_fit =
            (available_h.saturating_sub(fixed_overhead) / row_height).max(1) as usize;
        let visible_rows = row_count
            .clamp(1, PALETTE_MAX_VISIBLE_ROWS)
            .min(max_rows_fit);
        let list_height = (visible_rows as u32) * row_height;
        let modal_height = (fixed_overhead + list_height).min(win_h);
        let modal_y = (win_h - modal_height) / 2;

        let search = UiRect {
            x: modal_x + padding,
            y: modal_y + padding,
            width: inner_w,
            height: search_height,
        };

        let tabs = if show_tabs {
            let tab_y = search.y + search.height + tabs_gap;
            let gap = 6 * scale;
            let total_gaps = gap * 4;
            let tab_w = inner_w.saturating_sub(total_gaps) / 5;
            Some([
                (
                    PaletteCategory::All,
                    UiRect {
                        x: modal_x + padding,
                        y: tab_y,
                        width: tab_w,
                        height: tabs_height,
                    },
                ),
                (
                    PaletteCategory::Theme,
                    UiRect {
                        x: modal_x + padding + (tab_w + gap),
                        y: tab_y,
                        width: tab_w,
                        height: tabs_height,
                    },
                ),
                (
                    PaletteCategory::Font,
                    UiRect {
                        x: modal_x + padding + (tab_w + gap) * 2,
                        y: tab_y,
                        width: tab_w,
                        height: tabs_height,
                    },
                ),
                (
                    PaletteCategory::Scrolling,
                    UiRect {
                        x: modal_x + padding + (tab_w + gap) * 3,
                        y: tab_y,
                        width: tab_w,
                        height: tabs_height,
                    },
                ),
                (
                    PaletteCategory::Window,
                    UiRect {
                        x: modal_x + padding + (tab_w + gap) * 4,
                        y: tab_y,
                        width: inner_w.saturating_sub((tab_w + gap) * 4),
                        height: tabs_height,
                    },
                ),
            ])
        } else {
            None
        };

        let list_y = search.y + search.height + tabs_gap + tabs_height + list_gap;
        let list = UiRect {
            x: modal_x + padding,
            y: list_y,
            width: inner_w,
            height: list_height,
        };
        let footer = UiRect {
            x: modal_x + padding,
            y: modal_y + modal_height.saturating_sub(footer_height + 6 * scale),
            width: inner_w,
            height: footer_height,
        };

        Self {
            modal: UiRect {
                x: modal_x,
                y: modal_y,
                width: modal_width,
                height: modal_height,
            },
            search,
            tabs,
            list,
            row_height,
            row_gap: 2 * scale,
            visible_rows,
            footer,
        }
    }

    pub fn row_rect(&self, visible_index: usize) -> UiRect {
        UiRect {
            x: self.list.x,
            y: self.list.y + (visible_index as u32) * self.row_height,
            width: self.list.width,
            height: self.row_height.saturating_sub(self.row_gap),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum UpdateDialog {
    Available(String),
    Finished(bool),
}

impl UpdateDialog {
    pub fn message(&self) -> String {
        match self {
            Self::Available(version) => {
                format!("New update available (Ferrite {version}). Install now?")
            }
            Self::Finished(true) => "Update installed. Reopen Ferrite to use it.".into(),
            Self::Finished(false) => "Update failed. Please try again later.".into(),
        }
    }

    pub fn choices(&self) -> &'static [&'static str] {
        match self {
            Self::Available(_) => &["Yes", "No"],
            Self::Finished(_) => &["OK"],
        }
    }

    pub fn layout(&self, size: PhysicalSize<u32>) -> PaletteLayout {
        PaletteLayout::compute(size, self.choices().len(), false, 1)
    }
}

pub struct CommandPalette {
    open: bool,
    backdrop_transition: Option<BackdropTransition>,
    view: PaletteView,
    category: PaletteCategory,
    query: String,
    selected: usize,
    list_scroll: usize,
    hovered_row: Option<usize>,
    hovered_tab: Option<PaletteCategory>,
    shells: Vec<ShellOption>,
    update: Option<UpdateDialog>,
    viewport: PhysicalSize<u32>,
    scale: u32,
}

impl Default for CommandPalette {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandPalette {
    pub fn new() -> Self {
        Self::with_shells(discover_shells())
    }

    pub fn with_shells(shells: Vec<ShellOption>) -> Self {
        Self {
            open: false,
            backdrop_transition: None,
            view: PaletteView::Root,
            category: PaletteCategory::All,
            query: String::new(),
            selected: 0,
            list_scroll: 0,
            hovered_row: None,
            hovered_tab: None,
            shells,
            update: None,
            viewport: PhysicalSize::new(u32::MAX, u32::MAX),
            scale: 1,
        }
    }

    pub fn set_viewport(&mut self, size: PhysicalSize<u32>, scale_factor: f64) {
        self.viewport = size;
        self.scale = scale_factor.round().max(1.0) as u32;
        self.ensure_selected_visible();
    }

    pub fn scale(&self) -> u32 {
        self.scale
    }

    pub fn layout(&self, size: PhysicalSize<u32>, row_count: usize) -> PaletteLayout {
        match &self.update {
            Some(dialog) => dialog.layout(size),
            None => PaletteLayout::compute(size, row_count, self.view.is_root(), self.scale),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn update_dialog(&self) -> Option<&UpdateDialog> {
        self.update.as_ref()
    }

    pub fn show_update(&mut self, update: UpdateDialog) {
        self.open();
        self.selected = update.choices().len() - 1;
        self.update = Some(update);
    }

    fn answer_update(&mut self, choice: usize) -> Option<String> {
        let dialog = self.update.take()?;
        self.set_open(false, Instant::now());
        match dialog {
            UpdateDialog::Available(version) if choice == 0 => Some(version),
            _ => None,
        }
    }

    pub fn update_key(&mut self, key: &Key) -> Option<String> {
        let count = self.update.as_ref()?.choices().len();
        match key {
            Key::Named(NamedKey::Escape) => self.answer_update(1),
            Key::Named(NamedKey::Enter) => self.answer_update(self.selected),
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::Tab) => {
                self.selected = (self.selected + 1) % count;
                None
            }
            Key::Character(c) if c.eq_ignore_ascii_case("y") => self.answer_update(0),
            Key::Character(c) if c.eq_ignore_ascii_case("n") => self.answer_update(1),
            _ => None,
        }
    }

    pub fn update_pointer(
        &mut self,
        pos: PhysicalPosition<f64>,
        size: PhysicalSize<u32>,
        click: bool,
    ) -> Option<String> {
        let dialog = self.update.as_ref()?;
        let layout = dialog.layout(size);
        self.hovered_row =
            (0..dialog.choices().len()).find(|index| layout.row_rect(*index).contains(pos));
        if click {
            return self.answer_update(self.hovered_row?);
        }
        None
    }

    pub fn backdrop_amount(&self, now: Instant) -> f32 {
        let target = if self.open { 1.0 } else { 0.0 };
        self.backdrop_transition
            .as_ref()
            .map_or(target, |transition| transition.amount(now, target))
    }

    pub fn is_backdrop_animating(&self, now: Instant) -> bool {
        self.backdrop_transition
            .as_ref()
            .is_some_and(|transition| now < transition.started + BACKDROP_DURATION)
    }

    fn set_open(&mut self, open: bool, now: Instant) {
        if self.open != open {
            self.backdrop_transition = Some(BackdropTransition {
                from: self.backdrop_amount(now),
                started: now,
            });
            self.open = open;
        }
    }

    pub fn view(&self) -> &PaletteView {
        &self.view
    }

    pub fn category(&self) -> PaletteCategory {
        self.category
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn list_scroll(&self) -> usize {
        self.list_scroll
    }

    pub fn hovered_row(&self) -> Option<usize> {
        self.hovered_row
    }

    pub fn hovered_tab(&self) -> Option<PaletteCategory> {
        self.hovered_tab
    }

    pub fn open(&mut self) {
        self.set_open(true, Instant::now());
        self.view = PaletteView::Root;
        self.category = PaletteCategory::All;
        self.query.clear();
        self.selected = 0;
        self.list_scroll = 0;
        self.hovered_row = None;
        self.hovered_tab = None;
    }

    pub fn close(&mut self, settings: &mut Settings) -> PaletteOutcome {
        let mut outcome = PaletteOutcome {
            needs_redraw: self.open,
            ..Default::default()
        };
        if self.revert_subpicker_preview(settings) {
            outcome.settings_changed = true;
        }
        self.set_open(false, Instant::now());
        self.view = PaletteView::Root;
        self.query.clear();
        self.selected = 0;
        self.list_scroll = 0;
        self.hovered_row = None;
        self.hovered_tab = None;
        outcome
    }

    pub fn toggle(&mut self, settings: &mut Settings) -> PaletteOutcome {
        if self.open {
            self.close(settings)
        } else {
            self.open();
            PaletteOutcome {
                needs_redraw: true,
                ..Default::default()
            }
        }
    }

    pub fn rows(&self, settings: &Settings, fonts: &[FontOption]) -> Vec<PaletteRow> {
        if let Some(dialog) = &self.update {
            return dialog
                .choices()
                .iter()
                .map(|choice| PaletteRow {
                    category: PaletteCategory::All,
                    title: choice.to_string(),
                    value: None,
                    adjustable: false,
                    active: false,
                    swatches: None,
                })
                .collect();
        }
        self.filtered_entries(settings, fonts)
            .into_iter()
            .map(|(_, row)| row)
            .collect()
    }

    pub fn handle_key(
        &mut self,
        key: &Key,
        text: Option<&str>,
        modifiers: ModifiersState,
        settings: &mut Settings,
        fonts: &[FontOption],
    ) -> PaletteOutcome {
        if !self.open {
            return PaletteOutcome::default();
        }

        match key {
            Key::Named(NamedKey::Escape) => {
                if !self.view.is_root() {
                    let reverted = self.revert_subpicker_preview(settings);
                    self.view = PaletteView::Root;
                    self.query.clear();
                    self.selected = 0;
                    self.list_scroll = 0;
                    self.hovered_row = None;
                    return PaletteOutcome {
                        settings_changed: reverted,
                        needs_redraw: true,
                        ..Default::default()
                    };
                }
                if !self.query.is_empty() {
                    self.query.clear();
                    self.selected = 0;
                    self.list_scroll = 0;
                    return PaletteOutcome {
                        needs_redraw: true,
                        ..Default::default()
                    };
                }
                return self.close(settings);
            }
            Key::Named(NamedKey::Tab) if self.view.is_root() => {
                self.category = if modifiers.shift_key() {
                    self.category.prev()
                } else {
                    self.category.next()
                };
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                return PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                };
            }
            Key::Named(NamedKey::ArrowUp) => {
                return self.move_selection(-1, settings, fonts);
            }
            Key::Named(NamedKey::ArrowDown) => {
                return self.move_selection(1, settings, fonts);
            }
            Key::Character(ch) if modifiers.control_key() && ch.eq_ignore_ascii_case("p") => {
                return self.move_selection(-1, settings, fonts);
            }
            Key::Character(ch) if modifiers.control_key() && ch.eq_ignore_ascii_case("n") => {
                return self.move_selection(1, settings, fonts);
            }
            Key::Named(NamedKey::ArrowLeft) if self.view.is_root() => {
                return self.adjust_selected(-1, settings, fonts);
            }
            Key::Named(NamedKey::ArrowRight) if self.view.is_root() => {
                return self.adjust_selected(1, settings, fonts);
            }
            Key::Named(NamedKey::Enter) => {
                return self.activate_selected(settings, fonts);
            }
            Key::Named(NamedKey::Backspace) => {
                if !self.query.is_empty() {
                    if modifiers.alt_key() || modifiers.control_key() {
                        delete_prev_word(&mut self.query);
                    } else {
                        self.query.pop();
                    }
                    self.selected = 0;
                    self.list_scroll = 0;
                    let preview_changed = self.apply_subpicker_preview(settings, fonts);
                    return PaletteOutcome {
                        settings_changed: preview_changed,
                        needs_redraw: true,
                        ..Default::default()
                    };
                }
                return PaletteOutcome::default();
            }
            _ => {}
        }

        if !modifiers.control_key() && !modifiers.alt_key() && !modifiers.super_key() {
            if let Some(input) = text.filter(|s| !s.is_empty()) {
                let filtered: String = input.chars().filter(|ch| !ch.is_control()).collect();
                if !filtered.is_empty() {
                    self.query.push_str(&filtered);
                    self.selected = 0;
                    self.list_scroll = 0;
                    self.hovered_row = None;
                    let preview_changed = self.apply_subpicker_preview(settings, fonts);
                    return PaletteOutcome {
                        settings_changed: preview_changed,
                        needs_redraw: true,
                        ..Default::default()
                    };
                }
            }
        }

        PaletteOutcome::default()
    }

    pub fn handle_pointer_move(
        &mut self,
        pos: PhysicalPosition<f64>,
        window_size: PhysicalSize<u32>,
        settings: &Settings,
        fonts: &[FontOption],
    ) -> bool {
        if !self.open {
            return false;
        }
        let entries = self.filtered_entries(settings, fonts);
        let layout = self.layout(window_size, entries.len());

        let new_tab = layout.tabs.and_then(|tabs| {
            tabs.into_iter()
                .find(|(_, rect)| rect.contains(pos))
                .map(|(cat, _)| cat)
        });

        let mut new_row = None;
        if layout.list.contains(pos) {
            for visible_idx in 0..layout.visible_rows {
                let abs_idx = self.list_scroll + visible_idx;
                if abs_idx < entries.len() && layout.row_rect(visible_idx).contains(pos) {
                    new_row = Some(abs_idx);
                    break;
                }
            }
        }

        let changed = new_tab != self.hovered_tab || new_row != self.hovered_row;
        self.hovered_tab = new_tab;
        self.hovered_row = new_row;
        changed
    }

    pub fn handle_click(
        &mut self,
        pos: PhysicalPosition<f64>,
        window_size: PhysicalSize<u32>,
        settings: &mut Settings,
        fonts: &[FontOption],
    ) -> PaletteOutcome {
        if !self.open {
            return PaletteOutcome::default();
        }
        let entries = self.filtered_entries(settings, fonts);
        let layout = self.layout(window_size, entries.len());

        if !layout.modal.contains(pos) {
            return self.close(settings);
        }

        if let Some(tabs) = layout.tabs {
            if let Some((cat, _)) = tabs.into_iter().find(|(_, rect)| rect.contains(pos)) {
                self.category = cat;
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                return PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                };
            }
        }

        if layout.list.contains(pos) {
            for visible_idx in 0..layout.visible_rows {
                let abs_idx = self.list_scroll + visible_idx;
                if abs_idx < entries.len() && layout.row_rect(visible_idx).contains(pos) {
                    self.selected = abs_idx;
                    return self.activate_selected(settings, fonts);
                }
            }
        }

        PaletteOutcome::default()
    }

    pub fn handle_wheel(
        &mut self,
        delta_lines: isize,
        window_size: PhysicalSize<u32>,
        settings: &Settings,
        fonts: &[FontOption],
    ) -> bool {
        if !self.open || delta_lines == 0 {
            return false;
        }
        let count = self.filtered_entries(settings, fonts).len();
        let layout = self.layout(window_size, count);
        let max_scroll = count.saturating_sub(layout.visible_rows);
        let next = if delta_lines > 0 {
            self.list_scroll.saturating_sub(delta_lines as usize)
        } else {
            self.list_scroll
                .saturating_add(delta_lines.unsigned_abs())
                .min(max_scroll)
        };
        if next != self.list_scroll {
            self.list_scroll = next;
            true
        } else {
            false
        }
    }

    fn move_selection(
        &mut self,
        delta: isize,
        settings: &mut Settings,
        fonts: &[FontOption],
    ) -> PaletteOutcome {
        let count = self.filtered_entries(settings, fonts).len();
        if count == 0 {
            return PaletteOutcome::default();
        }
        let next = (self.selected as isize + delta).rem_euclid(count as isize) as usize;
        self.selected = next;
        self.ensure_selected_visible();
        let preview_changed = self.apply_subpicker_preview(settings, fonts);
        PaletteOutcome {
            settings_changed: preview_changed,
            needs_redraw: true,
            ..Default::default()
        }
    }

    fn ensure_selected_visible(&mut self) {
        let visible_rows = self
            .layout(self.viewport, PALETTE_MAX_VISIBLE_ROWS)
            .visible_rows;
        if self.selected < self.list_scroll {
            self.list_scroll = self.selected;
        } else if self.selected >= self.list_scroll + visible_rows {
            self.list_scroll = self.selected + 1 - visible_rows;
        }
    }

    fn revert_subpicker_preview(&self, settings: &mut Settings) -> bool {
        match &self.view {
            PaletteView::Root => false,
            PaletteView::ThemePicker { original_theme } => {
                if settings.theme_index != *original_theme {
                    settings.theme_index = *original_theme;
                    true
                } else {
                    false
                }
            }
            PaletteView::FontFamilyPicker { original_font } => {
                if settings.font_family != *original_font {
                    settings.font_family = original_font.clone();
                    true
                } else {
                    false
                }
            }
            PaletteView::ScrollbackPicker { original_limit } => {
                if settings.scrollback_limit != *original_limit {
                    settings.scrollback_limit = *original_limit;
                    true
                } else {
                    false
                }
            }
            PaletteView::WindowSizePicker {
                original_width,
                original_height,
            } => {
                if settings.window_width != *original_width
                    || settings.window_height != *original_height
                {
                    settings.window_width = *original_width;
                    settings.window_height = *original_height;
                    true
                } else {
                    false
                }
            }
            PaletteView::ShellPicker { original_shell } => {
                if settings.default_shell != *original_shell {
                    settings.default_shell = original_shell.clone();
                    true
                } else {
                    false
                }
            }
        }
    }

    fn apply_subpicker_preview(&self, settings: &mut Settings, fonts: &[FontOption]) -> bool {
        if self.view.is_root() {
            return false;
        }
        let entries = self.filtered_entries(settings, fonts);
        let Some((kind, _)) = entries.get(self.selected) else {
            return false;
        };
        match kind {
            EntryKind::ThemeOption(idx) => {
                if settings.theme_index != *idx {
                    settings.theme_index = *idx;
                    true
                } else {
                    false
                }
            }
            EntryKind::FontOption(idx) => {
                if let Some(font) = fonts.get(*idx) {
                    if settings.font_family != font.name {
                        settings.font_family = font.name.clone();
                        return true;
                    }
                }
                false
            }
            EntryKind::ScrollbackOption(_)
            | EntryKind::WindowSizeOption(_, _)
            | EntryKind::ShellOption(_)
            | EntryKind::Root(_) => false,
        }
    }

    fn adjust_selected(
        &mut self,
        delta: isize,
        settings: &mut Settings,
        fonts: &[FontOption],
    ) -> PaletteOutcome {
        let entries = self.filtered_entries(settings, fonts);
        let Some((EntryKind::Root(action), _)) = entries.get(self.selected) else {
            return PaletteOutcome::default();
        };

        let mut window_command = None;
        let changed = match action {
            PaletteAction::SelectTheme | PaletteAction::NextTheme => {
                settings.step_theme(delta);
                true
            }
            PaletteAction::CornerRadius => {
                settings.step_corner_radius(delta);
                true
            }
            PaletteAction::SelectFontFamily => {
                settings.step_font_family(fonts, delta);
                true
            }
            PaletteAction::FontSize => {
                let prev = settings.font_size;
                settings.step_font_size(delta as i32);
                settings.font_size != prev
            }
            PaletteAction::LineHeight => {
                settings.step_line_height(delta);
                true
            }
            PaletteAction::ScrollbackLimit => {
                settings.step_scrollback_limit(delta);
                true
            }
            PaletteAction::ScrollSpeed => {
                let prev = settings.scroll_speed;
                settings.step_scroll_speed(delta as i32);
                settings.scroll_speed != prev
            }
            PaletteAction::ScrollOnOutput => {
                settings.scroll_on_output = !settings.scroll_on_output;
                true
            }
            PaletteAction::ScrollOnInput => {
                settings.scroll_on_input = !settings.scroll_on_input;
                true
            }
            PaletteAction::ShowScrollbar => {
                settings.show_scrollbar = !settings.show_scrollbar;
                true
            }
            PaletteAction::DefaultWindowSize => {
                settings.step_window_size_preset(delta);
                window_command = Some(WindowCommand::ResizeToDefault);
                true
            }
            PaletteAction::DefaultWindowWidth => {
                let prev = settings.window_width;
                settings.step_window_width(delta as i32 * 40);
                let changed = settings.window_width != prev;
                if changed {
                    window_command = Some(WindowCommand::ResizeToDefault);
                }
                changed
            }
            PaletteAction::DefaultWindowHeight => {
                let prev = settings.window_height;
                settings.step_window_height(delta as i32 * 40);
                let changed = settings.window_height != prev;
                if changed {
                    window_command = Some(WindowCommand::ResizeToDefault);
                }
                changed
            }
            PaletteAction::DefaultShell => {
                let prev = settings.default_shell.clone();
                settings.step_default_shell(&self.shells, delta);
                settings.default_shell != prev
            }
            PaletteAction::IncreaseFontSize
            | PaletteAction::DecreaseFontSize
            | PaletteAction::ResetFontSize
            | PaletteAction::ClearScrollback
            | PaletteAction::ScrollToTop
            | PaletteAction::ScrollToBottom
            | PaletteAction::UseCurrentWindowSize
            | PaletteAction::ApplyDefaultWindowSize
            | PaletteAction::ResetDefaultWindowSize => false,
        };

        PaletteOutcome {
            settings_changed: changed,
            save_settings: changed,
            scroll_command: None,
            window_command,
            needs_redraw: changed,
        }
    }

    fn activate_selected(
        &mut self,
        settings: &mut Settings,
        fonts: &[FontOption],
    ) -> PaletteOutcome {
        let entries = self.filtered_entries(settings, fonts);
        let Some((kind, _)) = entries.get(self.selected).cloned() else {
            return PaletteOutcome::default();
        };

        match kind {
            EntryKind::Root(PaletteAction::SelectTheme) => {
                self.view = PaletteView::ThemePicker {
                    original_theme: settings.theme_index,
                };
                self.query.clear();
                self.selected = settings.theme_index.min(THEMES.len().saturating_sub(1));
                self.list_scroll = 0;
                self.ensure_selected_visible();
                self.hovered_row = None;
                PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::SelectFontFamily) => {
                self.view = PaletteView::FontFamilyPicker {
                    original_font: settings.font_family.clone(),
                };
                self.query.clear();
                self.selected = fonts
                    .iter()
                    .position(|f| f.name.eq_ignore_ascii_case(&settings.font_family))
                    .unwrap_or(0);
                self.list_scroll = 0;
                self.ensure_selected_visible();
                self.hovered_row = None;
                PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ScrollbackLimit) => {
                self.view = PaletteView::ScrollbackPicker {
                    original_limit: settings.scrollback_limit,
                };
                self.query.clear();
                self.selected = SCROLLBACK_PRESETS
                    .iter()
                    .position(|&limit| limit == settings.scrollback_limit)
                    .unwrap_or(0);
                self.list_scroll = 0;
                self.ensure_selected_visible();
                self.hovered_row = None;
                PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::NextTheme) => {
                settings.step_theme(1);
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::CornerRadius) => {
                settings.step_corner_radius(1);
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::FontSize)
            | EntryKind::Root(PaletteAction::IncreaseFontSize) => {
                let prev = settings.font_size;
                settings.step_font_size(2);
                let changed = settings.font_size != prev;
                PaletteOutcome {
                    settings_changed: changed,
                    save_settings: changed,
                    needs_redraw: changed,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::DecreaseFontSize) => {
                let prev = settings.font_size;
                settings.step_font_size(-2);
                let changed = settings.font_size != prev;
                PaletteOutcome {
                    settings_changed: changed,
                    save_settings: changed,
                    needs_redraw: changed,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ResetFontSize) => {
                settings.reset_font_size();
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::LineHeight) => {
                settings.step_line_height(1);
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ScrollSpeed) => {
                if settings.scroll_speed >= crate::settings::MAX_SCROLL_SPEED {
                    settings.scroll_speed = crate::settings::MIN_SCROLL_SPEED;
                } else {
                    settings.step_scroll_speed(1);
                }
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ScrollOnOutput) => {
                settings.scroll_on_output = !settings.scroll_on_output;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ScrollOnInput) => {
                settings.scroll_on_input = !settings.scroll_on_input;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ShowScrollbar) => {
                settings.show_scrollbar = !settings.show_scrollbar;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ClearScrollback) => {
                self.close(settings);
                PaletteOutcome {
                    scroll_command: Some(ScrollCommand::ClearScrollback),
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ScrollToTop) => {
                self.close(settings);
                PaletteOutcome {
                    scroll_command: Some(ScrollCommand::ScrollToTop),
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::ScrollToBottom) => {
                self.close(settings);
                PaletteOutcome {
                    scroll_command: Some(ScrollCommand::ScrollToBottom),
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::DefaultWindowSize) => {
                self.view = PaletteView::WindowSizePicker {
                    original_width: settings.window_width,
                    original_height: settings.window_height,
                };
                self.query.clear();
                self.selected = WINDOW_SIZE_PRESETS
                    .iter()
                    .position(|&(w, h)| w == settings.window_width && h == settings.window_height)
                    .unwrap_or(0);
                self.list_scroll = 0;
                self.ensure_selected_visible();
                self.hovered_row = None;
                PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::DefaultWindowWidth) => {
                let prev = settings.window_width;
                settings.step_window_width(40);
                let changed = settings.window_width != prev;
                PaletteOutcome {
                    settings_changed: changed,
                    save_settings: changed,
                    window_command: changed.then_some(WindowCommand::ResizeToDefault),
                    needs_redraw: changed,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::DefaultWindowHeight) => {
                let prev = settings.window_height;
                settings.step_window_height(40);
                let changed = settings.window_height != prev;
                PaletteOutcome {
                    settings_changed: changed,
                    save_settings: changed,
                    window_command: changed.then_some(WindowCommand::ResizeToDefault),
                    needs_redraw: changed,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::UseCurrentWindowSize) => PaletteOutcome {
                window_command: Some(WindowCommand::UseCurrentSize),
                needs_redraw: true,
                ..Default::default()
            },
            EntryKind::Root(PaletteAction::ApplyDefaultWindowSize) => PaletteOutcome {
                window_command: Some(WindowCommand::ResizeToDefault),
                needs_redraw: true,
                ..Default::default()
            },
            EntryKind::Root(PaletteAction::ResetDefaultWindowSize) => {
                settings.reset_window_size();
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    window_command: Some(WindowCommand::ResizeToDefault),
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::Root(PaletteAction::DefaultShell) => {
                self.view = PaletteView::ShellPicker {
                    original_shell: settings.default_shell.clone(),
                };
                self.query.clear();
                self.selected = self
                    .shells
                    .iter()
                    .position(|shell| shell.path == settings.default_shell)
                    .unwrap_or(0);
                self.list_scroll = 0;
                self.ensure_selected_visible();
                self.hovered_row = None;
                PaletteOutcome {
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::ThemeOption(idx) => {
                settings.theme_index = idx;
                self.view = PaletteView::Root;
                self.query.clear();
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::FontOption(idx) => {
                if let Some(font) = fonts.get(idx) {
                    settings.font_family = font.name.clone();
                }
                self.view = PaletteView::Root;
                self.query.clear();
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::ScrollbackOption(limit) => {
                settings.scrollback_limit = limit;
                self.view = PaletteView::Root;
                self.query.clear();
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::WindowSizeOption(width, height) => {
                settings.set_window_size(width, height);
                self.view = PaletteView::Root;
                self.query.clear();
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    window_command: Some(WindowCommand::ResizeToDefault),
                    needs_redraw: true,
                    ..Default::default()
                }
            }
            EntryKind::ShellOption(idx) => {
                let chosen = self.shells.get(idx).and_then(|s| s.path.clone());
                settings.set_default_shell(chosen);
                self.view = PaletteView::Root;
                self.query.clear();
                self.selected = 0;
                self.list_scroll = 0;
                self.hovered_row = None;
                PaletteOutcome {
                    settings_changed: true,
                    save_settings: true,
                    needs_redraw: true,
                    ..Default::default()
                }
            }
        }
    }

    fn filtered_entries(
        &self,
        settings: &Settings,
        fonts: &[FontOption],
    ) -> Vec<(EntryKind, PaletteRow)> {
        match &self.view {
            PaletteView::Root => ROOT_SPECS
                .iter()
                .filter(|spec| !crate::MACOS || spec.action != PaletteAction::CornerRadius)
                .filter(|spec| {
                    self.category == PaletteCategory::All || spec.category == self.category
                })
                .filter_map(|spec| {
                    let (value, adjustable) = root_action_value(spec.action, settings);
                    let value_ref = value.as_deref().unwrap_or("");
                    if !matches_query(
                        &self.query,
                        &[spec.category.label(), spec.title, spec.keywords, value_ref],
                    ) {
                        return None;
                    }
                    Some((
                        EntryKind::Root(spec.action),
                        PaletteRow {
                            category: spec.category,
                            title: spec.title.to_owned(),
                            value,
                            adjustable,
                            active: false,
                            swatches: None,
                        },
                    ))
                })
                .collect(),
            PaletteView::ThemePicker { .. } => THEMES
                .iter()
                .enumerate()
                .filter_map(|(idx, theme)| {
                    if !matches_query(&self.query, &[theme.name, theme.id]) {
                        return None;
                    }
                    Some((
                        EntryKind::ThemeOption(idx),
                        PaletteRow {
                            category: PaletteCategory::Theme,
                            title: theme.name.to_owned(),
                            value: Some(if settings.theme_index == idx {
                                "Active".to_owned()
                            } else {
                                "Preview".to_owned()
                            }),
                            adjustable: false,
                            active: settings.theme_index == idx,
                            swatches: Some([
                                theme.bg,
                                theme.fg,
                                theme.ansi[1],
                                theme.ansi[2],
                                theme.ansi[4],
                            ]),
                        },
                    ))
                })
                .collect(),
            PaletteView::FontFamilyPicker { .. } => fonts
                .iter()
                .enumerate()
                .filter_map(|(idx, font)| {
                    let kind_label = if font.path.is_none() {
                        "Bundled"
                    } else {
                        "System"
                    };
                    if !matches_query(&self.query, &[&font.name, kind_label]) {
                        return None;
                    }
                    let active = settings.font_family.eq_ignore_ascii_case(&font.name);
                    Some((
                        EntryKind::FontOption(idx),
                        PaletteRow {
                            category: PaletteCategory::Font,
                            title: font.name.clone(),
                            value: Some(if active {
                                "Active".to_owned()
                            } else {
                                kind_label.to_owned()
                            }),
                            adjustable: false,
                            active,
                            swatches: None,
                        },
                    ))
                })
                .collect(),
            PaletteView::ScrollbackPicker { .. } => SCROLLBACK_PRESETS
                .iter()
                .filter_map(|&limit| {
                    let label = format_scrollback_limit(limit);
                    if !matches_query(&self.query, &[&label, "scrollback lines"]) {
                        return None;
                    }
                    let active = settings.scrollback_limit == limit;
                    Some((
                        EntryKind::ScrollbackOption(limit),
                        PaletteRow {
                            category: PaletteCategory::Scrolling,
                            title: label,
                            value: active.then(|| "Active".to_owned()),
                            adjustable: false,
                            active,
                            swatches: None,
                        },
                    ))
                })
                .collect(),
            PaletteView::WindowSizePicker { .. } => WINDOW_SIZE_PRESETS
                .iter()
                .filter_map(|&(width, height)| {
                    let label = format!("{width} x {height}");
                    if !matches_query(&self.query, &[&label, "window size px"]) {
                        return None;
                    }
                    let active = settings.window_width == width && settings.window_height == height;
                    Some((
                        EntryKind::WindowSizeOption(width, height),
                        PaletteRow {
                            category: PaletteCategory::Window,
                            title: label,
                            value: active.then(|| "Active".to_owned()),
                            adjustable: false,
                            active,
                            swatches: None,
                        },
                    ))
                })
                .collect(),
            PaletteView::ShellPicker { .. } => self
                .shells
                .iter()
                .enumerate()
                .filter_map(|(idx, shell)| {
                    let path_label = shell.path.as_deref().unwrap_or("system default");
                    if !matches_query(&self.query, &[&shell.name, path_label, "shell terminal"]) {
                        return None;
                    }
                    let active = settings.default_shell == shell.path;
                    Some((
                        EntryKind::ShellOption(idx),
                        PaletteRow {
                            category: PaletteCategory::Window,
                            title: shell.name.clone(),
                            value: Some(if active {
                                "Active".to_owned()
                            } else {
                                shell.path.clone().unwrap_or_else(|| "$SHELL".to_owned())
                            }),
                            adjustable: false,
                            active,
                            swatches: None,
                        },
                    ))
                })
                .collect(),
        }
    }
}

fn root_action_value(action: PaletteAction, settings: &Settings) -> (Option<String>, bool) {
    let font_unit = if crate::MACOS { "pt" } else { "px" };
    match action {
        PaletteAction::SelectTheme => (Some(settings.theme().name.to_owned()), true),
        PaletteAction::NextTheme => (Some(settings.theme().name.to_owned()), false),
        PaletteAction::CornerRadius => (Some(format!("{} px", settings.corner_radius)), true),
        PaletteAction::SelectFontFamily => (Some(settings.font_family.clone()), true),
        PaletteAction::FontSize => (Some(format!("{} {font_unit}", settings.font_size)), true),
        PaletteAction::IncreaseFontSize => (Some(format!("+2 {font_unit}")), false),
        PaletteAction::DecreaseFontSize => (Some(format!("-2 {font_unit}")), false),
        PaletteAction::ResetFontSize => (Some(format!("{DEFAULT_FONT_SIZE} {font_unit}")), false),
        PaletteAction::LineHeight => (
            Some(format!(
                "{:.1}x",
                settings.line_height_percent as f32 / 100.0
            )),
            true,
        ),
        PaletteAction::ScrollbackLimit => (
            Some(format_scrollback_limit(settings.scrollback_limit)),
            true,
        ),
        PaletteAction::ScrollSpeed => (Some(format!("{} lines", settings.scroll_speed)), true),
        PaletteAction::ScrollOnOutput => (Some(on_off(settings.scroll_on_output).to_owned()), true),
        PaletteAction::ScrollOnInput => (Some(on_off(settings.scroll_on_input).to_owned()), true),
        PaletteAction::ShowScrollbar => (Some(on_off(settings.show_scrollbar).to_owned()), true),
        PaletteAction::ClearScrollback
        | PaletteAction::ScrollToTop
        | PaletteAction::ScrollToBottom
        | PaletteAction::UseCurrentWindowSize
        | PaletteAction::ApplyDefaultWindowSize => (None, false),
        PaletteAction::DefaultWindowSize => (
            Some(format!(
                "{} x {}",
                settings.window_width, settings.window_height
            )),
            true,
        ),
        PaletteAction::DefaultWindowWidth => (Some(format!("{} px", settings.window_width)), true),
        PaletteAction::DefaultWindowHeight => {
            (Some(format!("{} px", settings.window_height)), true)
        }
        PaletteAction::ResetDefaultWindowSize => (
            Some(format!("{DEFAULT_WINDOW_WIDTH} x {DEFAULT_WINDOW_HEIGHT}")),
            false,
        ),
        PaletteAction::DefaultShell => (Some(settings.default_shell_label()), true),
    }
}

fn format_scrollback_limit(limit: usize) -> String {
    if limit == 0 {
        "Off (0 lines)".to_owned()
    } else {
        format!("{limit} lines")
    }
}

fn delete_prev_word(text: &mut String) {
    while text
        .chars()
        .next_back()
        .is_some_and(|ch| !ch.is_alphanumeric())
    {
        text.pop();
    }
    while text.chars().next_back().is_some_and(char::is_alphanumeric) {
        text.pop();
    }
}

fn on_off(value: bool) -> &'static str {
    if value {
        "On"
    } else {
        "Off"
    }
}

fn matches_query(query: &str, haystack_parts: &[&str]) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    query.split_whitespace().all(|token| {
        let token = token.to_ascii_lowercase();
        haystack_parts
            .iter()
            .any(|part| part.to_ascii_lowercase().contains(&token))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::BUNDLED_FONT_NAME;
    use std::path::PathBuf;

    #[test]
    fn update_dialog_requires_an_affirmative_choice() {
        let mut palette = CommandPalette::with_shells(vec![]);
        let prompt = UpdateDialog::Available("1.0.3".into());
        assert_eq!(
            prompt.message(),
            "New update available (Ferrite 1.0.3). Install now?"
        );
        palette.show_update(prompt);
        assert_eq!(palette.update_key(&Key::Named(NamedKey::Enter)), None);
        assert!(!palette.is_open());

        palette.show_update(UpdateDialog::Available("1.0.3".into()));
        palette.update_key(&Key::Named(NamedKey::ArrowUp));
        assert_eq!(
            palette.update_key(&Key::Named(NamedKey::Enter)).as_deref(),
            Some("1.0.3")
        );
        assert!(!palette.is_open());

        let size = PhysicalSize::new(500, 400);
        for (index, accepted) in [(0, true), (1, false)] {
            let dialog = UpdateDialog::Available("1.0.3".into());
            let row = dialog.layout(size).row_rect(index);
            palette.show_update(dialog);
            let pos = PhysicalPosition::new(f64::from(row.x + 10), f64::from(row.y + 10));
            assert_eq!(palette.update_pointer(pos, size, false), None);
            assert!(palette.is_open());
            assert_eq!(palette.update_pointer(pos, size, true).is_some(), accepted);
            assert!(!palette.is_open());
        }
    }

    fn test_fonts() -> Vec<FontOption> {
        vec![
            FontOption {
                name: BUNDLED_FONT_NAME.to_owned(),
                path: None,
            },
            FontOption {
                name: "Hack".to_owned(),
                path: Some(PathBuf::from("/usr/share/fonts/Hack-Regular.ttf")),
            },
            FontOption {
                name: "IBM Plex Mono".to_owned(),
                path: Some(PathBuf::from("/usr/share/fonts/IBMPlexMono-Regular.ttf")),
            },
        ]
    }

    #[test]
    fn palette_stays_centered_as_its_height_changes() {
        let size = PhysicalSize::new(1200, 800);
        for (row_count, show_tabs) in [(1, true), (20, true), (20, false)] {
            let modal = PaletteLayout::compute(size, row_count, show_tabs, 1).modal;
            assert_eq!(modal.x * 2 + modal.width, size.width);
            assert_eq!(modal.y * 2 + modal.height, size.height);
        }
    }

    #[test]
    fn palette_backdrop_eases_without_bouncing_and_reverses_without_jumping() {
        let mut palette = CommandPalette::with_shells(Vec::new());
        let start = Instant::now();
        palette.set_open(true, start);

        assert_eq!(palette.backdrop_amount(start), 0.0);
        let early = palette.backdrop_amount(start + Duration::from_millis(80));
        let reverse = start + Duration::from_millis(160);
        let amount = palette.backdrop_amount(reverse);
        assert!(early > 0.0 && early < amount && amount < 1.0);
        assert!(early > amount - early);
        assert_eq!(palette.backdrop_amount(start + BACKDROP_DURATION), 1.0);

        palette.set_open(false, reverse);
        assert_eq!(palette.backdrop_amount(reverse), amount);
        assert!(palette.is_backdrop_animating(reverse));
        let closing_early = palette.backdrop_amount(reverse + Duration::from_millis(80));
        let closing_late = palette.backdrop_amount(reverse + Duration::from_millis(160));
        assert!(closing_late > 0.0 && closing_late < closing_early && closing_early < amount);
        assert_eq!(palette.backdrop_amount(reverse + BACKDROP_DURATION), 0.0);
        assert!(!palette.is_backdrop_animating(reverse + BACKDROP_DURATION));
    }

    #[test]
    fn palette_lists_and_filters_theme_font_and_scrolling_settings() {
        let mut palette = CommandPalette::new();
        let mut settings = Settings::default();
        let fonts = test_fonts();
        palette.open();

        let all_rows = palette.rows(&settings, &fonts);
        assert!(all_rows
            .iter()
            .any(|r| r.category == PaletteCategory::Theme));
        assert!(all_rows.iter().any(|r| r.category == PaletteCategory::Font));
        assert!(all_rows
            .iter()
            .any(|r| r.category == PaletteCategory::Scrolling));
        assert!(all_rows
            .iter()
            .any(|r| r.category == PaletteCategory::Window));

        // Tab cycles category filters.
        palette.handle_key(
            &Key::Named(NamedKey::Tab),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.category(), PaletteCategory::Theme);
        assert!(palette
            .rows(&settings, &fonts)
            .iter()
            .all(|r| r.category == PaletteCategory::Theme));

        palette.handle_key(
            &Key::Named(NamedKey::Tab),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.category(), PaletteCategory::Font);
        assert!(palette
            .rows(&settings, &fonts)
            .iter()
            .all(|r| r.category == PaletteCategory::Font));

        palette.handle_key(
            &Key::Named(NamedKey::Tab),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.category(), PaletteCategory::Scrolling);
        assert!(palette
            .rows(&settings, &fonts)
            .iter()
            .all(|r| r.category == PaletteCategory::Scrolling));

        palette.handle_key(
            &Key::Named(NamedKey::Tab),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.category(), PaletteCategory::Window);
        assert!(palette
            .rows(&settings, &fonts)
            .iter()
            .all(|r| r.category == PaletteCategory::Window));

        // Text filtering narrows results across title and category.
        palette.handle_key(
            &Key::Named(NamedKey::Tab),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.category(), PaletteCategory::All);
        palette.handle_key(
            &Key::Character("speed".into()),
            Some("speed"),
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let filtered = palette.rows(&settings, &fonts);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Scroll Wheel Speed");
    }

    #[test]
    fn root_left_right_adjusts_settings_in_place() {
        let mut palette = CommandPalette::new();
        let mut settings = Settings::default();
        let fonts = test_fonts();
        palette.open();

        // First item is Select Color Theme.
        let outcome = palette.handle_key(
            &Key::Named(NamedKey::ArrowRight),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(outcome.settings_changed);
        assert!(outcome.save_settings);
        assert_eq!(settings.theme_index, 1);

        // Move to Font Size and adjust.
        let font_size_row = palette
            .rows(&settings, &fonts)
            .iter()
            .position(|row| row.title == "Font Size")
            .unwrap();
        for _ in 0..font_size_row {
            palette.handle_key(
                &Key::Named(NamedKey::ArrowDown),
                None,
                ModifiersState::empty(),
                &mut settings,
                &fonts,
            );
        }
        assert_eq!(
            palette.rows(&settings, &fonts)[palette.selected()].title,
            "Font Size"
        );
        palette.handle_key(
            &Key::Named(NamedKey::ArrowRight),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(settings.font_size, crate::settings::DEFAULT_FONT_SIZE + 1);
    }

    #[test]
    fn theme_and_font_pickers_preview_live_and_revert_on_escape_or_commit_on_enter() {
        let mut palette = CommandPalette::new();
        let mut settings = Settings::default();
        let fonts = test_fonts();
        palette.open();

        // Enter ThemePicker.
        palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(matches!(palette.view(), PaletteView::ThemePicker { .. }));
        assert!(palette.rows(&settings, &fonts)[0].swatches.is_some());

        // Move down -> live preview without saving.
        let preview = palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(preview.settings_changed);
        assert!(!preview.save_settings);
        assert_eq!(settings.theme_index, 1);

        // Escape reverts live preview back to 0.
        let revert = palette.handle_key(
            &Key::Named(NamedKey::Escape),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(revert.settings_changed);
        assert_eq!(settings.theme_index, 0);
        assert!(palette.view().is_root());

        // Re-enter ThemePicker, move down twice, and Enter commits.
        palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let commit = palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(commit.settings_changed);
        assert!(commit.save_settings);
        assert_eq!(settings.theme_index, 2);
        assert!(palette.view().is_root());

        // Switch to FontFamilyPicker, preview Hack, and commit.
        let font_family_row = palette
            .rows(&settings, &fonts)
            .iter()
            .position(|row| row.title == "Select Font Family")
            .unwrap();
        for _ in 0..font_family_row {
            palette.handle_key(
                &Key::Named(NamedKey::ArrowDown),
                None,
                ModifiersState::empty(),
                &mut settings,
                &fonts,
            );
        }
        palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(matches!(
            palette.view(),
            PaletteView::FontFamilyPicker { .. }
        ));
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(settings.font_family, "Hack");
        let font_commit = palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(font_commit.save_settings);
        assert_eq!(settings.font_family, "Hack");
    }

    #[test]
    fn mouse_clicks_switch_tabs_activate_rows_and_close_outside_modal() {
        let mut palette = CommandPalette::new();
        let mut settings = Settings::default();
        let fonts = test_fonts();
        let win = PhysicalSize::new(800, 600);
        palette.open();

        let rows = palette.rows(&settings, &fonts);
        let layout = PaletteLayout::compute(win, rows.len(), true, 1);

        // Click on the Scrolling tab.
        let (_, scrolling_tab) = layout.tabs.unwrap()[3];
        let tab_pos = PhysicalPosition::new(
            f64::from(scrolling_tab.x + 10),
            f64::from(scrolling_tab.y + 10),
        );
        palette.handle_click(tab_pos, win, &mut settings, &fonts);
        assert_eq!(palette.category(), PaletteCategory::Scrolling);

        // Click on Clear Scrollback row.
        let scrolling_rows = palette.rows(&settings, &fonts);
        let clear_idx = scrolling_rows
            .iter()
            .position(|r| r.title == "Clear Scrollback Buffer")
            .unwrap();
        let scrolling_layout = PaletteLayout::compute(win, scrolling_rows.len(), true, 1);
        let row_rect = scrolling_layout.row_rect(clear_idx);
        let outcome = palette.handle_click(
            PhysicalPosition::new(f64::from(row_rect.x + 10), f64::from(row_rect.y + 10)),
            win,
            &mut settings,
            &fonts,
        );
        assert_eq!(outcome.scroll_command, Some(ScrollCommand::ClearScrollback));
        assert!(!palette.is_open());

        // Re-open and click outside modal closes it.
        palette.open();
        let outside = PhysicalPosition::new(5.0, 5.0);
        palette.handle_click(outside, win, &mut settings, &fonts);
        assert!(!palette.is_open());
    }

    #[test]
    fn alt_backspace_deletes_previous_word_in_palette_search() {
        let mut palette = CommandPalette::new();
        let mut settings = Settings::default();
        let fonts = test_fonts();
        palette.open();

        palette.handle_key(
            &Key::Character("scroll wheel ".into()),
            Some("scroll wheel "),
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.query(), "scroll wheel ");

        palette.handle_key(
            &Key::Named(NamedKey::Backspace),
            None,
            ModifiersState::ALT,
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.query(), "scroll ");

        palette.handle_key(
            &Key::Named(NamedKey::Backspace),
            None,
            ModifiersState::ALT,
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.query(), "");
    }

    #[test]
    fn window_size_section_updates_presets_dimensions_and_commands() {
        let mut palette = CommandPalette::new();
        let mut settings = Settings::default();
        settings.set_window_size(800, 600);
        let fonts = test_fonts();
        palette.open();

        // Switch to Window tab (Shift+Tab from All wraps to Window).
        palette.handle_key(
            &Key::Named(NamedKey::Tab),
            None,
            ModifiersState::SHIFT,
            &mut settings,
            &fonts,
        );
        assert_eq!(palette.category(), PaletteCategory::Window);

        // Right arrow on Default Window Size steps preset and requests resize.
        let step = palette.handle_key(
            &Key::Named(NamedKey::ArrowRight),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(step.settings_changed);
        assert!(step.save_settings);
        assert_eq!(step.window_command, Some(WindowCommand::ResizeToDefault));
        assert_eq!((settings.window_width, settings.window_height), (960, 640));

        // Enter opens WindowSizePicker; select 1280 x 720 and commit.
        palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(matches!(
            palette.view(),
            PaletteView::WindowSizePicker { .. }
        ));
        palette.handle_key(
            &Key::Character("1280".into()),
            Some("1280"),
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let commit = palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(commit.save_settings);
        assert_eq!(commit.window_command, Some(WindowCommand::ResizeToDefault));
        assert_eq!((settings.window_width, settings.window_height), (1280, 720));

        // Adjust width in Root via Left arrow.
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let width_step = palette.handle_key(
            &Key::Named(NamedKey::ArrowLeft),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(
            width_step.window_command,
            Some(WindowCommand::ResizeToDefault)
        );
        assert_eq!(settings.window_width, 1240);

        // Trigger Use Current Window Size and Reset Default Window Size.
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let use_current = palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(
            use_current.window_command,
            Some(WindowCommand::UseCurrentSize)
        );

        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let reset = palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert_eq!(reset.window_command, Some(WindowCommand::ResizeToDefault));
        assert_eq!(
            (settings.window_width, settings.window_height),
            (DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)
        );
    }

    #[test]
    fn default_shell_cycles_and_picks_shells_without_mutating_until_commit() {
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
        let mut palette = CommandPalette::with_shells(shells);
        let mut settings = Settings::default();
        let fonts = test_fonts();
        palette.open();

        // Filter to Default Shell.
        palette.handle_key(
            &Key::Character("shell".into()),
            Some("shell"),
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let filtered = palette.rows(&settings, &fonts);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Default Shell");
        assert_eq!(filtered[0].category, PaletteCategory::Window);

        // Right arrow in Root cycles default_shell and saves.
        let step = palette.handle_key(
            &Key::Named(NamedKey::ArrowRight),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(step.settings_changed);
        assert!(step.save_settings);
        assert_eq!(settings.default_shell.as_deref(), Some("/bin/bash"));

        // Enter opens ShellPicker; moving down does NOT change settings until Enter.
        palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(matches!(palette.view(), PaletteView::ShellPicker { .. }));
        let browse = palette.handle_key(
            &Key::Named(NamedKey::ArrowDown),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(!browse.settings_changed);
        assert_eq!(settings.default_shell.as_deref(), Some("/bin/bash"));

        // Escape cancels ShellPicker without changing default_shell.
        let cancel = palette.handle_key(
            &Key::Named(NamedKey::Escape),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(!cancel.settings_changed);
        assert_eq!(settings.default_shell.as_deref(), Some("/bin/bash"));
        assert!(palette.view().is_root());

        // Re-open ShellPicker, filter for zsh, and commit with Enter.
        palette.handle_key(
            &Key::Character("shell".into()),
            Some("shell"),
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        palette.handle_key(
            &Key::Character("zsh".into()),
            Some("zsh"),
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        let commit = palette.handle_key(
            &Key::Named(NamedKey::Enter),
            None,
            ModifiersState::empty(),
            &mut settings,
            &fonts,
        );
        assert!(commit.settings_changed);
        assert!(commit.save_settings);
        assert_eq!(settings.default_shell.as_deref(), Some("/usr/bin/zsh"));
        assert!(palette.view().is_root());
    }
}
