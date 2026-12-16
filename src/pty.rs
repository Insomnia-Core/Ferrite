use std::env;
use std::io::{Read, Write};
use std::path::Path;
use std::thread;

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use winit::event_loop::EventLoopProxy;

pub enum UserEvent {
    Output(Vec<u8>),
    Exited,
    UpdateAvailable(String),
    UpdateFinished(bool),
}

pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

pub fn resolve_shell(configured_shell: Option<&str>) -> String {
    if let Some(trimmed) = configured_shell.map(str::trim).filter(|s| !s.is_empty()) {
        if !trimmed.contains(['/', '\\']) || Path::new(trimmed).is_file() {
            return trimmed.to_owned();
        }
        eprintln!("Configured default_shell '{trimmed}' not found, falling back to $SHELL");
    }
    env::var("SHELL")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

impl PtySession {
    pub fn new(
        cols: u16,
        rows: u16,
        configured_shell: Option<&str>,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let system = native_pty_system();
        let pair = system.openpty(PtySize {
            rows,
            cols,
            pixel_width: cols.saturating_mul(8),
            pixel_height: rows.saturating_mul(8),
        })?;

        let shell = resolve_shell(configured_shell);
        let mut command = CommandBuilder::new(&shell);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("SHELL", &shell);

        let child = pair.slave.spawn_command(command)?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader()?;
        thread::Builder::new()
            .name("ferrite-pty-reader".to_owned())
            .spawn(move || {
                let mut buffer = [0_u8; 8192];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(count) => {
                            if proxy
                                .send_event(UserEvent::Output(buffer[..count].to_vec()))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let _ = proxy.send_event(UserEvent::Exited);
            })?;

        let writer = pair.master.take_writer()?;
        Ok(Self {
            master: pair.master,
            writer,
            child,
        })
    }

    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        pixels: winit::dpi::PhysicalSize<u32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: pixels.width.min(u16::MAX as u32) as u16,
            pixel_height: pixels.height.min(u16::MAX as u32) as u16,
        })?;
        Ok(())
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_shell_uses_existing_configured_shell_and_falls_back_cleanly() {
        let fallback = resolve_shell(None);
        assert!(!fallback.is_empty());
        assert_eq!(resolve_shell(Some("   ")), fallback);
        assert_eq!(resolve_shell(Some("/definitely/missing/shell")), fallback);
        assert_eq!(resolve_shell(Some("zsh")), "zsh");

        #[cfg(unix)]
        assert_eq!(resolve_shell(Some("/bin/sh")), "/bin/sh");
    }
}
