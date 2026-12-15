mod pty;
mod render;
mod settings;
mod surface;
mod terminal;
mod window_chrome;

use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pty::{PtySession, UserEvent};
use render::Renderer;
use settings::{discover_fonts, Settings};
use surface::WindowSurface;
use terminal::Terminal;
use window_chrome::{
    content_grid, terminal_cell, ChromeButton, HitTarget, WindowChrome, TRANSPARENT,
};
use winit::dpi::{PhysicalPosition, PhysicalSize, Size};
use winit::event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoopBuilder};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Fullscreen, WindowBuilder};

fn main() -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build()?;
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Termite")
            .with_decorations(false)
            .with_transparent(TRANSPARENT)
            .with_inner_size(Size::Physical(PhysicalSize::new(800, 600)))
            .build(&event_loop)?,
    );

    let mut surface = WindowSurface::new(window.clone())?;

    let fonts = discover_fonts();
    let settings = Settings::load(&fonts);
    let mut renderer = Renderer::new();
    renderer.apply_font_settings(&settings, &fonts);

    let mut chrome = WindowChrome::new(Instant::now());
    let proxy = event_loop.create_proxy();
    let initial_size = window.inner_size();
    let (cols, rows) = content_grid(initial_size, renderer.cell_size());
    let mut terminal = Terminal::new(cols, rows);
    let mut session = PtySession::new(cols as u16, rows as u16, proxy)?;
    let mut modifiers = ModifiersState::empty();
    let mut mouse_buttons = MouseButtons::default();

    window.request_redraw();
    event_loop.run(move |event, target| {
        let now = Instant::now();
        if chrome.is_animating(now) {
            target.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(16)));
            window.request_redraw();
        } else {
            target.set_control_flow(ControlFlow::Wait);
        }

        match event {
            Event::UserEvent(UserEvent::Output(bytes)) => {
                terminal.feed(&bytes);
                if chrome.pointer().is_some() {
                    window.set_cursor_icon(chrome.cursor_icon(
                        window.inner_size(),
                        Instant::now(),
                        terminal.mouse_modes().enabled(),
                    ));
                }
                window.request_redraw();
            }
            Event::UserEvent(UserEvent::Exited) => target.exit(),
            Event::WindowEvent { window_id, event } if window_id == window.id() => match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(size) => {
                    if size.width > 0 && size.height > 0 {
                        let (cols, rows) = content_grid(size, renderer.cell_size());
                        terminal.resize(cols, rows);
                        if let Err(error) = session.resize(cols as u16, rows as u16, size) {
                            eprintln!("Could not resize PTY: {error}");
                        }
                        window.request_redraw();
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    chrome.update_manual_resize(position, &window);
                    let size = window.inner_size();
                    let now = Instant::now();
                    chrome.cursor_moved(position, size, now);
                    window.set_cursor_icon(chrome.cursor_icon(
                        size,
                        now,
                        terminal.mouse_modes().enabled(),
                    ));
                    window.request_redraw();

                    let modes = terminal.mouse_modes();
                    if chrome.hit_target(size, now, modes.enabled()) == HitTarget::Content
                        && modes.reports_motion(mouse_buttons.any())
                    {
                        if let Some(bytes) = mouse_report(
                            &terminal,
                            modes,
                            MouseReport {
                                button_code: mouse_buttons.motion_code(),
                                released: false,
                                motion: true,
                            },
                            position,
                            renderer.cell_size(),
                            modifiers,
                        ) {
                            let _ = session.write(&bytes);
                        }
                    }
                }
                WindowEvent::CursorLeft { .. } => {
                    chrome.cursor_left(Instant::now());
                    window.set_cursor_icon(winit::window::CursorIcon::Default);
                    window.request_redraw();
                }
                WindowEvent::ModifiersChanged(new_modifiers) => {
                    modifiers = new_modifiers.state();
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    let now = Instant::now();
                    let size = window.inner_size();
                    let modes = terminal.mouse_modes();
                    let target_hit = chrome.hit_target(size, now, modes.enabled());

                    if button == MouseButton::Left && state == ElementState::Pressed {
                        match target_hit {
                            HitTarget::Resize(direction) => {
                                if let Err(error) = window.drag_resize_window(direction) {
                                    if !chrome.begin_manual_resize(direction, &window) {
                                        eprintln!("Could not start window resize: {error}");
                                    }
                                }
                                return;
                            }
                            HitTarget::Button(ChromeButton::Minimize) => {
                                window.set_minimized(true);
                                return;
                            }
                            HitTarget::Button(ChromeButton::Maximize) => {
                                window.set_maximized(!window.is_maximized());
                                return;
                            }
                            HitTarget::Button(ChromeButton::Close) => {
                                target.exit();
                                return;
                            }
                            HitTarget::Drag => {
                                if chrome.drag_click_is_double(now) {
                                    window.set_maximized(!window.is_maximized());
                                } else if let Err(error) = window.drag_window() {
                                    eprintln!("Could not move window: {error}");
                                }
                                return;
                            }
                            HitTarget::Content => {}
                        }
                    }

                    if target_hit == HitTarget::Content {
                        if let Some(code) = mouse_button_code(button) {
                            mouse_buttons.update(button, state);
                            if let Some(position) = chrome.pointer() {
                                if let Some(bytes) = mouse_report(
                                    &terminal,
                                    modes,
                                    MouseReport {
                                        button_code: code,
                                        released: state == ElementState::Released,
                                        motion: false,
                                    },
                                    position,
                                    renderer.cell_size(),
                                    modifiers,
                                ) {
                                    let _ = session.write(&bytes);
                                }
                            }
                        }
                    }
                    if button == MouseButton::Left && state == ElementState::Released {
                        chrome.end_manual_resize();
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let modes = terminal.mouse_modes();
                    if modes.enabled() {
                        if let Some(position) = chrome.pointer() {
                            let code = match delta {
                                MouseScrollDelta::LineDelta(_, y) if y > 0.0 => Some(64),
                                MouseScrollDelta::LineDelta(_, y) if y < 0.0 => Some(65),
                                MouseScrollDelta::PixelDelta(position) if position.y > 0.0 => {
                                    Some(64)
                                }
                                MouseScrollDelta::PixelDelta(position) if position.y < 0.0 => {
                                    Some(65)
                                }
                                _ => None,
                            };
                            if let Some(code) = code {
                                if let Some(bytes) = mouse_report(
                                    &terminal,
                                    modes,
                                    MouseReport {
                                        button_code: code,
                                        released: false,
                                        motion: false,
                                    },
                                    position,
                                    renderer.cell_size(),
                                    modifiers,
                                ) {
                                    let _ = session.write(&bytes);
                                }
                            }
                        }
                    }
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    if is_fullscreen_shortcut(&event.logical_key, modifiers) {
                        if window.fullscreen().is_some() {
                            window.set_fullscreen(None);
                        } else {
                            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                        }
                    } else if let Some(bytes) =
                        key_bytes(&event.logical_key, event.text.as_deref(), modifiers)
                    {
                        if let Err(error) = session.write(&bytes) {
                            eprintln!("Could not write to PTY: {error}");
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    let corner_radius = if window.is_maximized() || window.fullscreen().is_some() {
                        0
                    } else {
                        settings.corner_radius
                    };
                    if let Err(error) = renderer.draw(
                        &mut surface,
                        &terminal,
                        window.inner_size(),
                        &chrome,
                        Instant::now(),
                        window.is_maximized(),
                        corner_radius,
                        settings.theme(),
                    ) {
                        eprintln!("Could not render terminal: {error}");
                        target.exit();
                    }
                }
                _ => {}
            },
            _ => {}
        }
    })?;

    Ok(())
}

