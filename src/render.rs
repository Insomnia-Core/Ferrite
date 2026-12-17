use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::time::Instant;

use fontdue::{Font, FontSettings, Metrics};
use winit::dpi::PhysicalSize;

use crate::palette::{CommandPalette, PaletteCategory};
use crate::selection::SelectionRange;
use crate::settings::{
    FontOption, Settings, BUNDLED_FONT_NAME, DEFAULT_FONT_SIZE, JETBRAINS_MONO_NERD_FONT_NAME,
};
use crate::surface::WindowSurface;
use crate::terminal::Terminal;
use crate::window_chrome::{
    scrollbar_rect, ChromeButton, WindowChrome, CONTROLS_HEIGHT, ROUNDED_CORNERS,
};

const UI_ICON_SIZE: f32 = 20.0;
const CONTROLS_FADE_HEIGHT: u32 = 20;
const CONTROLS_FADE_WIDTH: usize = 24;
const CONTROLS_CORNER_RADIUS: f32 = 12.0;
const PALETTE_BLUR_RADIUS: usize = 8;
const UI_TEXT_SIZE: f32 = 14.0;
const UI_SMALL_SIZE: f32 = 12.0;

pub struct FrameContext<'a> {
    pub terminal: &'a Terminal,
    pub size: PhysicalSize<u32>,
    pub chrome: &'a WindowChrome,
    pub now: Instant,
    pub maximized: bool,
    pub corner_radius: u32,
    pub settings: &'a Settings,
    pub fonts: &'a [FontOption],
    pub palette: &'a CommandPalette,
    pub selection: Option<SelectionRange>,
    pub scrollbar_active: bool,
}

struct Glyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

pub struct Renderer {
    primary_font: Option<Font>,
    fallback_font: Font,
    active_font_name: String,
    font_size: f32,
    line_height_percent: u32,
    terminal_glyphs: HashMap<(char, u8), Glyph>,
    ui_glyphs: HashMap<(char, u16), Glyph>,
    blur_buffer: Vec<u32>,
    cell_width: usize,
    cell_height: usize,
    baseline: f32,
}

impl Renderer {
    pub fn new() -> Self {
        let fallback_font = Font::from_bytes(
            &include_bytes!("../assets/FiraCodeNerdFontMono-Regular.ttf")[..],
            FontSettings::default(),
        )
        .expect("the bundled FiraCode Nerd Font should be valid");
        let font_size = DEFAULT_FONT_SIZE as f32;
        let (cell_width, cell_height, baseline) =
            compute_cell_metrics(&fallback_font, font_size, 100);

        Self {
            primary_font: None,
            fallback_font,
            active_font_name: BUNDLED_FONT_NAME.to_owned(),
            font_size,
            line_height_percent: 100,
            terminal_glyphs: HashMap::new(),
            ui_glyphs: HashMap::new(),
            blur_buffer: Vec::new(),
            cell_width,
            cell_height,
            baseline,
        }
    }

    pub fn cell_size(&self) -> (u32, u32) {
        (self.cell_width as u32, self.cell_height as u32)
    }

    pub fn apply_font_settings(
        &mut self,
        settings: &Settings,
        fonts: &[FontOption],
        scale_factor: f64,
    ) -> bool {
        let old_size = (self.cell_width, self.cell_height);
        let new_font_size = settings.font_size as f32 * scale_factor as f32;
        let size_changed = (self.font_size - new_font_size).abs() > f32::EPSILON;
        let line_height_changed = self.line_height_percent != settings.line_height_percent;
        let family_changed = !self
            .active_font_name
            .eq_ignore_ascii_case(&settings.font_family);

        if family_changed {
            let loaded = fonts
                .iter()
                .find(|font| font.name.eq_ignore_ascii_case(&settings.font_family))
                .and_then(|option| {
                    let font_settings = FontSettings::default();
                    let font = match &option.path {
                        Some(path) => Font::from_bytes(fs::read(path).ok()?, font_settings),
                        None if option.name == JETBRAINS_MONO_NERD_FONT_NAME => Font::from_bytes(
                            &include_bytes!("../assets/JetBrainsMonoNerdFont-Regular.ttf")[..],
                            font_settings,
                        ),
                        None => return None,
                    }
                    .ok()?;
                    font.horizontal_line_metrics(new_font_size)?;
                    if font.metrics('M', new_font_size).advance_width <= 0.0 {
                        return None;
                    }
                    Some((option.name.clone(), font))
                });

            match loaded {
                Some((name, font)) => {
                    self.primary_font = Some(font);
                    self.active_font_name = name;
                }
                None => {
                    self.primary_font = None;
                    self.active_font_name = BUNDLED_FONT_NAME.to_owned();
                }
            }
            self.terminal_glyphs.clear();
        } else if size_changed || line_height_changed {
            self.terminal_glyphs.clear();
        }

        self.font_size = new_font_size;
        self.line_height_percent = settings.line_height_percent;
        let active_font = self.primary_font.as_ref().unwrap_or(&self.fallback_font);
        let (cell_width, cell_height, baseline) =
            compute_cell_metrics(active_font, self.font_size, self.line_height_percent);
        self.cell_width = cell_width;
        self.cell_height = cell_height;
        self.baseline = baseline;

        (self.cell_width, self.cell_height) != old_size
    }

    pub fn draw(
        &mut self,
        surface: &mut WindowSurface,
        ctx: &FrameContext<'_>,
    ) -> Result<(), Box<dyn Error>> {
        let width = ctx.size.width.max(1);
        let height = ctx.size.height.max(1);
        surface.draw(
            width,
            height,
            |pixels, pixel_width, pixel_height, supports_alpha| {
                self.render_frame(pixels, pixel_width, pixel_height, supports_alpha, ctx);
            },
        )
    }

