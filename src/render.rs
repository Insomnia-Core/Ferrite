use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use fontdue::{Font, FontSettings, Metrics};
use softbuffer::Surface;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::terminal::{Cell, Terminal};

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
                            left: col * cell_width,
                            top: row * cell_height,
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
            baseline,
        } = geometry;
        let (foreground, background) = if is_cursor {
            (cell.bg, cell.fg)
        } else {
            (cell.fg, cell.bg)
        };

        for y in 0..cell_height {
            let py = top + y;
            if py >= self.height {
                continue;
            }
            for x in 0..cell_width {
                let px = left + x;
                if px < self.width {
                    self.pixels[py * self.width + px] = background;
                }
            }
        }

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
                    self.pixels[index] = blend(foreground, background, coverage);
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
    }

    #[test]
    fn blends_glyph_coverage_into_cell_colors() {
        assert_eq!(blend(0xffffff, 0x000000, 0), 0x000000);
        assert_eq!(blend(0xffffff, 0x000000, 255), 0xffffff);
        assert_eq!(blend(0xffffff, 0x000000, 127), 0x7f7f7f);
    }
}
