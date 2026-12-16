use std::time::{Duration, Instant};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{CursorIcon, ResizeDirection};

pub const RESIZE_MARGIN: f64 = 6.0;
const CONTROLS_WIDTH: u32 = 110;
pub const CONTROLS_HEIGHT: u32 = 38;
pub const ROUNDED_CORNERS: bool = true;
// Corner radius for the transparent window frame and transient controls.
pub const CORNER_RADIUS: u32 = 12;
pub const FADE_MS: u64 = 150;
// Window transparency enables alpha-masked rounded corners on Wayland/X11.
pub const TRANSPARENT: bool = true;

const BUTTON_WIDTH: u32 = 28;
const BUTTON_HEIGHT: u32 = 26;
const BUTTON_GAP: u32 = 2;
const BUTTON_RIGHT_INSET: u32 = 10;
const DOUBLE_CLICK_MS: u64 = 450;
const DOUBLE_CLICK_DISTANCE: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeButton {
    Minimize,
    Maximize,
    Close,
}

impl ChromeButton {
    pub fn glyph(self, maximized: bool) -> char {
        match self {
            Self::Minimize => '\u{f2d1}',
            Self::Maximize if maximized => '\u{f2d2}',
            Self::Maximize => '\u{f2d0}',
            Self::Close => '\u{f00d}',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonRect {
    pub button: ChromeButton,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ButtonRect {
    pub fn contains(self, position: PhysicalPosition<f64>) -> bool {
        position.x >= f64::from(self.x)
            && position.x < f64::from(self.x + self.width)
            && position.y >= f64::from(self.y)
            && position.y < f64::from(self.y + self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    Resize(ResizeDirection),
    Button(ChromeButton),
    Drag,
    Content,
}

struct Fade {
    from: f32,
    target: f32,
    started: Instant,
}

impl Fade {
    fn new(now: Instant) -> Self {
        Self {
            from: 0.0,
            target: 0.0,
            started: now,
        }
    }

    fn set_target(&mut self, target: f32, now: Instant) {
        if self.target == target {
            return;
        }
        self.from = self.value(now);
        self.target = target;
        self.started = now;
    }

    fn value(&self, now: Instant) -> f32 {
        let progress = (now.duration_since(self.started).as_secs_f32() * 1000.0 / FADE_MS as f32)
            .clamp(0.0, 1.0);
        self.from + (self.target - self.from) * progress
    }

    fn is_animating(&self, now: Instant) -> bool {
        (self.value(now) - self.target).abs() > f32::EPSILON
    }
}

pub struct WindowChrome {
    pointer: Option<PhysicalPosition<f64>>,
    fade: Fade,
    last_drag_click: Option<(Instant, PhysicalPosition<f64>)>,
    native_decorations: bool,
}

impl WindowChrome {
    pub fn new(now: Instant, native_decorations: bool) -> Self {
        Self {
            pointer: None,
            fade: Fade::new(now),
            last_drag_click: None,
            native_decorations,
        }
    }

    pub fn cursor_moved(
        &mut self,
        position: PhysicalPosition<f64>,
        size: PhysicalSize<u32>,
        now: Instant,
    ) {
        self.pointer = Some(position);
        self.fade.set_target(
            if !self.native_decorations
                && position.x >= f64::from(Self::controls_left(size))
                && position.x < f64::from(size.width)
                && position.y >= 0.0
                && position.y < f64::from(CONTROLS_HEIGHT)
            {
                1.0
            } else {
                0.0
            },
            now,
        );
    }

    pub fn cursor_left(&mut self, now: Instant) {
        self.pointer = None;
        self.fade.set_target(0.0, now);
    }

    pub fn pointer(&self) -> Option<PhysicalPosition<f64>> {
        self.pointer
    }

    pub fn opacity(&self, now: Instant) -> f32 {
        self.fade.value(now)
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.fade.is_animating(now)
    }

    pub fn hit_target(
        &self,
        size: PhysicalSize<u32>,
        cell_width: u32,
        now: Instant,
        mouse_reporting: bool,
    ) -> HitTarget {
        if self.native_decorations {
            return HitTarget::Content;
        }
        let Some(position) = self.pointer else {
            return HitTarget::Content;
        };

        if let Some(direction) = resize_direction(position, size) {
            return HitTarget::Resize(direction);
        }
        if let Some(button) = self.hovered_button(size, now) {
            return HitTarget::Button(button);
        }
        if !mouse_reporting
            && position.y < f64::from(cell_width)
            && position.x < f64::from(Self::controls_left(size))
        {
            return HitTarget::Drag;
        }
        HitTarget::Content
    }

    pub fn cursor_icon(
        &self,
        size: PhysicalSize<u32>,
        cell_width: u32,
        now: Instant,
        mouse_reporting: bool,
    ) -> CursorIcon {
        match self.hit_target(size, cell_width, now, mouse_reporting) {
            HitTarget::Resize(direction) => direction.into(),
            HitTarget::Button(_) => CursorIcon::Pointer,
            HitTarget::Drag => CursorIcon::Move,
            HitTarget::Content => CursorIcon::Default,
        }
    }

    pub fn button_rects(size: PhysicalSize<u32>) -> [ButtonRect; 3] {
        let total_width = BUTTON_WIDTH * 3 + BUTTON_GAP * 2;
        let start_x = size.width.saturating_sub(total_width + BUTTON_RIGHT_INSET);
        let buttons = [
            ChromeButton::Minimize,
            ChromeButton::Maximize,
            ChromeButton::Close,
        ];
        std::array::from_fn(|index| ButtonRect {
            button: buttons[index],
            x: start_x + index as u32 * (BUTTON_WIDTH + BUTTON_GAP),
            y: (CONTROLS_HEIGHT - BUTTON_HEIGHT) / 2,
            width: BUTTON_WIDTH,
            height: BUTTON_HEIGHT,
        })
    }

    pub fn controls_left(size: PhysicalSize<u32>) -> u32 {
        size.width.saturating_sub(CONTROLS_WIDTH)
    }

    pub fn hovered_button(&self, size: PhysicalSize<u32>, now: Instant) -> Option<ChromeButton> {
        if self.opacity(now) <= 0.12 {
            return None;
        }
        let position = self.pointer?;
        Self::button_rects(size)
            .into_iter()
            .find(|rect| rect.contains(position))
            .map(|rect| rect.button)
    }

    pub fn drag_click_is_double(&mut self, now: Instant) -> bool {
        let Some(position) = self.pointer else {
            return false;
        };
        if let Some((previous, previous_position)) = self.last_drag_click {
            let close_in_time =
                now.duration_since(previous) <= Duration::from_millis(DOUBLE_CLICK_MS);
            let close_in_space = (position.x - previous_position.x).abs() <= DOUBLE_CLICK_DISTANCE
                && (position.y - previous_position.y).abs() <= DOUBLE_CLICK_DISTANCE;
            if close_in_time && close_in_space {
                self.last_drag_click = None;
                return true;
            }
        }
        self.last_drag_click = Some((now, position));
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollbarRect {
    pub track_x: u32,
    pub track_y: u32,
    pub track_width: u32,
    pub track_height: u32,
    pub thumb_y: u32,
    pub thumb_height: u32,
}

impl ScrollbarRect {
    pub fn contains_track(self, position: PhysicalPosition<f64>) -> bool {
        position.x >= f64::from(self.track_x.saturating_sub(3))
            && position.x < f64::from(self.track_x + self.track_width + 2)
            && position.y >= f64::from(self.track_y)
            && position.y < f64::from(self.track_y + self.track_height)
    }

    pub fn contains_thumb(self, position: PhysicalPosition<f64>) -> bool {
        self.contains_track(position)
            && position.y >= f64::from(self.thumb_y)
            && position.y < f64::from(self.thumb_y + self.thumb_height)
    }

    pub fn offset_for_pointer_y(self, y: f64, scrollback_len: usize) -> usize {
        if scrollback_len == 0 {
            return 0;
        }
        let scrollable_track = self.track_height.saturating_sub(self.thumb_height);
        if scrollable_track == 0 {
            return 0;
        }
        let centered_top = y - f64::from(self.thumb_height) * 0.5;
        let fraction = ((centered_top - f64::from(self.track_y)) / f64::from(scrollable_track))
            .clamp(0.0, 1.0);
        ((1.0 - fraction) * scrollback_len as f64).round() as usize
    }
}

pub fn scrollbar_rect(
    size: PhysicalSize<u32>,
    cell_width: u32,
    rows: usize,
    scrollback_len: usize,
    scroll_offset: usize,
) -> Option<ScrollbarRect> {
    let track_height = size.height.saturating_sub(cell_width.saturating_mul(2));
    if scrollback_len == 0 || size.width <= 24 || track_height <= 28 {
        return None;
    }

    let track_width = 6;
    let track_x = size.width - (RESIZE_MARGIN as u32) - track_width - 2;
    let track_y = cell_width;
    let rows = rows.max(1);
    let total_lines = scrollback_len + rows;
    let thumb_height = ((rows as f64 / total_lines as f64) * f64::from(track_height))
        .round()
        .clamp(28.0, f64::from(track_height)) as u32;
    let scrollable_track = track_height.saturating_sub(thumb_height);
    let clamped_offset = scroll_offset.min(scrollback_len);
    let fraction = 1.0 - (clamped_offset as f64 / scrollback_len as f64);
    let thumb_y = track_y + (fraction * f64::from(scrollable_track)).round() as u32;

    Some(ScrollbarRect {
        track_x,
        track_y,
        track_width,
        track_height,
        thumb_y,
        thumb_height,
    })
}

pub fn content_grid(size: PhysicalSize<u32>, cell_size: (u32, u32)) -> (usize, usize) {
    let cell_w = cell_size.0.max(1);
    let cell_h = cell_size.1.max(1);
    let total_padding = cell_w.saturating_mul(2);
    let content_width = size.width.saturating_sub(total_padding);
    let content_height = size.height.saturating_sub(total_padding);
    (
        (content_width / cell_w).max(1) as usize,
        (content_height / cell_h).max(1) as usize,
    )
}

pub fn terminal_cell(
    position: PhysicalPosition<f64>,
    cell_size: (u32, u32),
) -> Option<(usize, usize)> {
    let cell_w = cell_size.0.max(1);
    let cell_h = cell_size.1.max(1);
    let x = position.x - f64::from(cell_w);
    let y = position.y - f64::from(cell_w);
    if x < 0.0 || y < 0.0 {
        return None;
    }
    Some((
        (x / f64::from(cell_w)) as usize,
        (y / f64::from(cell_h)) as usize,
    ))
}

fn resize_direction(
    position: PhysicalPosition<f64>,
    size: PhysicalSize<u32>,
) -> Option<ResizeDirection> {
    let left = position.x < RESIZE_MARGIN;
    let right = position.x >= f64::from(size.width) - RESIZE_MARGIN;
    let top = position.y < RESIZE_MARGIN;
    let bottom = position.y >= f64::from(size.height) - RESIZE_MARGIN;

    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size() -> PhysicalSize<u32> {
        PhysicalSize::new(800, 600)
    }

    #[test]
    fn exposes_all_eight_resize_directions() {
        let chrome = WindowChrome::new(Instant::now(), false);
        let points = [
            ((0.0, 0.0), ResizeDirection::NorthWest),
            ((400.0, 0.0), ResizeDirection::North),
            ((799.0, 0.0), ResizeDirection::NorthEast),
            ((0.0, 300.0), ResizeDirection::West),
            ((799.0, 300.0), ResizeDirection::East),
            ((0.0, 599.0), ResizeDirection::SouthWest),
            ((400.0, 599.0), ResizeDirection::South),
            ((799.0, 599.0), ResizeDirection::SouthEast),
        ];

        for ((x, y), expected) in points {
            let now = Instant::now();
            let mut chrome = WindowChrome::new(now, false);
            chrome.cursor_moved(PhysicalPosition::new(x, y), size(), now);
            assert_eq!(
                chrome.hit_target(size(), 12, now, false),
                HitTarget::Resize(expected)
            );
        }

        assert_eq!(chrome.opacity(Instant::now()), 0.0);
    }

    #[test]
    fn top_padding_drags_without_blocking_the_first_terminal_row() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now, false);
        chrome.cursor_moved(PhysicalPosition::new(300.0, 10.0), size(), now);
        assert_eq!(chrome.hit_target(size(), 12, now, false), HitTarget::Drag);
        assert_eq!(chrome.hit_target(size(), 12, now, true), HitTarget::Content);

        let now = Instant::now();
        chrome.cursor_moved(PhysicalPosition::new(300.0, 12.0), size(), now);
        assert_eq!(
            chrome.hit_target(size(), 12, now, false),
            HitTarget::Content
        );
    }

    #[test]
    fn hot_corner_controls_fade_and_cannot_be_clicked_when_hidden() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now, false);
        let rect = WindowChrome::button_rects(size())[0];
        let pointer = PhysicalPosition::new(
            f64::from(rect.x + rect.width / 2),
            f64::from(rect.y + rect.height / 2),
        );
        chrome.cursor_moved(pointer, size(), now);
        assert_eq!(
            chrome.hit_target(size(), 12, now, false),
            HitTarget::Content
        );

        let visible_at = now + Duration::from_millis(FADE_MS + 1);
        assert_eq!(
            chrome.hit_target(size(), 12, visible_at, false),
            HitTarget::Button(ChromeButton::Minimize)
        );

        chrome.cursor_left(visible_at);
        assert!(chrome.opacity(visible_at + Duration::from_millis(FADE_MS + 1)) < 0.01);
        assert_eq!(
            chrome.hit_target(
                size(),
                12,
                visible_at + Duration::from_millis(FADE_MS + 1),
                false
            ),
            HitTarget::Content
        );
    }

    #[test]
    fn native_titlebar_leaves_the_terminal_content_interactive() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now, true);
        chrome.cursor_moved(PhysicalPosition::new(780.0, 1.0), size(), now);
        let after_fade = now + Duration::from_millis(FADE_MS);
        assert_eq!(chrome.opacity(after_fade), 0.0);
        assert_eq!(
            chrome.hit_target(size(), 18, after_fade, false),
            HitTarget::Content
        );
    }

    #[test]
    fn double_click_on_drag_strip_is_detected() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now, false);
        chrome.cursor_moved(PhysicalPosition::new(300.0, 10.0), size(), now);

        assert!(!chrome.drag_click_is_double(now));
        assert!(chrome.drag_click_is_double(now + Duration::from_millis(200)));
        assert!(!chrome.drag_click_is_double(now + Duration::from_millis(250)));
    }

