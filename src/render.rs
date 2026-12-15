use std::num::NonZeroU32;

use font8x8::{UnicodeFonts, BASIC_FONTS};
use softbuffer::Surface;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::terminal::{Cell, Terminal};

const CELL_WIDTH: usize = 8;
const CELL_HEIGHT: usize = 8;
const BACKGROUND: u32 = 0x101014;

pub fn draw(
    surface: &mut Surface<std::sync::Arc<Window>, std::sync::Arc<Window>>,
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
    buffer.fill(BACKGROUND);

    for row in 0..terminal.rows() {
        for col in 0..terminal.cols() {
            let cell = terminal.cell(col, row);
            draw_cell(
                &mut buffer,
                pixel_width,
                pixel_height,
                col * CELL_WIDTH,
                row * CELL_HEIGHT,
                cell,
                terminal.cursor() == (col, row),
            );
        }
    }

    buffer.present()
}

fn draw_cell(
    pixels: &mut [u32],
    pixel_width: usize,
    pixel_height: usize,
    left: usize,
    top: usize,
    cell: Cell,
    is_cursor: bool,
) {
    let (foreground, background) = if is_cursor {
        (cell.bg, cell.fg)
    } else {
        (cell.fg, cell.bg)
    };

    for y in 0..CELL_HEIGHT {
        let py = top + y;
        if py >= pixel_height {
            continue;
        }
        let glyph_row = BASIC_FONTS.get(cell.ch).unwrap_or_else(|| {
            BASIC_FONTS
                .get('?')
                .expect("the basic font includes a question mark")
        })[y];

        for x in 0..CELL_WIDTH {
            let px = left + x;
            if px >= pixel_width {
                continue;
            }
            let set = glyph_row & (1 << x) != 0;
            pixels[py * pixel_width + px] = if set { foreground } else { background };
        }
    }
}
