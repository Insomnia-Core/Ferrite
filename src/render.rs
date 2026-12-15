use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;

use fontdue::{Font, FontSettings, Metrics};
use softbuffer::Surface;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::terminal::{Cell, Terminal};
use crate::window_chrome::{
    ChromeButton, WindowChrome, CONTENT_PADDING, CONTENT_TOP, CORNER_RADIUS, ROUNDED_CORNERS,
};

const FONT_SIZE: f32 = 20.0;
const BACKGROUND: u32 = 0x101014;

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

    pub fn draw(
        &mut self,
        surface: &mut Surface<Arc<Window>, Arc<Window>>,
        terminal: &Terminal,
        size: PhysicalSize<u32>,
        chrome: &WindowChrome,
        now: Instant,
        maximized: bool,
    ) -> Result<(), softbuffer::SoftBufferError> {
        let width = size.width.max(1);
        let height = size.height.max(1);
        surface.resize(
            NonZeroU32::new(width).expect("width was clamped to at least one"),
            NonZeroU32::new(height).expect("height was clamped to at least one"),
        )?;

        let mut buffer = surface.buffer_mut()?;
        let pixel_width = buffer.width().get() as usize;
        let pixel_height = buffer.height().get() as usize;
        let cell_width = self.cell_width;
        let cell_height = self.cell_height;
        let baseline = self.baseline;
        let cursor = terminal.cursor();
        buffer.fill(BACKGROUND);
        {
            let mut canvas = Canvas {
                pixels: &mut buffer,
                width: pixel_width,
                height: pixel_height,
            };

            for row in 0..terminal.rows() {
                for col in 0..terminal.cols() {
                    let cell = terminal.cell(col, row);
                    let glyph = self.glyph(cell.ch);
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
                    let close_hovered =
                        rect.button == ChromeButton::Close && hovered == Some(ChromeButton::Close);
                    let background = if close_hovered { 0xc42b1c } else { 0x37383d };
                    let alpha = (opacity * 224.0).round() as u8;
                    canvas.fill_rounded_rect(rect, background, alpha, CORNER_RADIUS);

                    let glyph = self.glyph(rect.button.glyph(maximized));
                    let icon_baseline = (rect.height as f32 - cell_height as f32) / 2.0 + baseline;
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

            if ROUNDED_CORNERS {
                let radius = if maximized { 0 } else { CORNER_RADIUS };
                canvas.fill_corners_mask(width as usize, height as usize, radius, BACKGROUND);
            }
        }

        buffer.present()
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

    fn fill_corners_mask(&mut self, width: usize, height: usize, radius: u32, color: u32) {
        if radius == 0 || width < (radius * 2) as usize || height < (radius * 2) as usize {
            return;
        }
        let radius = radius as usize;
        let radius_squared = (radius * radius) as isize;

        // Top-left corner: outside the rounded rect.
        for y in 0..radius {
            for x in 0..radius {
                let dx = x as isize - radius as isize;
                let dy = y as isize - radius as isize;
                if dx * dx + dy * dy > radius_squared {
                    let index = y * width + x;
                    if index < self.pixels.len() {
                        self.pixels[index] = color;
                    }
                }
            }
        }

        // Top-right corner.
        for y in 0..radius {
            for x in (width - radius)..width {
                let dx = x as isize - (width - radius) as isize;
                let dy = y as isize - radius as isize;
                if dx * dx + dy * dy > radius_squared {
                    let index = y * width + x;
                    if index < self.pixels.len() {
                        self.pixels[index] = color;
                    }
                }
            }
        }

        // Bottom-left corner.
        for y in (height - radius)..height {
            for x in 0..radius {
                let dx = x as isize - radius as isize;
                let dy = y as isize - (height - radius) as isize;
                if dx * dx + dy * dy > radius_squared {
                    let index = y * width + x;
                    if index < self.pixels.len() {
                        self.pixels[index] = color;
                    }
                }
            }
        }

        // Bottom-right corner.
        for y in (height - radius)..height {
            for x in (width - radius)..width {
                let dx = x as isize - (width - radius) as isize;
                let dy = y as isize - (height - radius) as isize;
                if dx * dx + dy * dy > radius_squared {
                    let index = y * width + x;
                    if index < self.pixels.len() {
                        self.pixels[index] = color;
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
    result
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
        assert_eq!(blend(0xffffff, 0x000000, 0), 0x000000);
        assert_eq!(blend(0xffffff, 0x000000, 255), 0xffffff);
        assert_eq!(blend(0xffffff, 0x000000, 127), 0x7f7f7f);
    }

    #[test]
    fn fill_corners_mask_rounds_the_four_corners() {
        const W: usize = 20;
        const H: usize = 10;
        const R: u32 = 4;
        const BG: u32 = 0x101014;
        const OTHER: u32 = 0xffffff;

        let mut pixels = [OTHER; 200];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: W,
            height: H,
        };
        canvas.fill_corners_mask(W, H, R, BG);

        // Corner regions outside the rounded rect should be BACKGROUND.
        let mut corner_count = 0;
        for y in 0..R as usize {
            for x in 0..R as usize {
                let dx = x as isize - R as isize;
                let dy = y as isize - R as isize;
                if dx * dx + dy * dy > (R * R) as isize {
                    assert_eq!(pixels[y * W + x], BG);
                    corner_count += 1;
                }
            }
        }
        assert!(corner_count > 0, "corners should be masked");

        // Center area should be untouched (still OTHER).
        assert_eq!(pixels[(H / 2) * W + (W / 2)], OTHER);

        // Zero radius is a no-op.
        let mut pixels2 = [OTHER; 200];
        let mut canvas2 = Canvas {
            pixels: &mut pixels2,
            width: W,
            height: H,
        };
        canvas2.fill_corners_mask(W, H, 0, BG);
        assert_eq!(pixels2[(H / 2) * W + (W / 2)], OTHER);
    }
}
