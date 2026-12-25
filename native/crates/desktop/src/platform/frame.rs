use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::window::Window;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsZoomed, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    WM_NCHITTEST,
};

pub static FIXED: AtomicBool = AtomicBool::new(false);

const TITLE: f32 = 40.;
const BUTTONS: f32 = 138.;
const EDGE: f32 = 6.;

fn part(x: f32, y: f32, width: f32, height: f32, corner: f32, zoomed: bool) -> u32 {
    if !zoomed {
        let (left, right) = (x < corner, x >= width - corner);
        let (top, bottom) = (y < corner, y >= height - corner);
        if (left || right) && (top || bottom) {
            let dx = if left { corner - x } else { x - (width - corner) };
            let dy = if top { corner - y } else { y - (height - corner) };
            if dx.hypot(dy) > corner - EDGE {
                return match (left, top) {
                    (true, true) => HTTOPLEFT,
                    (false, true) => HTTOPRIGHT,
                    (true, false) => HTBOTTOMLEFT,
                    (false, false) => HTBOTTOMRIGHT,
                };
            }
        }
        match () {
            _ if x < EDGE => return HTLEFT,
            _ if x >= width - EDGE => return HTRIGHT,
            _ if y < EDGE => return HTTOP,
            _ if y >= height - EDGE => return HTBOTTOM,
            _ => {}
        }
    }
    if y < TITLE && x < width - BUTTONS {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

unsafe extern "system" fn hit_test(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, corner: usize) -> LRESULT {
    if message != WM_NCHITTEST {
        return DefSubclassProc(window, message, w, l);
    }
    if FIXED.load(Ordering::Relaxed) {
        return HTCLIENT as LRESULT;
    }
    let mut rect = RECT::default();
    GetWindowRect(window, &mut rect);
    let scale = GetDpiForWindow(window).max(96) as f32 / 96.;
    let (x, y) = (i32::from(l as i16) - rect.left, i32::from((l >> 16) as i16) - rect.top);
    let logical = |value: i32| value as f32 / scale;
    let zoomed = IsZoomed(window) != 0;
    part(logical(x), logical(y), logical(rect.right - rect.left), logical(rect.bottom - rect.top), corner as f32, zoomed) as LRESULT
}

pub fn handle(window: &Window) -> isize {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

pub fn install(window: &Window, corner: f32) {
    let window = handle(window);
    if window != 0 {
        unsafe { SetWindowSubclass(window as HWND, Some(hit_test), 1, corner as usize) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_parts_of_the_window() {
        let at = |x, y| part(x, y, 1000., 600., 22., false);
        assert_eq!([at(300., 20.), at(40., 15.), at(861., 39.)], [HTCAPTION; 3]);
        assert_eq!([at(870., 20.), at(975., 25.), at(300., 41.), at(500., 300.)], [HTCLIENT; 4]);
        assert_eq!([at(1., 300.), at(999., 300.), at(500., 1.), at(500., 599.)], [HTLEFT, HTRIGHT, HTTOP, HTBOTTOM]);
        assert_eq!([at(7., 7.), at(993., 7.), at(7., 593.), at(993., 593.)], [HTTOPLEFT, HTTOPRIGHT, HTBOTTOMLEFT, HTBOTTOMRIGHT]);
        assert_eq!(part(500., 0., 1000., 600., 22., true), HTCAPTION);
        assert_eq!(part(999., 0., 1000., 600., 22., true), HTCLIENT);
    }
}
