mod pty;
mod render;
mod terminal;

use std::error::Error;
use std::sync::Arc;

use pty::{PtySession, UserEvent};
use render::Renderer;
use terminal::Terminal;
use winit::dpi::{PhysicalSize, Size};
use winit::event::{ElementState, Event, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoopBuilder};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::WindowBuilder;

fn main() -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build()?;
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Termite")
            .with_inner_size(Size::Physical(PhysicalSize::new(800, 600)))
            .build(&event_loop)?,
    );

    let context = softbuffer::Context::new(window.clone())?;
    let mut surface = softbuffer::Surface::new(&context, window.clone())?;

    let mut renderer = Renderer::new();
    let cell_size = renderer.cell_size();
    let proxy = event_loop.create_proxy();
    let initial_size = window.inner_size();
    let (cols, rows) = grid_size(initial_size, cell_size);
    let mut terminal = Terminal::new(cols, rows);
    let mut session = PtySession::new(cols as u16, rows as u16, proxy)?;
    let mut modifiers = ModifiersState::empty();

    window.request_redraw();
    event_loop.run(move |event, target| {
        target.set_control_flow(ControlFlow::Wait);

        match event {
            Event::UserEvent(UserEvent::Output(bytes)) => {
                terminal.feed(&bytes);
                window.request_redraw();
            }
            Event::UserEvent(UserEvent::Exited) => target.exit(),
            Event::WindowEvent { window_id, event } if window_id == window.id() => match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(size) => {
                    if size.width > 0 && size.height > 0 {
                        let (cols, rows) = grid_size(size, cell_size);
                        terminal.resize(cols, rows);
                        if let Err(error) = session.resize(cols as u16, rows as u16, size) {
                            eprintln!("Could not resize PTY: {error}");
                        }
                        window.request_redraw();
                    }
                }
                WindowEvent::ModifiersChanged(new_modifiers) => {
                    modifiers = new_modifiers.state();
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    if let Some(bytes) =
                        key_bytes(&event.logical_key, event.text.as_deref(), modifiers)
                    {
                        if let Err(error) = session.write(&bytes) {
                            eprintln!("Could not write to PTY: {error}");
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    if let Err(error) = renderer.draw(&mut surface, &terminal, window.inner_size())
                    {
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

fn grid_size(size: PhysicalSize<u32>, cell_size: (u32, u32)) -> (usize, usize) {
    (
        (size.width / cell_size.0).max(1) as usize,
        (size.height / cell_size.1).max(1) as usize,
    )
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
}
