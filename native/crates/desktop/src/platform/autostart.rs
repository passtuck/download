pub const HIDDEN: &str = "--hidden";

pub fn launched_hidden() -> bool {
    std::env::args().any(|a| a == HIDDEN)
}

pub fn enabled() -> bool {
    system::command().is_some()
}

pub fn set(on: bool) {
    let Ok(program) = std::env::current_exe() else { return };
    let program = std::env::var_os("APPIMAGE").map_or(program, Into::into);
    if let Some(program) = program.to_str() {
        system::write(on.then_some(program));
    }
}

#[cfg(windows)]
mod system {
    use super::HIDDEN;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = if cfg!(feature = "bench") { "Passtuck Bench" } else { "com.passtuck.desktop" };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn switched_off() -> bool {
        let mut data = [0u8; 12];
        let mut size = data.len() as u32;
        let (key, name) = (wide(APPROVED), wide(NAME));
        let data_at = data.as_mut_ptr().cast();
        let found =
            unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_BINARY, null_mut(), data_at, &mut size) };
        found == 0 && data[0] & 1 == 1
    }

    pub fn command() -> Option<String> {
        let mut data = [0u16; 1024];
        let mut size = std::mem::size_of_val(&data) as u32;
        let (key, name) = (wide(RUN), wide(NAME));
        let data_at = data.as_mut_ptr().cast();
        let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), data_at, &mut size) };
        if found != 0 || switched_off() {
            return None;
        }
        Some(String::from_utf16_lossy(&data[..(size as usize / 2).saturating_sub(1)]))
    }

    pub fn write(program: Option<&str>) {
        let (run, approved, name) = (wide(RUN), wide(APPROVED), wide(NAME));
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, approved.as_ptr(), name.as_ptr());
            match program {
                Some(program) => {
                    let line = wide(&format!("\"{program}\" {HIDDEN}"));
                    let size = line.len() as u32 * 2;
                    RegSetKeyValueW(HKEY_CURRENT_USER, run.as_ptr(), name.as_ptr(), REG_SZ, line.as_ptr().cast(), size);
                }
                None => {
                    RegDeleteKeyValueW(HKEY_CURRENT_USER, run.as_ptr(), name.as_ptr());
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::HIDDEN;
    use std::fs;
    use std::path::PathBuf;

    fn file() -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if cfg!(target_os = "macos") {
            return Some(home?.join("Library/LaunchAgents/com.passtuck.desktop.plist"));
        }
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".config")))?;
        Some(base.join("autostart/passtuck.desktop"))
    }

    fn contents(program: &str) -> String {
        if cfg!(target_os = "macos") {
            let program = program.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            return format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>com.passtuck.desktop</string><key>ProgramArguments</key><array><string>{program}</string><string>{HIDDEN}</string></array><key>RunAtLoad</key><true/></dict></plist>\n"
            );
        }
        let mut quoted = String::new();
        for c in program.chars() {
            match c {
                '\\' => quoted += r"\\\\",
                '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
                '%' => quoted += "%%",
                _ => quoted.push(c),
            }
        }
        format!("[Desktop Entry]\nType=Application\nName=Passtuck\nExec=\"{quoted}\" {HIDDEN}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n")
    }

    pub fn command() -> Option<String> {
        fs::read_to_string(file()?).ok()
    }

    pub fn write(program: Option<&str>) {
        let Some(file) = file() else { return };
        let Some(program) = program else {
            let _ = fs::remove_file(file);
            return;
        };
        if let Some(dir) = file.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(file, contents(program));
    }
}

#[cfg(all(test, feature = "bench"))]
mod tests {
    #[test]
    #[ignore]
    fn turns_on_and_off() {
        assert!(!super::enabled());
        super::set(true);
        let command = super::system::command().unwrap();
        super::set(false);
        assert!(command.ends_with(super::HIDDEN) && command.contains(std::env::current_exe().unwrap().to_str().unwrap()));
        assert!(!super::enabled());
    }
}
