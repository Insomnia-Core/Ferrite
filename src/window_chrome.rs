use std::time::{Duration, Instant};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{CursorIcon, ResizeDirection, Window};

pub const RESIZE_MARGIN: f64 = 6.0;
pub const DRAG_STRIP_H: f64 = 30.0;
pub const HOT_W: f64 = 150.0;
pub const HOT_H: f64 = 38.0;
pub const ROUNDED_CORNERS: bool = true;
// Corner radius for the transparent window frame and transient controls.
pub const CORNER_RADIUS: u32 = 12;
pub const FADE_MS: u64 = 150;
// Window transparency enables alpha-masked rounded corners on Wayland/X11.
pub const TRANSPARENT: bool = true;
pub const CONTENT_PADDING: u32 = 6;
pub const CONTENT_TOP: u32 = DRAG_STRIP_H as u32 + CONTENT_PADDING;

pub const fn content_top(padding: u32) -> u32 {
    DRAG_STRIP_H as u32 + padding
}

const BUTTON_WIDTH: u32 = 42;
const BUTTON_HEIGHT: u32 = 26;
const BUTTON_GAP: u32 = 2;
const BUTTON_RIGHT_INSET: u32 = 10;
const DOUBLE_CLICK_MS: u64 = 450;
const DOUBLE_CLICK_DISTANCE: f64 = 5.0;
#[cfg(target_os = "macos")]
const MANUAL_RESIZE_MIN_WIDTH: u32 = 240;
#[cfg(target_os = "macos")]
const MANUAL_RESIZE_MIN_HEIGHT: u32 = 140;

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

#[cfg(target_os = "macos")]
struct ManualResize {
    direction: ResizeDirection,
    start_pointer: PhysicalPosition<f64>,
    start_position: PhysicalPosition<i32>,
    start_size: PhysicalSize<u32>,
}

pub struct WindowChrome {
    pointer: Option<PhysicalPosition<f64>>,
    fade: Fade,
    last_drag_click: Option<(Instant, PhysicalPosition<f64>)>,
    #[cfg(target_os = "macos")]
    manual_resize: Option<ManualResize>,
}