    pub fn draw_workspace(
        &mut self,
        surface: &mut WindowSurface,
        size: PhysicalSize<u32>,
        frames: &[(crate::workspace::Rect, FrameContext<'_>, bool)],
    ) -> Result<(), Box<dyn Error>> {
        let theme = frames[0].1.settings.theme();
        let mut scratch = Vec::new();
        surface.draw(
            size.width.max(1),
            size.height.max(1),
            |pixels, width, _height, _| {
                pixels.fill(opaque(theme.border));
                for (rect, frame, active) in frames {
                    let (w, h) = (rect.width as usize, rect.height as usize);
                    if w == 0 || h == 0 {
                        continue;
                    }
                    scratch.resize(w * h, 0);
                    let frame = FrameContext {
                        size: rect.size(),
                        ..*frame
                    };
                    self.render_frame(&mut scratch, w, h, false, &frame);
                    if *active && frames.len() > 1 {
                        scratch[..w].fill(opaque(theme.palette_accent));
                    }
                    for (row, source) in scratch.chunks_exact(w).enumerate() {
                        let start = (row + rect.y as usize) * width + rect.x as usize;
                        pixels[start..start + w].copy_from_slice(source);
                    }
                }
            },
        )
    }

    pub fn render_frame(
        &mut self,
        pixels: &mut [u32],
        pixel_width: usize,
        pixel_height: usize,
        supports_alpha: bool,
        ctx: &FrameContext<'_>,
    ) {
        let theme = ctx.settings.theme();
        let cell_width = self.cell_width;
        let cell_height = self.cell_height;
        let baseline = self.baseline;
        let rows = ctx.terminal.rows();
        let cols = ctx.terminal.cols();
        let cursor = ctx.terminal.visible_cursor();
        pixels.fill(opaque(theme.bg));

        // Pass 1: fill cell backgrounds so wide glyphs rendered in pass 2 aren't overwritten.
        for row in 0..rows {
            for col in 0..cols {
                let cell = ctx.terminal.visible_cell(col, row);
                let selected = ctx
                    .selection
                    .is_some_and(|selection| selection.contains(col, row));
                let background = if selected {
                    theme.palette_selected
                } else if cursor == Some((col, row)) {
                    theme.cursor
                } else {
                    cell.bg.resolve(theme, false)
                };
                let mut canvas = Canvas {
                    pixels,
                    width: pixel_width,
                    height: pixel_height,
                };
                canvas.fill_rect(
                    cell_width + col * cell_width,
                    cell_width + row * cell_height,
                    cell_width,
                    cell_height,
                    background,
                );
            }
        }

        // Pass 2: render text and grid-aligned graphics over the cell backgrounds.
        let mut canvas = Canvas {
            pixels,
            width: pixel_width,
            height: pixel_height,
        };
        for row in 0..rows {
            for col in 0..cols {
                let cell = ctx.terminal.visible_cell(col, row);
                if cell.ch == ' ' {
                    continue;
                }
                let selected = ctx
                    .selection
                    .is_some_and(|selection| selection.contains(col, row));
                let foreground = if selected {
                    contrasting_fg(theme.palette_selected)
                } else if cursor == Some((col, row)) {
                    cell.bg.resolve(theme, false)
                } else {
                    cell.fg.resolve(theme, cell.bold)
                };
                let left = cell_width + col * cell_width;
                let top = cell_width + row * cell_height;
                let geometry = CellGeometry {
                    left,
                    top,
                    width: cell_width,
                    height: cell_height,
                    baseline,
                };
                if canvas.draw_grid_symbol(cell.ch, &geometry, foreground) {
                    continue;
                }
                if is_nerd_font_icon(cell.ch) {
                    let can_span_two = col + 1 < cols
                        && cursor != Some((col, row))
                        && cursor != Some((col + 1, row))
                        && selected
                            == ctx
                                .selection
                                .is_some_and(|selection| selection.contains(col + 1, row))
                        && {
                            let next = ctx.terminal.visible_cell(col + 1, row);
                            next.ch == ' ' && next.bg == cell.bg
                        };
                    let span_cells = if can_span_two { 2 } else { 1 };
                    let glyph = self.terminal_glyph(cell.ch, span_cells);
                    canvas.draw_centered_glyph(
                        left,
                        top,
                        cell_width * usize::from(span_cells),
                        cell_height,
                        foreground,
                        1.0,
                        glyph,
                    );
                } else {
                    let glyph = self.terminal_glyph(cell.ch, 1);
                    canvas.draw_glyph(geometry, foreground, 1.0, glyph);
                }
            }
        }

        if ctx.settings.show_scrollbar && !ctx.terminal.in_alt_screen() {
            if let Some(sb) = scrollbar_rect(
                ctx.size,
                cell_width as u32,
                ctx.terminal.rows(),
                ctx.terminal.scrollback_len(),
                ctx.terminal.scroll_offset(),
            ) {
                let mut canvas = Canvas {
                    pixels,
                    width: pixel_width,
                    height: pixel_height,
                };
                if ctx.scrollbar_active {
                    canvas.fill_rounded_rect_xywh(
                        sb.track_x as usize,
                        sb.track_y as usize,
                        sb.track_width as usize,
                        sb.track_height as usize,
                        theme.palette_surface,
                        110,
                        3,
                    );
                }
                let (thumb_color, thumb_alpha) = if ctx.scrollbar_active {
                    (theme.scrollbar_hover, 235)
                } else if ctx.terminal.is_scrolled() {
                    (theme.scrollbar_hover, 200)
                } else {
                    (theme.scrollbar, 155)
                };
                canvas.fill_rounded_rect_xywh(
                    sb.track_x as usize,
                    sb.thumb_y as usize,
                    sb.track_width as usize,
                    sb.thumb_height as usize,
                    thumb_color,
                    thumb_alpha,
                    3,
                );
            }
        }

        let opacity = ctx.chrome.opacity(ctx.now);
        if opacity > 0.01 {
            let solid_left = WindowChrome::controls_left(ctx.size) as usize;
            let left = solid_left.saturating_sub(CONTROLS_FADE_WIDTH);
            let fade_width = (solid_left - left).max(1) as f32;
            let width = (ctx.size.width as usize).saturating_sub(left);
            let height = (CONTROLS_HEIGHT + CONTROLS_FADE_HEIGHT + 1) as usize;
            let radius = CONTROLS_CORNER_RADIUS.min(width as f32 / 2.0);
            for y in 0..height.min(pixel_height) {
                let fade_row = y.saturating_sub(CONTROLS_HEIGHT as usize);
                let vertical = 1.0 - fade_row as f32 / CONTROLS_FADE_HEIGHT as f32;
                for x in left..(left + width).min(pixel_width) {
                    let horizontal = 1.0 - solid_left.saturating_sub(x) as f32 / fade_width;
                    let distance = sd_rounded_box(
                        (x - left) as f32 + 0.5,
                        y as f32 + 0.5,
                        width as f32,
                        height as f32,
                        radius,
                    );
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    let alpha = (255.0 * opacity * horizontal * vertical * coverage).round() as u8;
                    let pixel = &mut pixels[y * pixel_width + x];
                    *pixel = blend(theme.bg, *pixel, alpha);
                }
            }

            let hovered = ctx.chrome.hovered_button(ctx.size, ctx.now);
            let ui_line_metrics = self
                .fallback_font
                .horizontal_line_metrics(UI_ICON_SIZE)
                .expect("the bundled Nerd Font should include horizontal line metrics");
            for rect in WindowChrome::button_rects(ctx.size) {
                let is_hovered = hovered == Some(rect.button);
                let icon_color = match (rect.button, is_hovered) {
                    (ChromeButton::Close, true) => theme.ansi[9],
                    (_, true) => theme.palette_accent,
                    (_, false) => theme.palette_muted,
                };

                let glyph = self.ui_glyph(rect.button.glyph(ctx.maximized), UI_ICON_SIZE);
                let icon_baseline = (rect.height as f32 - ui_line_metrics.new_line_size) / 2.0
                    + ui_line_metrics.ascent;
                let mut canvas = Canvas {
                    pixels,
                    width: pixel_width,
                    height: pixel_height,
                };
                canvas.draw_glyph(
                    CellGeometry {
                        left: rect.x as usize,
                        top: rect.y as usize,
                        width: rect.width as usize,
                        height: rect.height as usize,
                        baseline: icon_baseline,
                    },
                    icon_color,
                    opacity,
                    glyph,
                );
            }
        }

        let backdrop = ctx.palette.backdrop_amount(ctx.now);
        let blur_opacity = (255.0 * backdrop).round() as u8;
        if blur_opacity > 0 {
            self.blur_buffer.resize(pixel_width * pixel_height, 0);
            blur_lines(
                pixels,
                &mut self.blur_buffer,
                pixel_height,
                pixel_width,
                1,
                pixel_width,
                255,
            );
            blur_lines(
                &self.blur_buffer,
                pixels,
                pixel_width,
                pixel_height,
                pixel_width,
                1,
                blur_opacity,
            );
            let mut canvas = Canvas {
                pixels,
                width: pixel_width,
                height: pixel_height,
            };
            canvas.fill_rect_alpha(
                0,
                0,
                pixel_width,
                pixel_height,
                0x000000,
                (96.0 * backdrop).round() as u8,
            );
        }

        if ctx.palette.is_open() {
            self.draw_palette(
                pixels,
                pixel_width,
                pixel_height,
                ctx.size,
                ctx.palette,
                ctx.settings,
                ctx.fonts,
            );
        }

        if ROUNDED_CORNERS && ctx.corner_radius > 0 {
            let mut canvas = Canvas {
                pixels,
                width: pixel_width,
                height: pixel_height,
            };
            canvas.stroke_rounded_window_border(ctx.corner_radius, theme.border);
            canvas.apply_rounded_window_mask(ctx.corner_radius, supports_alpha);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_palette(
        &mut self,
        pixels: &mut [u32],
        pixel_width: usize,
        pixel_height: usize,
        size: PhysicalSize<u32>,
        palette: &CommandPalette,
        settings: &Settings,
        fonts: &[FontOption],
    ) {
        let theme = settings.theme();
        let rows = palette.rows(settings, fonts);
        let update = palette.update_dialog();
        let layout = palette.layout(size, rows.len());
        let scale = if update.is_some() { 1 } else { palette.scale() };
        let px = |points| points * scale as usize;
        let text_size = UI_TEXT_SIZE * scale as f32;
        let small_size = UI_SMALL_SIZE * scale as f32;

        {
            let mut canvas = Canvas {
                pixels,
                width: pixel_width,
                height: pixel_height,
            };
            canvas.fill_rounded_rect_xywh(
                layout.modal.x as usize,
                layout.modal.y as usize,
                layout.modal.width as usize,
                layout.modal.height as usize,
                theme.palette_bg,
                255,
                12 * scale,
            );
            canvas.stroke_rounded_rect_xywh(
                layout.modal.x as usize,
                layout.modal.y as usize,
                layout.modal.width as usize,
                layout.modal.height as usize,
                theme.border,
                255,
                12 * scale,
            );

            canvas.fill_rounded_rect_xywh(
                layout.search.x as usize,
                layout.search.y as usize,
                layout.search.width as usize,
                layout.search.height as usize,
                theme.palette_surface,
                255,
                8 * scale,
            );
            canvas.stroke_rounded_rect_xywh(
                layout.search.x as usize,
                layout.search.y as usize,
                layout.search.width as usize,
                layout.search.height as usize,
                theme.palette_accent,
                150,
                8 * scale,
            );
        }

        if let Some(dialog) = update {
            let message = dialog.message();
            let width = (layout.search.width as usize).saturating_sub(px(20));
            let lines = if self.measure_ui_text(&message, text_size) > width {
                message
                    .split_once(". ")
                    .map(|(a, b)| [&message[..a.len() + 1], b])
            } else {
                None
            };
            let single = [message.as_str()];
            let lines = lines
                .as_ref()
                .map_or(single.as_slice(), |pair| pair.as_slice());
            let height = layout.search.height as usize / lines.len();
            for (i, line) in lines.iter().enumerate() {
                self.draw_ui_text_centered_y(
                    pixels,
                    pixel_width,
                    pixel_height,
                    layout.search.x as usize + px(10),
                    layout.search.y as usize + i * height,
                    height,
                    width,
                    line,
                    if lines.len() == 1 {
                        text_size
                    } else {
                        UI_SMALL_SIZE
                    },
                    theme.fg,
                );
            }
        } else {
            // Search prompt & query
            let breadcrumb = palette.view().breadcrumb();
            let breadcrumb_w = self.measure_ui_text(breadcrumb, text_size);
            let search_text_x = layout.search.x as usize + px(10);
            let search_text_y = layout.search.y as usize;
            let search_text_h = layout.search.height as usize;
            self.draw_ui_text_centered_y(
                pixels,
                pixel_width,
                pixel_height,
                search_text_x,
                search_text_y,
                search_text_h,
                breadcrumb_w + px(4),
                breadcrumb,
                text_size,
                theme.palette_accent,
            );

            let query_x = search_text_x + breadcrumb_w + px(8);
            let query_max_w = (layout.search.x as usize + layout.search.width as usize)
                .saturating_sub(query_x + px(12));
            if palette.query().is_empty() {
                self.draw_ui_text_centered_y(
                    pixels,
                    pixel_width,
                    pixel_height,
                    query_x,
                    search_text_y,
                    search_text_h,
                    query_max_w,
                    "Search settings…",
                    text_size,
                    theme.palette_muted,
                );
            } else {
                let drawn_w = self.draw_ui_text_centered_y(
                    pixels,
                    pixel_width,
                    pixel_height,
                    query_x,
                    search_text_y,
                    search_text_h,
                    query_max_w,
                    palette.query(),
                    text_size,
                    theme.fg,
                );
                let mut canvas = Canvas {
                    pixels,
                    width: pixel_width,
                    height: pixel_height,
                };
                let caret_x = (query_x + drawn_w + px(2)).min(query_x + query_max_w);
                canvas.fill_rect_alpha(
                    caret_x,
                    search_text_y + px(8),
                    px(2),
                    search_text_h.saturating_sub(px(16)),
                    theme.palette_accent,
                    235,
                );
            }
        }
        // Category tabs
        if let Some(tabs) = layout.tabs {
            for (cat, rect) in tabs {
                let is_active = cat == palette.category();
                let is_hovered = palette.hovered_tab() == Some(cat);
                let (bg, alpha, fg) = if is_active {
                    (
                        theme.palette_accent,
                        245,
                        contrasting_fg(theme.palette_accent),
                    )
                } else if is_hovered {
                    (theme.palette_selected, 210, theme.fg)
                } else {
                    (theme.palette_surface, 180, theme.palette_muted)
                };
                {
                    let mut canvas = Canvas {
                        pixels,
                        width: pixel_width,
                        height: pixel_height,
                    };
                    canvas.fill_rounded_rect_xywh(
                        rect.x as usize,
                        rect.y as usize,
                        rect.width as usize,
                        rect.height as usize,
                        bg,
                        alpha,
                        7 * scale,
                    );
                }
                let label = cat.label();
                let label_w = self.measure_ui_text(label, small_size);
                let text_x = rect.x as usize + (rect.width as usize).saturating_sub(label_w) / 2;
                self.draw_ui_text_centered_y(
                    pixels,
                    pixel_width,
                    pixel_height,
                    text_x,
                    rect.y as usize,
                    rect.height as usize,
                    rect.width as usize,
                    label,
                    small_size,
                    fg,
                );
            }
        }

        // Rows
        let has_list_scrollbar = rows.len() > layout.visible_rows;
        let row_right_reserve = if has_list_scrollbar { 8 * scale } else { 0 };
        if rows.is_empty() {
            self.draw_ui_text_centered_y(
                pixels,
                pixel_width,
                pixel_height,
                layout.list.x as usize + px(12),
                layout.list.y as usize,
                layout.row_height as usize,
                layout.list.width as usize,
                "No matching settings",
                text_size,
                theme.palette_muted,
            );
        } else {
            for visible_idx in 0..layout.visible_rows {
                let abs_idx = palette.list_scroll() + visible_idx;
                if abs_idx >= rows.len() {
                    break;
                }
                let row = &rows[abs_idx];
                let mut rect = layout.row_rect(visible_idx);
                rect.width = rect.width.saturating_sub(row_right_reserve);
                let is_selected = abs_idx == palette.selected();
                let is_hovered = palette.hovered_row() == Some(abs_idx);

                if is_selected || is_hovered {
                    let mut canvas = Canvas {
                        pixels,
                        width: pixel_width,
                        height: pixel_height,
                    };
                    let (bg, alpha) = if is_selected {
                        (theme.palette_selected, 255)
                    } else {
                        (theme.palette_surface, 180)
                    };
                    canvas.fill_rounded_rect_xywh(
                        rect.x as usize,
                        rect.y as usize,
                        rect.width as usize,
                        rect.height as usize,
                        bg,
                        alpha,
                        7 * scale,
                    );
                    if is_selected && update.is_none() {
                        canvas.fill_rounded_rect_xywh(
                            rect.x as usize + px(2),
                            rect.y as usize + px(6),
                            px(3),
                            (rect.height as usize).saturating_sub(px(12)),
                            theme.palette_accent,
                            255,
                            2 * scale,
                        );
                    }
                }

                let mut left_x = rect.x as usize + px(12);
                let right_edge = (rect.x + rect.width) as usize;
                if palette.view().is_root()
                    && palette.category() == PaletteCategory::All
                    && rect.width >= 400 * scale
                {
                    let label = row.category.label();
                    let label_width = px(66);
                    self.draw_ui_text_centered_y(
                        pixels,
                        pixel_width,
                        pixel_height,
                        left_x,
                        rect.y as usize,
                        rect.height as usize,
                        label_width,
                        label,
                        small_size,
                        theme.palette_muted,
                    );
                    left_x += label_width + px(8);
                }

                // Right-side swatches & value pill
                let mut right_cursor = right_edge.saturating_sub(px(10));
                if let Some(value) = &row.value {
                    let display = if row.adjustable {
                        format!("< {value} >")
                    } else {
                        value.clone()
                    };
                    let text_w = self.measure_ui_text(&display, small_size);
                    let pill_w = text_w + px(14);
                    let pill_h = px(22);
                    let pill_x = right_cursor.saturating_sub(pill_w);
                    let pill_y =
                        rect.y as usize + (rect.height as usize).saturating_sub(pill_h) / 2;
                    if pill_x > left_x + px(40) {
                        let (pill_bg, pill_fg) = if row.active {
                            (theme.palette_accent, contrasting_fg(theme.palette_accent))
                        } else {
                            (theme.palette_surface, theme.fg)
                        };
                        {
                            let mut canvas = Canvas {
                                pixels,
                                width: pixel_width,
                                height: pixel_height,
                            };
                            canvas.fill_rounded_rect_xywh(
                                pill_x,
                                pill_y,
                                pill_w,
                                pill_h,
                                pill_bg,
                                235,
                                6 * scale,
                            );
                        }
                        self.draw_ui_text_centered_y(
                            pixels,
                            pixel_width,
                            pixel_height,
                            pill_x + px(7),
                            pill_y,
                            pill_h,
                            pill_w,
                            &display,
                            small_size,
                            pill_fg,
                        );
                        right_cursor = pill_x.saturating_sub(px(8));
                    }
                }

                if let Some(swatches) = row.swatches {
                    let swatch_size = px(12);
                    let swatch_gap = px(3);
                    let total_swatch_w =
                        swatches.len() * swatch_size + (swatches.len() - 1) * swatch_gap;
                    if right_cursor > left_x + total_swatch_w + px(40) {
                        let start_x = right_cursor - total_swatch_w;
                        let swatch_y = rect.y as usize
                            + (rect.height as usize).saturating_sub(swatch_size) / 2;
                        let mut canvas = Canvas {
                            pixels,
                            width: pixel_width,
                            height: pixel_height,
                        };
                        for (idx, color) in swatches.iter().enumerate() {
                            let sx = start_x + idx * (swatch_size + swatch_gap);
                            canvas.fill_rounded_rect_xywh(
                                sx,
                                swatch_y,
                                swatch_size,
                                swatch_size,
                                *color,
                                255,
                                3 * scale,
                            );
                            canvas.stroke_rounded_rect_xywh(
                                sx,
                                swatch_y,
                                swatch_size,
                                swatch_size,
                                theme.border,
                                220,
                                3 * scale,
                            );
                        }
                        right_cursor = start_x.saturating_sub(px(10));
                    }
                }

                let title_max_w = right_cursor.saturating_sub(left_x + px(6));
                let title_color = theme.fg;
                self.draw_ui_text_centered_y(
                    pixels,
                    pixel_width,
                    pixel_height,
                    left_x,
                    rect.y as usize,
                    rect.height as usize,
                    title_max_w,
                    &row.title,
                    text_size,
                    title_color,
                );
            }

            if has_list_scrollbar {
                let track_x = ((layout.list.x + layout.list.width) as usize).saturating_sub(px(4));
                let track_y = layout.list.y as usize;
                let track_h = layout.list.height as usize;
                let thumb_h = ((layout.visible_rows as f32 / rows.len() as f32) * track_h as f32)
                    .round()
                    .clamp(px(18).min(track_h) as f32, track_h as f32)
                    as usize;
                let max_scroll = rows.len().saturating_sub(layout.visible_rows).max(1);
                let frac = palette.list_scroll() as f32 / max_scroll as f32;
                let thumb_y =
                    track_y + (frac * track_h.saturating_sub(thumb_h) as f32).round() as usize;
                let mut canvas = Canvas {
                    pixels,
                    width: pixel_width,
                    height: pixel_height,
                };
                canvas.fill_rounded_rect_xywh(
                    track_x,
                    thumb_y,
                    px(4),
                    thumb_h,
                    theme.scrollbar_hover,
                    210,
                    2 * scale,
                );
            }
        }

        // Footer hints
        let hint = if update.is_some() {
            "Up/Dn Select  Enter Confirm  Esc Close"
        } else if palette.view().is_root() {
            "↑↓ Navigate   ←→ Adjust   Enter Open   Esc Close"
        } else {
            "↑↓ Preview   Enter Apply   Esc Back"
        };
        self.draw_ui_text_centered_y(
            pixels,
            pixel_width,
            pixel_height,
            layout.footer.x as usize + px(6),
            layout.footer.y as usize,
            layout.footer.height as usize,
            layout.footer.width as usize,
            hint,
            small_size,
            theme.palette_muted,
        );
    }

    fn measure_ui_text(&self, text: &str, size_px: f32) -> usize {
        text.chars()
            .map(|ch| {
                let rendered = if self.fallback_font.has_glyph(ch) {
                    ch
                } else {
                    '?'
                };
                self.fallback_font
                    .metrics(rendered, size_px)
                    .advance_width
                    .ceil()
                    .max(1.0) as usize
            })
            .sum()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ui_text_centered_y(
        &mut self,
        pixels: &mut [u32],
        pixel_width: usize,
        pixel_height: usize,
        x: usize,
        box_y: usize,
        box_height: usize,
        max_width: usize,
        text: &str,
        size_px: f32,
        color: u32,
    ) -> usize {
        let line_metrics = self
            .fallback_font
            .horizontal_line_metrics(size_px)
            .expect("the bundled Nerd Font should include horizontal line metrics");
        let line_h = line_metrics.new_line_size.ceil().max(1.0) as usize;
        let top = box_y + box_height.saturating_sub(line_h) / 2;
        let baseline = line_metrics.ascent;
        let mut cursor_x = x;
        let limit_x = x.saturating_add(max_width);

        for ch in text.chars() {
            let rendered = if self.fallback_font.has_glyph(ch) {
                ch
            } else {
                '?'
            };
            let advance = self
                .fallback_font
                .metrics(rendered, size_px)
                .advance_width
                .ceil()
                .max(1.0) as usize;
            if cursor_x + advance > limit_x {
                break;
            }
            let glyph = self.ui_glyph(ch, size_px);
            let mut canvas = Canvas {
                pixels,
                width: pixel_width,
                height: pixel_height,
            };
            canvas.draw_glyph(
                CellGeometry {
                    left: cursor_x,
                    top,
                    width: advance,
                    height: line_h,
                    baseline,
                },
                color,
                1.0,
                glyph,
            );
            cursor_x += advance;
        }
        cursor_x.saturating_sub(x)
    }

    fn terminal_glyph(&mut self, ch: char, span_cells: u8) -> &Glyph {
        let span_cells = span_cells.max(1);
        let font_size = self.font_size;
        let cell_width = self.cell_width;
        let cell_height = self.cell_height;
        let primary = self.primary_font.as_ref();
        let fallback = &self.fallback_font;
        self.terminal_glyphs
            .entry((ch, span_cells))
            .or_insert_with(|| {
                let font = primary
                    .filter(|f| f.has_glyph(ch))
                    .or_else(|| fallback.has_glyph(ch).then_some(fallback));
                let (metrics, bitmap) = match font {
                    Some(font) if is_nerd_font_icon(ch) => {
                        let base = font.metrics(ch, font_size);
                        let raster_size = if base.width > 0 && base.height > 0 {
                            let span_width = (cell_width * usize::from(span_cells)) as f32;
                            let target_w = span_width * if span_cells > 1 { 0.90 } else { 0.95 };
                            let target_h = cell_height as f32 * 0.80;
                            let max_scale = if span_cells > 1 { 1.85 } else { 1.0 };
                            let scale = (target_w / base.width as f32)
                                .min(target_h / base.height as f32)
                                .clamp(0.5, max_scale);
                            (font_size * scale).max(1.0)
                        } else {
                            font_size
                        };
                        font.rasterize(ch, raster_size)
                    }
                    Some(font) => font.rasterize(ch, font_size),
                    None => primary.unwrap_or(fallback).rasterize('?', font_size),
                };
                Glyph { metrics, bitmap }
            })
    }

    fn ui_glyph(&mut self, ch: char, size_px: f32) -> &Glyph {
        let key = (ch, (size_px * 10.0).round() as u16);
        let fallback = &self.fallback_font;
        self.ui_glyphs.entry(key).or_insert_with(|| {
            let rendered_char = if fallback.has_glyph(ch) { ch } else { '?' };
            let (metrics, bitmap) = fallback.rasterize(rendered_char, size_px);
            Glyph { metrics, bitmap }
        })
    }
}

fn compute_cell_metrics(
    font: &Font,
    font_size: f32,
    line_height_percent: u32,
) -> (usize, usize, f32) {
    let line_metrics = font
        .horizontal_line_metrics(font_size)
        .expect("validated font should include horizontal line metrics");
    let cell_width = font.metrics('M', font_size).advance_width.ceil().max(1.0) as usize;
    let scaled_height = line_metrics.new_line_size * (line_height_percent as f32 / 100.0);
    let cell_height = scaled_height.ceil().max(1.0) as usize;
    let baseline = (cell_height as f32 - line_metrics.new_line_size) / 2.0 + line_metrics.ascent;
    (cell_width, cell_height, baseline)
}

struct CellGeometry {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    baseline: f32,
}

struct Canvas<'a> {
    pixels: &'a mut [u32],
    width: usize,
    height: usize,
}

impl Canvas<'_> {
    fn draw_grid_symbol(&mut self, ch: char, geometry: &CellGeometry, color: u32) -> bool {
        let CellGeometry {
            left,
            top,
            width,
            height,
            ..
        } = *geometry;
        let half = height.div_ceil(2);
        let light = (width / 8).max(1);
        let heavy = light * 2;
        let (x, y, w, h) = match ch {
            '▀' => (0, 0, width, half),
            '▄' => (0, half, width, height - half),
            '█' => (0, 0, width, height),
            '─' | '━' => {
                let stroke = if ch == '─' { light } else { heavy }.min(height);
                (0, (height - stroke) / 2, width, stroke)
            }
            '│' | '┃' | '╵' | '╷' | '╹' | '╻' => {
                let stroke = if matches!(ch, '┃' | '╹' | '╻') {
                    heavy
                } else {
                    light
                }
                .min(width);
                let (y, h) = match ch {
                    '╵' | '╹' => (0, half),
                    '╷' | '╻' => (half, height - half),
                    _ => (0, height),
                };
                ((width - stroke) / 2, y, stroke, h)
            }
            _ => return false,
        };
        self.fill_rect(left + x, top + y, w, h, color);
        true
    }

    fn fill_rect(&mut self, left: usize, top: usize, width: usize, height: usize, color: u32) {
        let color = opaque(color);
        for y in 0..height {
            let py = top + y;
            if py >= self.height {
                continue;
            }
            for x in 0..width {
                let px = left + x;
                if px < self.width {
                    self.pixels[py * self.width + px] = color;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_rounded_rect_xywh(
        &mut self,
        left: usize,
        top: usize,
        width: usize,
        height: usize,
        color: u32,
        alpha: u8,
        radius: u32,
    ) {
        if width == 0 || height == 0 || alpha == 0 {
            return;
        }
        let radius = (radius as usize).min(width / 2).min(height / 2);
        let radius_squared = (radius * radius) as isize;
        for y in 0..height {
            for x in 0..width {
                let corner_x = if x < radius {
                    radius as isize - x as isize - 1
                } else if x >= width - radius {
                    x as isize - (width - radius) as isize
                } else {
                    0
                };
                let corner_y = if y < radius {
                    radius as isize - y as isize - 1
                } else if y >= height - radius {
                    y as isize - (height - radius) as isize
                } else {
                    0
                };
                if corner_x * corner_x + corner_y * corner_y > radius_squared {
                    continue;
                }
                let px = left + x;
                let py = top + y;
                if px < self.width && py < self.height {
                    let index = py * self.width + px;
                    self.pixels[index] = blend(color, self.pixels[index], alpha);
                }
            }
        }
    }

    fn fill_rect_alpha(
        &mut self,
        left: usize,
        top: usize,
        width: usize,
        height: usize,
        color: u32,
        alpha: u8,
    ) {
        if width == 0 || height == 0 || alpha == 0 {
            return;
        }
        for y in 0..height {
            let py = top + y;
            if py >= self.height {
                continue;
            }
            for x in 0..width {
                let px = left + x;
                if px < self.width {
                    let index = py * self.width + px;
                    self.pixels[index] = blend(color, self.pixels[index], alpha);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_rounded_rect_xywh(
        &mut self,
        left: usize,
        top: usize,
        width: usize,
        height: usize,
        color: u32,
        alpha: u8,
        radius: u32,
    ) {
        if width < 2 || height < 2 || alpha == 0 {
            return;
        }
        let r_f = (radius as usize).min(width / 2).min(height / 2) as f32;
        let w_f = width as f32;
        let h_f = height as f32;
        for y in 0..height {
            for x in 0..width {
                if x > 1 && x + 2 < width && y > 1 && y + 2 < height {
                    let r_int = r_f.ceil() as usize + 1;
                    if (x >= r_int && x + r_int < width) || (y >= r_int && y + r_int < height) {
                        continue;
                    }
                }
                let px = left + x;
                let py = top + y;
                if px >= self.width || py >= self.height {
                    continue;
                }
                let sdf = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, w_f, h_f, r_f);
                let cov = (1.0 - (sdf + 0.5).abs()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let effective = (f32::from(alpha) * cov).round() as u8;
                    if effective > 0 {
                        let index = py * self.width + px;
                        self.pixels[index] = blend(color, self.pixels[index], effective);
                    }
                }
            }
        }
    }

    fn stroke_rounded_window_border(&mut self, radius: u32, border_color: u32) {
        if radius == 0 || self.width < 2 || self.height < 2 {
            return;
        }
        let r = (radius as usize).min(self.width / 2).min(self.height / 2);
        let r_f = r as f32;
        let width_f = self.width as f32;
        let height_f = self.height as f32;
        let band = (r + 2).min(self.width).min(self.height);

        for y in 0..self.height {
            let in_top_or_bottom_band = y < band || y >= self.height.saturating_sub(band);
            if in_top_or_bottom_band {
                let left_end = band.min(self.width);
                let right_start = self.width.saturating_sub(band).max(left_end);
                for x in (0..left_end).chain(right_start..self.width) {
                    self.blend_border_pixel(x, y, width_f, height_f, r_f, border_color);
                }
                if y == 0 || y == self.height - 1 {
                    for x in left_end..right_start {
                        self.blend_border_pixel(x, y, width_f, height_f, r_f, border_color);
                    }
                }
            } else {
                self.blend_border_pixel(0, y, width_f, height_f, r_f, border_color);
                self.blend_border_pixel(self.width - 1, y, width_f, height_f, r_f, border_color);
            }
        }
    }

    fn blend_border_pixel(
        &mut self,
        x: usize,
        y: usize,
        width: f32,
        height: f32,
        radius: f32,
        border_color: u32,
    ) {
        let sdf = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, width, height, radius);
        let border_cov = (1.0 - (sdf + 0.5).abs()).clamp(0.0, 1.0);
        if border_cov > 0.0 {
            let alpha = (border_cov * 192.0).round() as u8;
            let index = y * self.width + x;
            if index < self.pixels.len() {
                self.pixels[index] = blend(border_color, self.pixels[index], alpha);
            }
        }
    }

    fn apply_rounded_window_mask(&mut self, radius: u32, supports_alpha: bool) {
        if radius == 0 || self.width < 2 || self.height < 2 {
            return;
        }
        let r = (radius as usize).min(self.width / 2).min(self.height / 2);
        if r == 0 {
            return;
        }
        let r_f = r as f32;
        let corners = [
            (0..r, 0..r, r_f, r_f),
            (
                self.width - r..self.width,
                0..r,
                (self.width - r) as f32,
                r_f,
            ),
            (
                0..r,
                self.height - r..self.height,
                r_f,
                (self.height - r) as f32,
            ),
            (
                self.width - r..self.width,
                self.height - r..self.height,
                (self.width - r) as f32,
                (self.height - r) as f32,
            ),
        ];

        for (xs, ys, cx, cy) in corners {
            for y in ys {
                let py = y as f32 + 0.5;
                for x in xs.clone() {
                    let px = x as f32 + 0.5;
                    let dist = (px - cx).hypot(py - cy);
                    let cov = (0.5 - (dist - r_f)).clamp(0.0, 1.0);
                    if cov < 1.0 {
                        let index = y * self.width + x;
                        if index >= self.pixels.len() {
                            continue;
                        }
                        if cov <= 0.0 {
                            self.pixels[index] = if supports_alpha { 0 } else { opaque(0x000000) };
                        } else {
                            let alpha = (cov * 255.0).round() as u8;
                            self.pixels[index] = if supports_alpha {
                                premultiply(self.pixels[index], alpha)
                            } else {
                                blend(self.pixels[index], 0x000000, alpha)
                            };
                        }
                    }
                }
            }
        }
    }

    fn draw_glyph(&mut self, geometry: CellGeometry, foreground: u32, opacity: f32, glyph: &Glyph) {
        let CellGeometry {
            left,
            top,
            width: cell_width,
            height: cell_height,
            baseline,
        } = geometry;

        let centered_advance = ((cell_width as f32 - glyph.metrics.advance_width) / 2.0).round();
        let glyph_left = left as isize + centered_advance as isize + glyph.metrics.xmin as isize;
        let glyph_top = top as isize
            + (baseline - glyph.metrics.ymin as f32 - glyph.metrics.height as f32).round() as isize;

        self.blend_glyph_bitmap(
            left,
            top,
            cell_width,
            cell_height,
            glyph_left,
            glyph_top,
            foreground,
            opacity,
            glyph,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_centered_glyph(
        &mut self,
        left: usize,
        top: usize,
        box_width: usize,
        box_height: usize,
        foreground: u32,
        opacity: f32,
        glyph: &Glyph,
    ) {
        let glyph_left = left as isize + (box_width as isize - glyph.metrics.width as isize) / 2;
        let glyph_top = top as isize + (box_height as isize - glyph.metrics.height as isize) / 2;

        self.blend_glyph_bitmap(
            left, top, box_width, box_height, glyph_left, glyph_top, foreground, opacity, glyph,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn blend_glyph_bitmap(
        &mut self,
        left: usize,
        top: usize,
        box_width: usize,
        box_height: usize,
        glyph_left: isize,
        glyph_top: isize,
        foreground: u32,
        opacity: f32,
        glyph: &Glyph,
    ) {
        for y in 0..glyph.metrics.height {
            for x in 0..glyph.metrics.width {
                let px = glyph_left + x as isize;
                let py = glyph_top + y as isize;
                if px < left as isize
                    || px >= (left + box_width) as isize
                    || py < top as isize
                    || py >= (top + box_height) as isize
                    || px < 0
                    || py < 0
                    || px >= self.width as isize
                    || py >= self.height as isize
                {
                    continue;
                }

                let coverage = glyph.bitmap[y * glyph.metrics.width + x];
                if coverage > 0 {
                    let index = py as usize * self.width + px as usize;
                    let alpha = (f32::from(coverage) * opacity).round() as u8;
                    self.pixels[index] = blend(foreground, self.pixels[index], alpha);
                }
            }
        }
    }
}

fn is_nerd_font_icon(ch: char) -> bool {
    matches!(
        ch as u32,
        0xE000..=0xE00A
            | 0xE200..=0xE2A9
            | 0xE300..=0xE3E3
            | 0xE5FA..=0xE6B5
            | 0xE700..=0xE7C5
            | 0xEA60..=0xEC1E
            | 0xED00..=0xF2FF
            | 0xF300..=0xF375
            | 0xF400..=0xFD46
            | 0xF0001..=0xF1AF0
    )
}

fn contrasting_fg(bg: u32) -> u32 {
    let r = f32::from(((bg >> 16) & 0xff) as u8);
    let g = f32::from(((bg >> 8) & 0xff) as u8);
    let b = f32::from((bg & 0xff) as u8);
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    match (luma > 150.0, r == g && g == b) {
        (true, true) => 0x161616,
        (false, true) => 0xf8f8f8,
        (true, false) => 0x16161e,
        (false, false) => 0xf8f8f2,
    }
}

// A sliding box filter. The strides let the same pass blur rows or columns.
fn blur_lines(
    source: &[u32],
    target: &mut [u32],
    line_count: usize,
    line_len: usize,
    pixel_stride: usize,
    line_stride: usize,
    opacity: u8,
) {
    let radius = PALETTE_BLUR_RADIUS;
    let samples = (radius * 2 + 1) as u32;
    for line in 0..line_count {
        let start = line * line_stride;
        let sample = |offset: usize| source[start + offset.min(line_len - 1) * pixel_stride];
        let mut sums = [0u32; 3];
        for tap in 0..=radius * 2 {
            let pixel = sample(tap.saturating_sub(radius));
            for (sum, shift) in sums.iter_mut().zip([0, 8, 16]) {
                *sum += (pixel >> shift) & 0xff;
            }
        }
        for offset in 0..line_len {
            let leaving = sample(offset.saturating_sub(radius));
            let entering = sample(offset + radius + 1);
            let mut color = 0;
            for (sum, shift) in sums.iter_mut().zip([0, 8, 16]) {
                color |= ((*sum + samples / 2) / samples) << shift;
                *sum = *sum + ((entering >> shift) & 0xff) - ((leaving >> shift) & 0xff);
            }
            let pixel = &mut target[start + offset * pixel_stride];
            *pixel = if opacity == 255 {
                opaque(color)
            } else {
                blend(color, *pixel, opacity)
            };
        }
    }
}

fn sd_rounded_box(px: f32, py: f32, width: f32, height: f32, radius: f32) -> f32 {
    let half_w = width * 0.5;
    let half_h = height * 0.5;
    let qx = (px - half_w).abs() - (half_w - radius);
    let qy = (py - half_h).abs() - (half_h - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

fn opaque(rgb: u32) -> u32 {
    0xff00_0000 | (rgb & 0x00ff_ffff)
}

fn premultiply(pixel: u32, alpha: u8) -> u32 {
    if alpha == 0 {
        return 0;
    }
    if alpha == 255 {
        return opaque(pixel);
    }
    let a = u32::from(alpha);
    let mut result = a << 24;
    for shift in [0, 8, 16] {
        let channel = (pixel >> shift) & 0xff;
        let premul = (channel * a + 127) / 255;
        result |= premul << shift;
    }
    result
}

fn blend(foreground: u32, background: u32, coverage: u8) -> u32 {
    let alpha = u32::from(coverage);
    let inverse_alpha = 255 - alpha;
    let mut result = 0;
    for shift in [0, 8, 16] {
        let foreground = (foreground >> shift) & 0xff;
        let background = (background >> shift) & 0xff;
        let channel = (foreground * alpha + background * inverse_alpha + 127) / 255;
        result |= channel << shift;
    }
    0xff00_0000 | result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_nerd_font_contains_powerline_and_nerd_font_icons() {
        let renderer = Renderer::new();
        let (width, height) = renderer.cell_size();

        assert!(width > 8);
        assert!(height > 8);
        assert!(renderer.fallback_font.has_glyph('\u{e0b0}'));
        assert!(renderer.fallback_font.has_glyph('\u{f120}'));
        assert!(renderer.fallback_font.has_glyph('\u{f2d0}'));
        assert!(renderer.fallback_font.has_glyph('\u{f2d1}'));
        assert!(renderer.fallback_font.has_glyph('\u{f00d}'));
    }

    #[test]
    fn bundled_jetbrains_mono_loads_from_a_saved_font_selection() {
        let fonts = [FontOption {
            name: JETBRAINS_MONO_NERD_FONT_NAME.to_owned(),
            path: None,
        }];
        let settings = Settings::parse(
            "font_family=JetBrainsMono Nerd Font\nfont_size=16\n",
            &fonts,
        );
        let mut renderer = Renderer::new();
        renderer.apply_font_settings(&settings, &fonts, 2.0);

        let font = renderer
            .primary_font
            .as_ref()
            .expect("bundled JetBrains Mono");
        assert_eq!(renderer.active_font_name, JETBRAINS_MONO_NERD_FONT_NAME);
        assert_eq!(renderer.font_size, 32.0);
        assert!(font.has_glyph('A'));
        assert!(font.has_glyph('\u{f303}'));
    }

    #[test]
    fn apply_font_settings_updates_cell_metrics_and_supports_fallback_glyphs() {
        let mut renderer = Renderer::new();
        let fonts = crate::settings::discover_fonts();
        let (base_w, base_h) = renderer.cell_size();

        let settings = Settings {
            font_size: 28,
            line_height_percent: 130,
            ..Default::default()
        };
        assert!(renderer.apply_font_settings(&settings, &fonts, 1.0));
        let (larger_w, larger_h) = renderer.cell_size();
        assert!(larger_w > base_w);
        assert!(larger_h > base_h);

        // Fallback Nerd Font glyph should still rasterize cleanly.
        let glyph = renderer.terminal_glyph('\u{e0b0}', 1);
        assert!(glyph.metrics.width > 0);
    }

    #[test]
    fn blends_glyph_coverage_into_cell_colors() {
        assert_eq!(blend(0xffffff, 0x000000, 0), 0xff000000);
        assert_eq!(blend(0xffffff, 0x000000, 255), 0xffffffff);
        assert_eq!(blend(0xffffff, 0x000000, 127), 0xff7f7f7f);
    }

    #[test]
    fn tui_logo_blocks_and_borders_fill_their_cell_geometry() {
        let mut renderer = Renderer::new();
        let settings = Settings {
            line_height_percent: 130,
            ..Default::default()
        };
        renderer.apply_font_settings(&settings, &[], 1.0);
        let (cell_w, cell_h) = renderer.cell_size();
        let size = PhysicalSize::new(6 * cell_w, 2 * cell_h + 2 * cell_w);
        let mut pixels = vec![0; (size.width * size.height) as usize];
        let mut terminal = Terminal::new(4, 2);
        terminal.feed("\x1b[?25l\x1b[31;44m▀▄█┃\r\n── ╹".as_bytes());
        let now = Instant::now();
        let ctx = FrameContext {
            terminal: &terminal,
            size,
            chrome: &WindowChrome::new(now, false),
            now,
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &[],
            palette: &CommandPalette::new(),
            selection: None,
            scrollbar_active: false,
        };
        renderer.render_frame(
            &mut pixels,
            size.width as usize,
            size.height as usize,
            true,
            &ctx,
        );

        let fg = opaque(settings.theme().ansi[1]);
        let bg = opaque(settings.theme().ansi[4]);
        let half = cell_h.div_ceil(2);
        let at = |x, y| pixels[((y + cell_w) * size.width + x + cell_w) as usize];
        for y in 0..cell_h {
            let (top, bottom) = if y < half { (fg, bg) } else { (bg, fg) };
            for x in 0..cell_w {
                assert_eq!(at(x, y), top);
                assert_eq!(at(cell_w + x, y), bottom);
                assert_eq!(at(2 * cell_w + x, y), fg);
            }
        }
        for y in 0..cell_h + half {
            assert_eq!(at(3 * cell_w + cell_w / 2, y), fg);
        }
        assert_eq!(at(3 * cell_w + cell_w / 2, cell_h + half), bg);
        let line_y = cell_h + (cell_h - (cell_w / 8).max(1)) / 2;
        for x in 0..2 * cell_w {
            assert_eq!(at(x, line_y), fg);
        }
    }

    #[test]
    fn palette_backdrop_blurs_in_both_directions() {
        let size = PALETTE_BLUR_RADIUS * 2 + 3;
        let center = size / 2;
        let mut pixels = vec![opaque(0); size * size];
        let mut scratch = pixels.clone();
        pixels[center * size + center] = opaque(0xffffff);

        blur_lines(&pixels, &mut scratch, size, size, 1, size, 255);
        blur_lines(&scratch, &mut pixels, size, size, size, 1, 255);

        assert!(pixels[center * size + center] < opaque(0xffffff));
        assert!(pixels[(center + 1) * size + center + 1] > opaque(0));
        assert_eq!(pixels[0], opaque(0));
    }

    #[test]
    fn rounded_window_mask_produces_transparent_antialiased_corners() {
        const W: usize = 40;
        const H: usize = 30;
        const R: u32 = 12;
        const BG: u32 = 0xff101014;

        let mut pixels = [BG; W * H];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: W,
            height: H,
        };
        canvas.apply_rounded_window_mask(R, true);

        // Extreme corners must be fully transparent (0x00000000).
        assert_eq!(pixels[0], 0);
        assert_eq!(pixels[W - 1], 0);
        assert_eq!(pixels[(H - 1) * W], 0);
        assert_eq!(pixels[H * W - 1], 0);

        // Interior center pixel remains fully opaque.
        assert_eq!(pixels[(H / 2) * W + (W / 2)], BG);
        assert_eq!(pixels[(H / 2) * W + (W / 2)] >> 24, 0xff);

        // At least one arc boundary pixel should have partial premultiplied alpha.
        let mut partial_count = 0;
        for &pixel in &pixels {
            let a = (pixel >> 24) & 0xff;
            if a > 0 && a < 255 {
                let r = (pixel >> 16) & 0xff;
                let g = (pixel >> 8) & 0xff;
                let b = pixel & 0xff;
                assert!(r <= a && g <= a && b <= a);
                partial_count += 1;
            }
        }
        assert!(partial_count > 0, "corner arc should be anti-aliased");

        // Zero radius is a no-op.
        let mut pixels2 = [BG; W * H];
        let mut canvas2 = Canvas {
            pixels: &mut pixels2,
            width: W,
            height: H,
        };
        canvas2.apply_rounded_window_mask(0, true);
        assert!(pixels2.iter().all(|&p| p == BG));
    }

    #[test]
    fn offscreen_render_handles_terminal_scrollbar_palette_and_small_windows() {
        let mut renderer = Renderer::new();
        let fonts = crate::settings::discover_fonts();
        let settings = Settings::default();
        let mut terminal = Terminal::new(40, 12);
        for i in 0..30 {
            terminal.feed(format!("line {i}\r\n").as_bytes());
        }
        let chrome = WindowChrome::new(Instant::now(), false);
        let mut palette = CommandPalette::new();
        palette.open();

        for (w, h) in [(800_u32, 600_u32), (300_u32, 200_u32)] {
            let mut pixels = vec![0_u32; (w * h) as usize];
            let ctx = FrameContext {
                terminal: &terminal,
                size: PhysicalSize::new(w, h),
                chrome: &chrome,
                now: Instant::now(),
                maximized: false,
                corner_radius: settings.corner_radius,
                settings: &settings,
                fonts: &fonts,
                palette: &palette,
                selection: None,
                scrollbar_active: true,
            };
            renderer.render_frame(&mut pixels, w as usize, h as usize, true, &ctx);

            // Outer corners stay transparent even with the palette dim backdrop drawn.
            assert_eq!(pixels[0], 0);
            assert_eq!(pixels[(w - 1) as usize], 0);
            assert_eq!(pixels[((h - 1) * w) as usize], 0);
            assert_eq!(pixels[(w * h - 1) as usize], 0);
        }
    }

    #[test]
    fn nerd_font_icons_scale_larger_when_spanning_trailing_space_and_powerline_stays_single_cell() {
        assert!(is_nerd_font_icon('\u{f31b}'));
        assert!(is_nerd_font_icon('\u{f015}'));
        assert!(!is_nerd_font_icon('\u{e0b0}'));
        assert!(!is_nerd_font_icon('\u{2500}'));
        assert!(!is_nerd_font_icon('M'));

        let mut renderer = Renderer::new();
        let (cell_w, cell_h) = renderer.cell_size();
        let (single_w, single_h) = {
            let g = renderer.terminal_glyph('\u{f31b}', 1);
            (g.metrics.width, g.metrics.height)
        };
        let (double_w, double_h) = {
            let g = renderer.terminal_glyph('\u{f31b}', 2);
            (g.metrics.width, g.metrics.height)
        };
        assert!(double_h > single_h);
        assert!(double_w > single_w);
        assert!(double_h <= cell_h as usize);
        assert!(double_w <= cell_w as usize * 2);

        // Render `\u{f31b} ` offscreen: icon pixels should span into the trailing space cell.
        let fonts = crate::settings::discover_fonts();
        let settings = Settings::default();
        let theme = settings.theme();
        let chrome = WindowChrome::new(Instant::now(), false);
        let palette = CommandPalette::new();

        let w = 200_u32;
        let h = 120_u32;
        let mut terminal = Terminal::new(8, 2);
        terminal.feed("\u{f31b} ".as_bytes());
        let mut pixels = vec![0_u32; (w * h) as usize];
        let ctx = FrameContext {
            terminal: &terminal,
            size: PhysicalSize::new(w, h),
            chrome: &chrome,
            now: Instant::now(),
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &fonts,
            palette: &palette,
            selection: None,
            scrollbar_active: false,
        };
        renderer.render_frame(&mut pixels, w as usize, h as usize, true, &ctx);

        let col1_left = cell_w as usize * 2;
        let col1_right = col1_left + cell_w as usize;
        let row0_top = cell_w as usize;
        let row0_bottom = row0_top + cell_h as usize;
        let bg_pixel = opaque(theme.bg);
        let mut spanned_pixels = 0;
        for y in row0_top..row0_bottom {
            for x in col1_left..col1_right {
                if pixels[y * w as usize + x] != bg_pixel {
                    spanned_pixels += 1;
                }
            }
        }
        assert!(
            spanned_pixels > 0,
            "icon followed by matching space should render into the trailing cell"
        );

        // Render `\u{f31b}` followed by a different background space: icon must stay in cell 0.
        let mut terminal2 = Terminal::new(8, 2);
        terminal2.feed("\u{f31b}\x1b[41m ".as_bytes());
        let mut pixels2 = vec![0_u32; (w * h) as usize];
        let ctx2 = FrameContext {
            terminal: &terminal2,
            size: PhysicalSize::new(w, h),
            chrome: &chrome,
            now: Instant::now(),
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &fonts,
            palette: &palette,
            selection: None,
            scrollbar_active: false,
        };
        renderer.render_frame(&mut pixels2, w as usize, h as usize, true, &ctx2);

        let red_bg = opaque(theme.ansi[1]);
        for y in row0_top..row0_bottom {
            for x in col1_left..col1_right {
                assert_eq!(pixels2[y * w as usize + x], red_bg);
            }
        }
    }

    #[test]
    fn chrome_buttons_overlay_two_gradients_and_change_color_on_hover() {
        use std::time::Duration;
        use winit::dpi::PhysicalPosition;

        let mut renderer = Renderer::new();
        let fonts = crate::settings::discover_fonts();
        let settings = Settings::default();
        let theme = settings.theme();
        let palette = CommandPalette::new();

        let w = 800_u32;
        let h = 600_u32;
        let size = PhysicalSize::new(w, h);
        let (cols, rows) = crate::window_chrome::content_grid(size, renderer.cell_size());
        let mut terminal = Terminal::new(cols, rows);
        terminal.feed(b"\x1b[44m\x1b[2J");
        let t0 = Instant::now();
        let mut chrome_min = WindowChrome::new(t0, false);
        let rects = WindowChrome::button_rects(size);
        let min_rect = rects[0];
        let close_rect = rects[2];

        let visible_at = t0 + Duration::from_millis(crate::window_chrome::FADE_MS + 10);

        // Hover over Minimize button.
        chrome_min.cursor_moved(
            PhysicalPosition::new(
                f64::from(min_rect.x + min_rect.width / 2),
                f64::from(min_rect.y + min_rect.height / 2),
            ),
            size,
            t0,
        );
        let mut pixels_min = vec![0_u32; (w * h) as usize];
        let ctx_min = FrameContext {
            terminal: &terminal,
            size,
            chrome: &chrome_min,
            now: visible_at,
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &fonts,
            palette: &palette,
            selection: None,
            scrollbar_active: false,
        };
        renderer.render_frame(&mut pixels_min, w as usize, h as usize, true, &ctx_min);

        let panel_left = WindowChrome::controls_left(size) as usize;
        let content_top = renderer.cell_size().0 as usize;
        let sample = |x, y| pixels_min[y * w as usize + x];
        let fade_left = panel_left - CONTROLS_FADE_WIDTH;
        let horizontal_midpoint = fade_left + CONTROLS_FADE_WIDTH / 2;
        let vertical_midpoint = (CONTROLS_HEIGHT + CONTROLS_FADE_HEIGHT / 2) as usize;
        assert_eq!(sample(fade_left, content_top), opaque(theme.ansi[4]));
        assert_eq!(
            sample(horizontal_midpoint, content_top),
            blend(theme.bg, opaque(theme.ansi[4]), 128)
        );
        assert_eq!(sample(panel_left, content_top), opaque(theme.bg));
        assert_eq!(
            sample(panel_left, CONTROLS_HEIGHT as usize - 1),
            opaque(theme.bg)
        );
        assert_eq!(
            sample(panel_left, vertical_midpoint),
            blend(theme.bg, opaque(theme.ansi[4]), 128)
        );
        assert_eq!(
            sample(horizontal_midpoint, vertical_midpoint),
            blend(theme.bg, opaque(theme.ansi[4]), 64)
        );
        assert_eq!(
            sample(
                panel_left,
                (CONTROLS_HEIGHT + CONTROLS_FADE_HEIGHT) as usize
            ),
            opaque(theme.ansi[4])
        );

        // Hover over Close button -> Close icon shifts to theme.ansi[9] red instead of muted.
        let mut chrome_close = WindowChrome::new(t0, false);
        chrome_close.cursor_moved(
            PhysicalPosition::new(
                f64::from(close_rect.x + close_rect.width / 2),
                f64::from(close_rect.y + close_rect.height / 2),
            ),
            size,
            t0,
        );
        let mut pixels_close = vec![0_u32; (w * h) as usize];
        let ctx_close = FrameContext {
            terminal: &terminal,
            size,
            chrome: &chrome_close,
            now: visible_at,
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &fonts,
            palette: &palette,
            selection: None,
            scrollbar_active: false,
        };
        renderer.render_frame(&mut pixels_close, w as usize, h as usize, true, &ctx_close);

        // Hover changes the icon, while the shared panel stays the same.
        assert_eq!(
            pixels_close[content_top * w as usize + panel_left],
            sample(panel_left, content_top)
        );

        let mut close_pixels_min = Vec::new();
        let mut close_pixels_hover = Vec::new();
        for y in close_rect.y..(close_rect.y + close_rect.height) {
            for x in close_rect.x..(close_rect.x + close_rect.width) {
                let idx = y as usize * w as usize + x as usize;
                close_pixels_min.push(pixels_min[idx]);
                close_pixels_hover.push(pixels_close[idx]);
            }
        }
        assert_ne!(
            close_pixels_min, close_pixels_hover,
            "hovering close button should change icon color"
        );
        assert!(
            close_pixels_hover.contains(&opaque(theme.ansi[9])),
            "hovered close icon should use theme red"
        );
    }

    #[test]
    fn render_frame_insets_text_by_one_cell_horizontally() {
        let mut renderer = Renderer::new();
        let (cell_w, _) = renderer.cell_size();
        let fonts = crate::settings::discover_fonts();
        let chrome = WindowChrome::new(Instant::now(), false);
        let palette = CommandPalette::new();

        let w = 240_u32;
        let h = 160_u32;
        let mut terminal = Terminal::new(8, 2);
        terminal.feed(b"\x1b[41m ");

        let settings = Settings::default();
        let theme = settings.theme();
        let mut pixels = vec![0_u32; (w * h) as usize];
        let ctx = FrameContext {
            terminal: &terminal,
            size: PhysicalSize::new(w, h),
            chrome: &chrome,
            now: Instant::now(),
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &fonts,
            palette: &palette,
            selection: None,
            scrollbar_active: false,
        };
        renderer.render_frame(&mut pixels, w as usize, h as usize, true, &ctx);

        let top = cell_w as usize;
        let left = cell_w as usize;
        assert_eq!(pixels[top * w as usize + (left - 1)], opaque(theme.bg));
        assert_eq!(pixels[(top - 1) * w as usize + left], opaque(theme.bg));
        assert_eq!(pixels[top * w as usize + left], opaque(theme.ansi[1]));
    }

    #[test]
    fn selected_terminal_cells_use_the_selection_background() {
        let mut renderer = Renderer::new();
        let (cell_w, cell_h) = renderer.cell_size();
        let fonts = crate::settings::discover_fonts();
        let settings = Settings::default();
        let terminal = {
            let mut terminal = Terminal::new(8, 2);
            terminal.feed(b"A");
            terminal
        };
        let chrome = WindowChrome::new(Instant::now(), false);
        let palette = CommandPalette::new();
        let selection = Some(SelectionRange::new(
            crate::selection::CellPosition { col: 1, row: 0 },
            crate::selection::CellPosition { col: 1, row: 0 },
        ));
        let w = 240_u32;
        let h = 160_u32;
        let mut pixels = vec![0_u32; (w * h) as usize];
        let ctx = FrameContext {
            terminal: &terminal,
            size: PhysicalSize::new(w, h),
            chrome: &chrome,
            now: Instant::now(),
            maximized: false,
            corner_radius: 0,
            settings: &settings,
            fonts: &fonts,
            palette: &palette,
            selection,
            scrollbar_active: false,
        };
        renderer.render_frame(&mut pixels, w as usize, h as usize, true, &ctx);

        let x = cell_w as usize + cell_w as usize + cell_w as usize / 2;
        let y = cell_w as usize + cell_h as usize / 2;
        assert_eq!(
            pixels[y * w as usize + x],
            opaque(settings.theme().palette_selected)
        );
    }
}