fn is_fullscreen_shortcut(key: &Key, modifiers: ModifiersState) -> bool {
    modifiers.super_key()
        && modifiers.shift_key()
        && !modifiers.control_key()
        && !modifiers.alt_key()
        && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("f"))
}

fn key_bytes(key: &Key, text: Option<&str>, modifiers: ModifiersState) -> Option<Vec<u8>> {
    let named = match key {
        Key::Named(NamedKey::Enter) => Some(b"\r".as_slice()),
        Key::Named(NamedKey::Backspace) => Some(b"\x7f".as_slice()),
        Key::Named(NamedKey::Tab) => Some(b"\t".as_slice()),
        Key::Named(NamedKey::Escape) => Some(b"\x1b".as_slice()),
        Key::Named(NamedKey::ArrowUp) => Some(b"\x1b[A".as_slice()),
        Key::Named(NamedKey::ArrowDown) => Some(b"\x1b[B".as_slice()),
        Key::Named(NamedKey::ArrowRight) => Some(b"\x1b[C".as_slice()),
        Key::Named(NamedKey::ArrowLeft) => Some(b"\x1b[D".as_slice()),
        Key::Named(NamedKey::Home) => Some(b"\x1b[H".as_slice()),
        Key::Named(NamedKey::End) => Some(b"\x1b[F".as_slice()),
        Key::Named(NamedKey::Insert) => Some(b"\x1b[2~".as_slice()),
        Key::Named(NamedKey::Delete) => Some(b"\x1b[3~".as_slice()),
        Key::Named(NamedKey::PageUp) => Some(b"\x1b[5~".as_slice()),
        Key::Named(NamedKey::PageDown) => Some(b"\x1b[6~".as_slice()),
        _ => None,
    };
    if let Some(bytes) = named {
        return Some(bytes.to_vec());
    }

    if modifiers.control_key() {
        if let Key::Character(value) = key {
            let character = value.chars().next()?;
            let control = match character.to_ascii_lowercase() {
                'a'..='z' => (character.to_ascii_lowercase() as u8) - b'a' + 1,
                '[' => 0x1b,
                '\\' => 0x1c,
                ']' => 0x1d,
                '^' => 0x1e,
                '_' => 0x1f,
                '?' => 0x7f,
                _ => return None,
            };
            return Some(vec![control]);
        }
    }

    text.filter(|value| !value.is_empty())
        .map(|value| value.as_bytes().to_vec())
}