impl WindowChrome {
    pub fn new(now: Instant) -> Self {
        Self {
            pointer: None,
            fade: Fade::new(now),
            last_drag_click: None,
            #[cfg(target_os = "macos")]
            manual_resize: None,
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
            if in_hot_corner(position, size) {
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
        now: Instant,
        mouse_reporting: bool,
    ) -> HitTarget {
        let Some(position) = self.pointer else {
            return HitTarget::Content;
        };

        if let Some(direction) = resize_direction(position, size) {
            return HitTarget::Resize(direction);
        }
        if self.opacity(now) > 0.12 {
            if let Some(rect) = button_rects(size)
                .into_iter()
                .find(|rect| rect.contains(position))
            {
                return HitTarget::Button(rect.button);
            }
        }
        if !mouse_reporting && in_drag_strip(position, size) {
            return HitTarget::Drag;
        }
        HitTarget::Content
    }

    pub fn cursor_icon(
        &self,
        size: PhysicalSize<u32>,
        now: Instant,
        mouse_reporting: bool,
    ) -> CursorIcon {
        match self.hit_target(size, now, mouse_reporting) {
            HitTarget::Resize(direction) => direction.into(),
            HitTarget::Button(_) => CursorIcon::Pointer,
            HitTarget::Drag => CursorIcon::Move,
            HitTarget::Content => CursorIcon::Default,
        }
    }

    pub fn button_rects(size: PhysicalSize<u32>) -> [ButtonRect; 3] {
        button_rects(size)
    }

    pub fn hovered_button(&self, size: PhysicalSize<u32>, now: Instant) -> Option<ChromeButton> {
        if self.opacity(now) <= 0.12 {
            return None;
        }
        let position = self.pointer?;
        button_rects(size)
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

    #[cfg(target_os = "macos")]
    pub fn begin_manual_resize(&mut self, direction: ResizeDirection, window: &Window) -> bool {
        let Some(cursor) = self.pointer else {
            return false;
        };
        let Ok(position) = window.outer_position() else {
            return false;
        };
        let size = window.inner_size();
        self.manual_resize = Some(ManualResize {
            direction,
            start_pointer: PhysicalPosition::new(
                f64::from(position.x) + cursor.x,
                f64::from(position.y) + cursor.y,
            ),
            start_position: position,
            start_size: size,
        });
        true
    }

    #[cfg(not(target_os = "macos"))]
    pub fn begin_manual_resize(&mut self, _direction: ResizeDirection, _window: &Window) -> bool {
        false
    }

    #[cfg(target_os = "macos")]
    pub fn update_manual_resize(&self, local_cursor: PhysicalPosition<f64>, window: &Window) {
        let Some(resize) = &self.manual_resize else {
            return;
        };
        let Ok(current_position) = window.outer_position() else {
            return;
        };
        let pointer_x = f64::from(current_position.x) + local_cursor.x;
        let pointer_y = f64::from(current_position.y) + local_cursor.y;
        let delta_x = (pointer_x - resize.start_pointer.x).round() as i32;
        let delta_y = (pointer_y - resize.start_pointer.y).round() as i32;
        let mut x = resize.start_position.x;
        let mut y = resize.start_position.y;
        let mut width = resize.start_size.width as i32;
        let mut height = resize.start_size.height as i32;

        if matches!(
            resize.direction,
            ResizeDirection::West | ResizeDirection::NorthWest | ResizeDirection::SouthWest
        ) {
            width = (width - delta_x).max(MANUAL_RESIZE_MIN_WIDTH as i32);
            x = resize.start_position.x + resize.start_size.width as i32 - width;
        } else if matches!(
            resize.direction,
            ResizeDirection::East | ResizeDirection::NorthEast | ResizeDirection::SouthEast
        ) {
            width = (width + delta_x).max(MANUAL_RESIZE_MIN_WIDTH as i32);
        }

        if matches!(
            resize.direction,
            ResizeDirection::North | ResizeDirection::NorthWest | ResizeDirection::NorthEast
        ) {
            height = (height - delta_y).max(MANUAL_RESIZE_MIN_HEIGHT as i32);
            y = resize.start_position.y + resize.start_size.height as i32 - height;
        } else if matches!(
            resize.direction,
            ResizeDirection::South | ResizeDirection::SouthWest | ResizeDirection::SouthEast
        ) {
            height = (height + delta_y).max(MANUAL_RESIZE_MIN_HEIGHT as i32);
        }

        window.set_outer_position(PhysicalPosition::new(x, y));
        let _ = window.request_inner_size(PhysicalSize::new(width as u32, height as u32));
    }

    #[cfg(not(target_os = "macos"))]
    pub fn update_manual_resize(&self, _local_cursor: PhysicalPosition<f64>, _window: &Window) {}

    #[cfg(target_os = "macos")]
    pub fn end_manual_resize(&mut self) {
        self.manual_resize = None;
    }

    #[cfg(not(target_os = "macos"))]
    pub fn end_manual_resize(&mut self) {}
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
    rows: usize,
    scrollback_len: usize,
    scroll_offset: usize,
    padding: u32,
) -> Option<ScrollbarRect> {
    let top = content_top(padding);
    if scrollback_len == 0
        || size.width <= 24
        || size.height <= top.saturating_add(padding).saturating_add(28)
    {
        return None;
    }

    let track_width = 6;
    let track_x = size.width - (RESIZE_MARGIN as u32) - track_width - 2;
    let track_y = top;
    let track_height = size.height - top - padding;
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

pub fn content_grid(
    size: PhysicalSize<u32>,
    cell_size: (u32, u32),
    padding: u32,
) -> (usize, usize) {
    let content_width = size.width.saturating_sub(padding.saturating_mul(2));
    let content_height = size
        .height
        .saturating_sub(content_top(padding).saturating_add(padding));
    (
        (content_width / cell_size.0.max(1)).max(1) as usize,
        (content_height / cell_size.1.max(1)).max(1) as usize,
    )
}

pub fn terminal_cell(
    position: PhysicalPosition<f64>,
    cell_size: (u32, u32),
    padding: u32,
) -> Option<(usize, usize)> {
    let x = position.x - f64::from(padding);
    let y = position.y - f64::from(content_top(padding));
    if x < 0.0 || y < 0.0 {
        return None;
    }
    Some((
        (x / f64::from(cell_size.0.max(1))) as usize,
        (y / f64::from(cell_size.1.max(1))) as usize,
    ))
}

fn in_hot_corner(position: PhysicalPosition<f64>, size: PhysicalSize<u32>) -> bool {
    position.x >= f64::from(size.width) - HOT_W
        && position.x < f64::from(size.width) - RESIZE_MARGIN
        && position.y >= RESIZE_MARGIN
        && position.y <= HOT_H
}

fn in_drag_strip(position: PhysicalPosition<f64>, size: PhysicalSize<u32>) -> bool {
    position.x >= RESIZE_MARGIN
        && position.x < f64::from(size.width) - HOT_W
        && position.y >= RESIZE_MARGIN
        && position.y <= DRAG_STRIP_H
}

fn button_rects(size: PhysicalSize<u32>) -> [ButtonRect; 3] {
    let total_width = BUTTON_WIDTH * 3 + BUTTON_GAP * 2;
    let start_x = size.width.saturating_sub(total_width + BUTTON_RIGHT_INSET);
    let y = ((HOT_H as u32).saturating_sub(BUTTON_HEIGHT)) / 2;
    [
        ButtonRect {
            button: ChromeButton::Minimize,
            x: start_x,
            y,
            width: BUTTON_WIDTH,
            height: BUTTON_HEIGHT,
        },
        ButtonRect {
            button: ChromeButton::Maximize,
            x: start_x + BUTTON_WIDTH + BUTTON_GAP,
            y,
            width: BUTTON_WIDTH,
            height: BUTTON_HEIGHT,
        },
        ButtonRect {
            button: ChromeButton::Close,
            x: start_x + (BUTTON_WIDTH + BUTTON_GAP) * 2,
            y,
            width: BUTTON_WIDTH,
            height: BUTTON_HEIGHT,
        },
    ]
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
        let chrome = WindowChrome::new(Instant::now());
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
            let mut chrome = WindowChrome::new(now);
            chrome.cursor_moved(PhysicalPosition::new(x, y), size(), now);
            assert_eq!(
                chrome.hit_target(size(), now, false),
                HitTarget::Resize(expected)
            );
        }

        assert_eq!(chrome.opacity(Instant::now()), 0.0);
    }

    #[test]
    fn reserves_the_top_strip_and_hot_corner_away_from_terminal_cells() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now);
        chrome.cursor_moved(PhysicalPosition::new(300.0, 20.0), size(), now);
        assert_eq!(chrome.hit_target(size(), now, false), HitTarget::Drag);
        assert_eq!(chrome.hit_target(size(), now, true), HitTarget::Content);

        let now = Instant::now();
        chrome.cursor_moved(PhysicalPosition::new(100.0, 50.0), size(), now);
        assert_eq!(chrome.hit_target(size(), now, false), HitTarget::Content);
        assert_eq!(
            terminal_cell(
                PhysicalPosition::new(6.0, CONTENT_TOP as f64),
                (12, 24),
                CONTENT_PADDING
            ),
            Some((0, 0))
        );
    }

