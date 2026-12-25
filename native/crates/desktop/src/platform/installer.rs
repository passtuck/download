use passtuck_api::updates::Release;
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Off,
    Link,
    Install,
}

pub fn mode() -> Mode {
    if cfg!(feature = "bench") {
        return if std::env::var_os("PASSTUCK_UPDATE_FEED").is_some() { Mode::Install } else { Mode::Off };
    }
    if std::env::var_os("PASSTUCK_DISABLE_UPDATES").is_some() {
        return Mode::Off;
    }
    std::env::current_exe().map_or(Mode::Off, |program| system::mode(&program))
}

pub fn start(release: &Release, file: &Path, restart: bool) -> bool {
    let Some(held) = release.verified(file) else { return false };
    let started = system::start(file, restart);
    drop(held);
    started.is_ok()
}

#[cfg(windows)]
mod system {
    use super::Mode;
    use std::path::Path;
    use std::process::Command;

    pub fn mode(program: &Path) -> Mode {
        if program.with_file_name("Uninstall Passtuck.exe").is_file() {
            Mode::Install
        } else {
            Mode::Off
        }
    }

    pub fn start(file: &Path, restart: bool) -> std::io::Result<()> {
        let mut command = Command::new(file);
        command.args(["--updated", "/S"]);
        if restart {
            command.arg("--force-run");
        }
        command.spawn().map(|_| ())
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::Mode;
    use std::path::Path;

    pub fn mode(program: &Path) -> Mode {
        if program.to_string_lossy().contains(".app/Contents/MacOS/") {
            Mode::Link
        } else {
            Mode::Off
        }
    }

    pub fn start(_: &Path, _: bool) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use super::Mode;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn image() -> Option<PathBuf> {
        std::env::var_os("APPIMAGE").map(PathBuf::from)
    }

    pub fn mode(program: &Path) -> Mode {
        if !cfg!(target_arch = "x86_64") {
            Mode::Off
        } else if image().is_some() {
            Mode::Install
        } else if program.starts_with("/usr") || program.starts_with("/opt") {
            Mode::Link
        } else {
            Mode::Off
        }
    }

    pub fn start(file: &Path, restart: bool) -> std::io::Result<()> {
        let image = image().ok_or(std::io::ErrorKind::NotFound)?;
        let fresh = image.with_extension("new");
        fs::copy(file, &fresh)?;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o755))?;
        fs::rename(&fresh, &image)?;
        if restart {
            Command::new(&image).spawn()?;
        }
        Ok(())
    }
}
