use std::process::{Command, Stdio};
use std::thread;

use winit::event_loop::EventLoopProxy;

use crate::{pty::UserEvent, settings};

const RELEASES: &str = "https://github.com/Insomnia-Core/Ferrite/releases";
#[cfg(target_os = "macos")]
const INSTALLER: &str = include_str!("../scripts/install-macos.sh");
#[cfg(not(target_os = "macos"))]
const INSTALLER: &str = include_str!("../scripts/install.sh");

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn available_version(url: &str, current: &str) -> Option<String> {
    let latest = url.strip_prefix(RELEASES)?.strip_prefix("/tag/v")?;
    (version(latest)? > version(current)?).then(|| latest.to_owned())
}

fn output(command: &mut Command) -> Option<String> {
    let result = command.output().ok()?;
    result.status.success().then_some(())?;
    Some(String::from_utf8(result.stdout).ok()?.trim().to_owned())
}

pub fn check(proxy: EventLoopProxy<UserEvent>) {
    #[cfg(target_os = "linux")]
    if option_env!("FERRITE_APT_PACKAGE").is_some() {
        return;
    }
    if !cfg!(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(
            target_os = "macos",
            any(target_arch = "aarch64", target_arch = "x86_64")
        ),
    )) {
        return;
    }
    #[cfg(target_os = "macos")]
    if macos_bundle().is_none() {
        return;
    }

    thread::spawn(move || {
        let Some(today) = output(Command::new("date").arg("+%F")) else {
            return;
        };
        if !settings::claim_update_check(&today) {
            return;
        }
        let Some(url) = output(Command::new("curl").args([
            "-qfsSIL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "12",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
            &format!("{RELEASES}/latest"),
        ])) else {
            return;
        };
        if let Some(version) = available_version(&url, env!("CARGO_PKG_VERSION")) {
            #[cfg(target_os = "macos")]
            if !macos_release_available(&version) {
                return;
            }
            let _ = proxy.send_event(UserEvent::UpdateAvailable(version));
        }
    });
}

#[cfg(target_os = "macos")]
fn macos_bundle() -> Option<std::path::PathBuf> {
    let executable = std::env::current_exe().ok()?;
    if !executable.ends_with("Contents/MacOS/Ferrite") {
        return None;
    }
    let bundle = executable.ancestors().nth(3)?;
    (bundle.extension()? == "app" && bundle.join("Contents/Info.plist").is_file())
        .then(|| bundle.to_owned())
}

#[cfg(target_os = "macos")]
fn macos_release_available(version: &str) -> bool {
    let arch = std::env::consts::ARCH;
    let checksum =
        format!("{RELEASES}/download/v{version}/Ferrite-{version}-macos-{arch}.zip.sha256");
    output(Command::new("curl").args([
        "-qfsSIL",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        "12",
        "-o",
        "/dev/null",
        &checksum,
    ]))
    .is_some()
}

pub fn install(version: String, proxy: EventLoopProxy<UserEvent>) {
    thread::spawn(move || {
        let mut installer = Command::new("sh");
        installer
            .args(["-c", INSTALLER, "ferrite-installer"])
            .arg(format!("v{version}"))
            .stdin(Stdio::null());

        #[cfg(target_os = "macos")]
        if let Some(bundle) = macos_bundle() {
            installer
                .arg(bundle)
                .env("FERRITE_MACOS_ARCH", std::env::consts::ARCH);
        } else {
            let _ = proxy.send_event(UserEvent::UpdateFinished(false));
            return;
        }

        // Update a portable AppImage in place. Source builds use the normal
        // per-user installer rather than overwriting a development binary.
        #[cfg(target_os = "linux")]
        if let (Some(appdir), Some(image), Ok(exe)) = (
            std::env::var_os("APPDIR"),
            std::env::var_os("APPIMAGE"),
            std::env::current_exe(),
        ) {
            let appdir = std::path::PathBuf::from(appdir);
            if appdir.is_absolute() && exe == appdir.join("usr/bin/ferrite") {
                installer.arg(image);
            }
        }
        let success = installer.status().is_ok_and(|status| status.success());
        let _ = proxy.send_event(UserEvent::UpdateFinished(success));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_stable_ferrite_releases_are_offered() {
        let check = |tag: &str| available_version(&format!("{RELEASES}/tag/{tag}"), "1.2.9");
        assert_eq!(check("v1.2.10").as_deref(), Some("1.2.10"));
        assert_eq!(check("v2.0.0").as_deref(), Some("2.0.0"));
        for tag in ["v1.2.9", "v1.1.99", "v2.0.0-rc.1", "v2.0", "v2.0.0/extra"] {
            assert_eq!(check(tag), None);
        }
        assert_eq!(
            available_version("https://example.com/tag/v2.0.0", "1.2.9"),
            None
        );
    }
}
