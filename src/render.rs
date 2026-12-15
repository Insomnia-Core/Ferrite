use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::time::Instant;

use fontdue::{Font, FontSettings, Metrics};
use winit::dpi::PhysicalSize;

use crate::settings::{FontOption, Settings, Theme, BUNDLED_FONT_NAME, DEFAULT_FONT_SIZE};
use crate::surface::WindowSurface;
use crate::terminal::{Cell, Terminal};
use crate::window_chrome::{
    scrollbar_rect, ChromeButton, WindowChrome, CONTENT_PADDING, CONTENT_TOP, CORNER_RADIUS,
    ROUNDED_CORNERS,
};

const UI_ICON_SIZE: f32 = 20.0;
const BUTTON_CORNER_RADIUS: u32 = 8;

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
    terminal_glyphs: HashMap<char, Glyph>,
    ui_glyphs: HashMap<(char, u16), Glyph>,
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
            cell_width,
            cell_height,
            baseline,
        }
    }

    pub fn cell_size(&self) -> (u32, u32) {
        (self.cell_width as u32, self.cell_height as u32)
    }

    pub fn apply_font_settings(&mut self, settings: &Settings, fonts: &[FontOption]) -> bool {
        let old_size = (self.cell_width, self.cell_height);
        let new_font_size = settings.font_size as f32;
        let size_changed = (self.font_size - new_font_size).abs() > f32::EPSILON;
        let family_changed = !self
            .active_font_name
            .eq_ignore_ascii_case(&settings.font_family);

        if family_changed {
            let loaded = fonts
                .iter()
                .find(|font| font.name.eq_ignore_ascii_case(&settings.font_family))
                .and_then(|option| {
                    let path = option.path.as_ref()?;
                    let bytes = fs::read(path).ok()?;
                    let font = Font::from_bytes(bytes, FontSettings::default()).ok()?;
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
        } else if size_changed {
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

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        surface: &mut WindowSurface,
        terminal: &Terminal,
        size: PhysicalSize<u32>,
        chrome: &WindowChrome,
        now: Instant,
        maximized: bool,
        corner_radius: u32,
        theme: &Theme,
        show_scrollbar: bool,
        scrollbar_active: bool,
    ) -> Result<(), Box<dyn Error>> {
        let width = size.width.max(1);
        let height = size.height.max(1);
        surface.draw(
            width,
            height,
            |pixels, pixel_width, pixel_height, supports_alpha| {
                let cell_width = self.cell_width;
                let cell_height = self.cell_height;
                let baseline = self.baseline;
                let cursor = terminal.visible_cursor();
                pixels.fill(opaque(theme.bg));

                for row in 0..terminal.rows() {
                    for col in 0..terminal.cols() {
                        let cell = terminal.visible_cell(col, row);
                        let glyph = self.terminal_glyph(cell.ch);
                        let mut canvas = Canvas {
                            pixels,
                            width: pixel_width,
                            height: pixel_height,
                        };
                        canvas.draw_cell(
                            CellGeometry {
                                left: CONTENT_PADDING as usize + col * cell_width,
                                top: CONTENT_TOP as usize + row * cell_height,
                                width: cell_width,
                                height: cell_height,
                                baseline,
                            },
                            cell,
                            cursor == Some((col, row)),
                            theme,
                            glyph,
                        );
                    }
                }

                if show_scrollbar && !terminal.in_alt_screen() {
                    if let Some(sb) = scrollbar_rect(
                        size,
                        terminal.rows(),
                        terminal.scrollback_len(),
                        terminal.scroll_offset(),
                    ) {
                        let mut canvas = Canvas {
                            pixels,
                            width: pixel_width,
                            height: pixel_height,
                        };
                        if scrollbar_active {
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
                        let (thumb_color, thumb_alpha) = if scrollbar_active {
                            (theme.scrollbar_hover, 235)
                        } else if terminal.is_scrolled() {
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

                let opacity = chrome.opacity(now);
                if opacity > 0.01 {
                    let hovered = chrome.hovered_button(size, now);
                    let ui_line_metrics = self
                        .fallback_font
                        .horizontal_line_metrics(UI_ICON_SIZE)
                        .expect("the bundled Nerd Font should include horizontal line metrics");
                    for rect in WindowChrome::button_rects(size) {
                        let close_hovered = rect.button == ChromeButton::Close
                            && hovered == Some(ChromeButton::Close);
                        let background = if close_hovered {
                            0xc42b1c
                        } else {
                            theme.chrome_button
                        };
                        let alpha = (opacity * 224.0).round() as u8;
                        let mut canvas = Canvas {
                            pixels,
                            width: pixel_width,
                            height: pixel_height,
                        };
                        canvas.fill_rounded_rect(
                            rect,
                            background,
                            alpha,
                            BUTTON_CORNER_RADIUS.min(CORNER_RADIUS),
                        );

                        let glyph = self.ui_glyph(rect.button.glyph(maximized), UI_ICON_SIZE);
                        let icon_baseline = (rect.height as f32 - ui_line_metrics.new_line_size)
                            / 2.0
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
                            theme.chrome_button_fg,
                            opacity,
                            glyph,
                        );
                    }
                }

                if ROUNDED_CORNERS && corner_radius > 0 {
                    let mut canvas = Canvas {
                        pixels,
                        width: pixel_width,
                        height: pixel_height,
                    };
                    canvas.stroke_rounded_window_border(corner_radius, theme.border);
                    canvas.apply_rounded_window_mask(corner_radius, supports_alpha);
                }
            },
        )
    }

    fn terminal_glyph(&mut self, ch: char) -> &Glyph {
        let font_size = self.font_size;
        let primary = self.primary_font.as_ref();
        let fallback = &self.fallback_font;
        self.terminal_glyphs.entry(ch).or_insert_with(|| {
            let (metrics, bitmap) = if let Some(font) = primary.filter(|f| f.has_glyph(ch)) {
                font.rasterize(ch, font_size)
            } else if fallback.has_glyph(ch) {
                fallback.rasterize(ch, font_size)
            } else {
                primary.unwrap_or(fallback).rasterize('?', font_size)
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
    fn draw_cell(
        &mut self,
        geometry: CellGeometry,
        cell: Cell,
        is_cursor: bool,
        theme: &Theme,
        glyph: &Glyph,
    ) {
        let CellGeometry {
            left,
            top,
            width: cell_width,
            height: cell_height,
            baseline: _,
        } = geometry;
        let cell_fg = cell.fg.resolve(theme, cell.bold);
        let cell_bg = cell.bg.resolve(theme, false);
        let (foreground, background) = if is_cursor {
            (cell_bg, theme.cursor)
        } else {
            (cell_fg, cell_bg)
        };

        self.fill_rect(left, top, cell_width, cell_height, background);
        self.draw_glyph(geometry, foreground, 1.0, glyph);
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

    fn fill_rounded_rect(
        &mut self,
        rect: crate::window_chrome::ButtonRect,
        color: u32,
        alpha: u8,
        radius: u32,
    ) {
        self.fill_rounded_rect_xywh(
            rect.x as usize,
            rect.y as usize,
            rect.width as usize,
            rect.height as usize,
            color,
            alpha,
            radius,
        );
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

        for y in 0..glyph.metrics.height {
            for x in 0..glyph.metrics.width {
                let px = glyph_left + x as isize;
                let py = glyph_top + y as isize;
                if px < left as isize
                    || px >= (left + cell_width) as isize
                    || py < top as isize
                    || py >= (top + cell_height) as isize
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
    fn apply_font_settings_updates_cell_metrics_and_supports_fallback_glyphs() {
        let mut renderer = Renderer::new();
        let fonts = crate::settings::discover_fonts();
        let (base_w, base_h) = renderer.cell_size();

        let settings = Settings {
            font_size: 28,
            line_height_percent: 130,
            ..Default::default()
        };
        assert!(renderer.apply_font_settings(&settings, &fonts));
        let (larger_w, larger_h) = renderer.cell_size();
        assert!(larger_w > base_w);
        assert!(larger_h > base_h);

        // Fallback Nerd Font glyph should still rasterize cleanly.
        let glyph = renderer.terminal_glyph('\u{e0b0}');
        assert!(glyph.metrics.width > 0);
    }

    #[test]
    fn blends_glyph_coverage_into_cell_colors() {
        assert_eq!(blend(0xffffff, 0x000000, 0), 0xff000000);
        assert_eq!(blend(0xffffff, 0x000000, 255), 0xffffffff);
        assert_eq!(blend(0xffffff, 0x000000, 127), 0xff7f7f7f);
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
}
