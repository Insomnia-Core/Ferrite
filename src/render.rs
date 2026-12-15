use std::collections::HashMap;
use std::error::Error;
use std::time::Instant;

use fontdue::{Font, FontSettings, Metrics};
use winit::dpi::PhysicalSize;

use crate::surface::WindowSurface;
use crate::terminal::{Cell, Terminal};
use crate::window_chrome::{
    ChromeButton, WindowChrome, CONTENT_PADDING, CONTENT_TOP, CORNER_RADIUS, ROUNDED_CORNERS,
};

const FONT_SIZE: f32 = 20.0;
const BACKGROUND: u32 = 0x101014;
const WINDOW_BORDER: u32 = 0x2e303a;
const BUTTON_CORNER_RADIUS: u32 = 8;

struct Glyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

pub struct Renderer {
    font: Font,
    glyphs: HashMap<char, Glyph>,
    cell_width: usize,
    cell_height: usize,
    baseline: f32,
}

impl Renderer {
    pub fn new() -> Self {
        let font = Font::from_bytes(
            &include_bytes!("../assets/FiraCodeNerdFontMono-Regular.ttf")[..],
            FontSettings::default(),
        )
        .expect("the bundled FiraCode Nerd Font should be valid");
        let line_metrics = font
            .horizontal_line_metrics(FONT_SIZE)
            .expect("the bundled Nerd Font should include horizontal line metrics");
        let cell_width = font.metrics('M', FONT_SIZE).advance_width.ceil() as usize;
        let cell_height = line_metrics.new_line_size.ceil() as usize;
        let baseline =
            (cell_height as f32 - line_metrics.new_line_size) / 2.0 + line_metrics.ascent;

        Self {
            font,
            glyphs: HashMap::new(),
            cell_width: cell_width.max(1),
            cell_height: cell_height.max(1),
            baseline,
        }
    }

    pub fn cell_size(&self) -> (u32, u32) {
        (self.cell_width as u32, self.cell_height as u32)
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
                let cursor = terminal.cursor();
                pixels.fill(opaque(BACKGROUND));

                for row in 0..terminal.rows() {
                    for col in 0..terminal.cols() {
                        let cell = terminal.cell(col, row);
                        let glyph = self.glyph(cell.ch);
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
                            cursor == (col, row),
                            glyph,
                        );
                    }
                }

                let opacity = chrome.opacity(now);
                if opacity > 0.01 {
                    let hovered = chrome.hovered_button(size, now);
                    for rect in WindowChrome::button_rects(size) {
                        let close_hovered = rect.button == ChromeButton::Close
                            && hovered == Some(ChromeButton::Close);
                        let background = if close_hovered { 0xc42b1c } else { 0x37383d };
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

                        let glyph = self.glyph(rect.button.glyph(maximized));
                        let icon_baseline =
                            (rect.height as f32 - cell_height as f32) / 2.0 + baseline;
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
                            0xf1f1f1,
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
                    canvas.stroke_rounded_window_border(corner_radius, WINDOW_BORDER);
                    canvas.apply_rounded_window_mask(corner_radius, supports_alpha);
                }
            },
        )
    }

    fn glyph(&mut self, ch: char) -> &Glyph {
        let rendered_char = if self.font.has_glyph(ch) { ch } else { '?' };
        self.glyphs.entry(ch).or_insert_with(|| {
            let (metrics, bitmap) = self.font.rasterize(rendered_char, FONT_SIZE);
            Glyph { metrics, bitmap }
        })
    }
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
    fn draw_cell(&mut self, geometry: CellGeometry, cell: Cell, is_cursor: bool, glyph: &Glyph) {
        let CellGeometry {
            left,
            top,
            width: cell_width,
            height: cell_height,
            baseline: _,
        } = geometry;
        let (foreground, background) = if is_cursor {
            (cell.bg, cell.fg)
        } else {
            (cell.fg, cell.bg)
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
        let left = rect.x as usize;
        let top = rect.y as usize;
        let width = rect.width as usize;
        let height = rect.height as usize;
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
        assert!(renderer.font.has_glyph('\u{e0b0}'));
        assert!(renderer.font.has_glyph('\u{f120}'));
        assert!(renderer.font.has_glyph('\u{f2d0}'));
        assert!(renderer.font.has_glyph('\u{f2d1}'));
        assert!(renderer.font.has_glyph('\u{f00d}'));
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