    #[test]
    fn hot_corner_controls_fade_and_cannot_be_clicked_when_hidden() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now);
        let rect = WindowChrome::button_rects(size())[0];
        let pointer = PhysicalPosition::new(
            f64::from(rect.x + rect.width / 2),
            f64::from(rect.y + rect.height / 2),
        );
        chrome.cursor_moved(pointer, size(), now);
        assert_eq!(chrome.hit_target(size(), now, false), HitTarget::Content);

        let visible_at = now + Duration::from_millis(FADE_MS + 1);
        assert_eq!(
            chrome.hit_target(size(), visible_at, false),
            HitTarget::Button(ChromeButton::Minimize)
        );

        chrome.cursor_left(visible_at);
        assert!(chrome.opacity(visible_at + Duration::from_millis(FADE_MS + 1)) < 0.01);
        assert_eq!(
            chrome.hit_target(
                size(),
                visible_at + Duration::from_millis(FADE_MS + 1),
                false
            ),
            HitTarget::Content
        );
    }

    #[test]
    fn double_click_on_drag_strip_is_detected() {
        let now = Instant::now();
        let mut chrome = WindowChrome::new(now);
        chrome.cursor_moved(PhysicalPosition::new(300.0, 20.0), size(), now);

        assert!(!chrome.drag_click_is_double(now));
        assert!(chrome.drag_click_is_double(now + Duration::from_millis(200)));
        assert!(!chrome.drag_click_is_double(now + Duration::from_millis(250)));
    }

    #[test]
    fn content_grid_keeps_a_six_pixel_inset_and_drag_strip() {
        assert_eq!(content_grid(size(), (12, 24), CONTENT_PADDING), (65, 23));
        assert_eq!(
            terminal_cell(
                PhysicalPosition::new(6.0, f64::from(CONTENT_TOP)),
                (12, 24),
                CONTENT_PADDING
            ),
            Some((0, 0))
        );
        assert_eq!(
            terminal_cell(PhysicalPosition::new(6.0, 35.0), (12, 24), CONTENT_PADDING),
            None
        );
    }

    #[test]
    fn custom_padding_shifts_grid_terminal_cells_and_scrollbar() {
        let padding = 16_u32;
        assert_eq!(content_top(padding), 46);
        assert_eq!(content_grid(size(), (12, 24), padding), (64, 22));
        assert_eq!(
            terminal_cell(PhysicalPosition::new(15.0, 46.0), (12, 24), padding),
            None
        );
        assert_eq!(
            terminal_cell(PhysicalPosition::new(16.0, 46.0), (12, 24), padding),
            Some((0, 0))
        );

        let sb = scrollbar_rect(size(), 22, 200, 0, padding).expect("scrollbar should appear");
        assert_eq!(sb.track_y, 46);
        assert_eq!(sb.track_height, size().height - 46 - 16);
    }

    #[test]
    fn scrollbar_geometry_avoids_resize_margin_and_roundtrips_offsets() {
        assert_eq!(scrollbar_rect(size(), 23, 0, 0, CONTENT_PADDING), None);

        let bottom =
            scrollbar_rect(size(), 23, 200, 0, CONTENT_PADDING).expect("scrollbar should appear");
        assert!(
            f64::from(bottom.track_x + bottom.track_width)
                <= f64::from(size().width) - RESIZE_MARGIN
        );
        assert_eq!(
            bottom.thumb_y + bottom.thumb_height,
            bottom.track_y + bottom.track_height
        );

        let top =
            scrollbar_rect(size(), 23, 200, 200, CONTENT_PADDING).expect("scrollbar should appear");
        assert_eq!(top.thumb_y, top.track_y);

        let top_center_y = f64::from(top.thumb_y) + f64::from(top.thumb_height) * 0.5;
        assert_eq!(top.offset_for_pointer_y(top_center_y, 200), 200);

        let bottom_center_y = f64::from(bottom.thumb_y) + f64::from(bottom.thumb_height) * 0.5;
        assert_eq!(bottom.offset_for_pointer_y(bottom_center_y, 200), 0);
    }
}