#[derive(Default)]
struct MouseButtons {
    left: bool,
    middle: bool,
    right: bool,
    last_code: u16,
}

impl MouseButtons {
    fn update(&mut self, button: MouseButton, state: ElementState) {
        let pressed = state == ElementState::Pressed;
        match button {
            MouseButton::Left => {
                self.left = pressed;
                self.last_code = 0;
            }
            MouseButton::Middle => {
                self.middle = pressed;
                self.last_code = 1;
            }
            MouseButton::Right => {
                self.right = pressed;
                self.last_code = 2;
            }
            _ => {}
        }
    }

    fn any(&self) -> bool {
        self.left || self.middle || self.right
    }

    fn motion_code(&self) -> u16 {
        if self.any() {
            self.last_code
        } else {
            3
        }
    }
}

fn mouse_button_code(button: MouseButton) -> Option<u16> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Back => Some(8),
        MouseButton::Forward => Some(9),
        MouseButton::Other(index) => Some(2 + index),
    }
}

#[derive(Clone, Copy)]
struct MouseReport {
    button_code: u16,
    released: bool,
    motion: bool,
}

fn mouse_report(
    terminal: &Terminal,
    modes: terminal::MouseModes,
    report: MouseReport,
    position: PhysicalPosition<f64>,
    cell_size: (u32, u32),
    modifiers: ModifiersState,
) -> Option<Vec<u8>> {
    if !modes.enabled() {
        return None;
    }
    let (x, y) = terminal_cell(position, cell_size)?;
    if x >= terminal.cols() || y >= terminal.rows() {
        return None;
    }
    let x = x.saturating_add(1).min(u16::MAX as usize) as u16;
    let y = y.saturating_add(1).min(u16::MAX as usize) as u16;
    let modifier_bits = u16::from(modifiers.shift_key()) * 4
        + u16::from(modifiers.alt_key()) * 8
        + u16::from(modifiers.control_key()) * 16;
    let button = if report.released {
        3
    } else {
        report.button_code + u16::from(report.motion) * 32
    } + modifier_bits;

    if modes.sgr_encoding {
        let final_char = if report.released { 'm' } else { 'M' };
        Some(format!("\x1b[<{button};{x};{y}{final_char}").into_bytes())
    } else {
        Some(vec![
            0x1b,
            b'[',
            b'M',
            button.saturating_add(32).min(255) as u8,
            x.saturating_add(32).min(255) as u8,
            y.saturating_add(32).min(255) as u8,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_printable_and_control_keys() {
        assert_eq!(
            key_bytes(
                &Key::Character("a".into()),
                Some("a"),
                ModifiersState::empty()
            ),
            Some(b"a".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Character("c".into()),
                Some("c"),
                ModifiersState::CONTROL
            ),
            Some(vec![3])
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowLeft),
                None,
                ModifiersState::empty()
            ),
            Some(b"\x1b[D".to_vec())
        );
    }

    #[test]
    fn fullscreen_shortcut_does_not_capture_control_shortcuts() {
        assert!(is_fullscreen_shortcut(
            &Key::Character("F".into()),
            ModifiersState::SUPER | ModifiersState::SHIFT
        ));
        assert!(!is_fullscreen_shortcut(
            &Key::Character("f".into()),
            ModifiersState::CONTROL | ModifiersState::SHIFT
        ));
    }

    #[test]
    fn mouse_reporting_uses_terminal_cells_and_sgr_release_codes() {
        let modes = terminal::MouseModes {
            button_press: true,
            sgr_encoding: true,
            ..Default::default()
        };
        let terminal = Terminal::new(10, 4);
        let position = PhysicalPosition::new(6.0, f64::from(window_chrome::CONTENT_TOP));

        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: false,
                    motion: false,
                },
                position,
                (12, 24),
                ModifiersState::empty()
            ),
            Some(b"\x1b[<0;1;1M".to_vec())
        );
        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: true,
                    motion: false,
                },
                position,
                (12, 24),
                ModifiersState::empty()
            ),
            Some(b"\x1b[<3;1;1m".to_vec())
        );
        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: false,
                    motion: false,
                },
                PhysicalPosition::new(6.0, 35.0),
                (12, 24),
                ModifiersState::empty()
            ),
            None
        );
    }
}
