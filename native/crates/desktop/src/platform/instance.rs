use super::config;

#[cfg(windows)]
pub struct Instance(usize);

#[cfg(windows)]
impl Instance {
    pub fn claim() -> Option<Self> {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

        let dir = config::dir().unwrap_or_default().to_string_lossy().to_lowercase().replace(['\\', '/'], "|");
        let name: Vec<u16> = format!("Local\\{dir}").encode_utf16().take(250).chain([0]).collect();
        unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
            if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
                CloseHandle(event);
                return None;
            }
            Some(Self(event as usize))
        }
    }

    pub fn listen(self, again: impl Fn() + Send + 'static) {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};

        if self.0 != 0 {
            std::thread::spawn(move || {
                while unsafe { WaitForSingleObject(self.0 as _, INFINITE) } == WAIT_OBJECT_0 {
                    again();
                }
            });
        }
    }
}

#[cfg(unix)]
pub struct Instance(Option<std::os::unix::net::UnixListener>);

#[cfg(unix)]
impl Instance {
    pub fn claim() -> Option<Self> {
        use std::os::unix::net::{UnixListener, UnixStream};

        let Some(dir) = config::dir() else { return Some(Self(None)) };
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("show.sock");
        if UnixStream::connect(&path).is_ok() {
            return None;
        }
        let _ = std::fs::remove_file(&path);
        Some(Self(UnixListener::bind(path).ok()))
    }

    pub fn listen(self, again: impl Fn() + Send + 'static) {
        if let Some(listener) = self.0 {
            std::thread::spawn(move || listener.incoming().flatten().for_each(|_| again()));
        }
    }
}
