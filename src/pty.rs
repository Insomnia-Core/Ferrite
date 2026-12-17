use std::env;
use std::io::{Read, Write};
use std::path::Path;
use std::thread;

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use winit::dpi::PhysicalSize;
use winit::event_loop::EventLoopProxy;

pub enum UserEvent {
    #[cfg(target_os = "macos")]
    Menu(crate::menu::Action),
    #[cfg(target_os = "macos")]
    SelectTab(usize),
    Output(u64, Vec<u8>),
    Exited(u64),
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
        .unwrap_or_else(|| {
            #[cfg(target_os = "macos")]
            return CommandBuilder::new_default_prog().get_shell();
            #[cfg(not(target_os = "macos"))]
            "/bin/sh".to_owned()
        })
}

impl PtySession {
    pub fn new(
        cols: u16,
        rows: u16,
        pixels: PhysicalSize<u32>,
        configured_shell: Option<&str>,
        proxy: EventLoopProxy<UserEvent>,
        id: u64,
        directory: Option<&Path>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let system = native_pty_system();
        let pair = system.openpty(pty_size(cols, rows, pixels))?;

        let shell = resolve_shell(configured_shell);
        // Finder supplies a minimal environment. Login shells load the user's PATH and profile.
        let mut command = if cfg!(target_os = "macos") && Path::new(&shell).is_absolute() {
            CommandBuilder::new_default_prog()
        } else {
            CommandBuilder::new(&shell)
        };
        if let Some(directory) = directory {
            command.cwd(directory);
        }
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "Ferrite");
        command.env("SHELL", &shell);
        #[cfg(target_os = "macos")]
        if env::current_exe().is_ok_and(|exe| {
            exe.ancestors()
                .any(|path| path.extension().is_some_and(|ext| ext == "app"))
        }) {
            // Launcher output preferences do not apply to this new interactive terminal.
            command.env_remove("NO_COLOR");
        }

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
                                .send_event(UserEvent::Output(id, buffer[..count].to_vec()))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let _ = proxy.send_event(UserEvent::Exited(id));
            })?;

        let writer = pair.master.take_writer()?;
        Ok(Self {
            master: pair.master,
            writer,
            child,
        })
    }

    pub fn working_directory(&self) -> Option<std::path::PathBuf> {
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::ffi::OsStringExt;
            let pid = i32::try_from(self.child.process_id()?).ok()?;
            let mut info = std::mem::MaybeUninit::<libc::proc_vnodepathinfo>::zeroed();
            let length = std::mem::size_of::<libc::proc_vnodepathinfo>() as i32;
            // SAFETY: The buffer matches PROC_PIDVNODEPATHINFO. A full response
            // initializes both vnode records and their fixed-size path arrays.
            let result = unsafe {
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDVNODEPATHINFO,
                    0,
                    info.as_mut_ptr().cast(),
                    length,
                )
            };
            if result != length {
                return None;
            }
            let info = unsafe { info.assume_init() };
            let path: Vec<_> = info
                .pvi_cdir
                .vip_path
                .into_iter()
                .flatten()
                .take_while(|byte| *byte != 0)
                .map(|byte| byte as u8)
                .collect();
            (!path.is_empty()).then(|| std::ffi::OsString::from_vec(path).into())
        }
        #[cfg(not(target_os = "macos"))]
        None
    }

    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        pixels: PhysicalSize<u32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.master.resize(pty_size(cols, rows, pixels))?;
        Ok(())
    }
}

fn pty_size(cols: u16, rows: u16, pixels: PhysicalSize<u32>) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: pixels.width.min(u16::MAX as u32) as u16,
        pixel_height: pixels.height.min(u16::MAX as u32) as u16,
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