    #[test]
    fn content_grid_uses_one_character_width_of_padding_on_every_side() {
        assert_eq!(content_grid(size(), (12, 24)), (64, 24));
        assert_eq!(content_grid(PhysicalSize::new(72, 72), (12, 24)), (4, 2));
        assert_eq!(
            terminal_cell(PhysicalPosition::new(11.0, 12.0), (12, 24)),
            None
        );
        assert_eq!(
            terminal_cell(PhysicalPosition::new(12.0, 12.0), (12, 24)),
            Some((0, 0))
        );
        assert_eq!(
            terminal_cell(PhysicalPosition::new(12.0, 11.0), (12, 24)),
            None
        );
    }

    #[test]
    fn scrollbar_geometry_avoids_resize_margin_and_roundtrips_offsets() {
        assert_eq!(scrollbar_rect(size(), 12, 24, 0, 0), None);

        let bottom = scrollbar_rect(size(), 12, 24, 200, 0).expect("scrollbar should appear");
        assert_eq!(bottom.track_y, 12);
        assert_eq!(bottom.track_y + bottom.track_height, size().height - 12);
        assert!(
            f64::from(bottom.track_x + bottom.track_width)
                <= f64::from(size().width) - RESIZE_MARGIN
        );
        assert_eq!(
            bottom.thumb_y + bottom.thumb_height,
            bottom.track_y + bottom.track_height
        );

        let top = scrollbar_rect(size(), 12, 24, 200, 200).expect("scrollbar should appear");
        assert_eq!(top.thumb_y, top.track_y);

        let top_center_y = f64::from(top.thumb_y) + f64::from(top.thumb_height) * 0.5;
        assert_eq!(top.offset_for_pointer_y(top_center_y, 200), 200);

        let bottom_center_y = f64::from(bottom.thumb_y) + f64::from(bottom.thumb_height) * 0.5;
        assert_eq!(bottom.offset_for_pointer_y(bottom_center_y, 200), 0);
    }
}
