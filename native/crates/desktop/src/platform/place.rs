use slint::winit_030::winit::dpi::{PhysicalPosition, PhysicalSize};
#[cfg(not(windows))]
use slint::winit_030::winit::window::Window;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn beside(cursor: (i32, i32), work: Area, size: PhysicalSize<u32>, gap: i32) -> PhysicalPosition<i32> {
    let (width, height) = (size.width as i32, size.height as i32);
    let most_x = (work.right - width - gap).max(work.left);
    let most_y = (work.bottom - height - gap).max(work.top);
    let inside = cursor.0 >= work.left && cursor.0 < work.right && cursor.1 >= work.top && cursor.1 < work.bottom;
    if inside {
        return PhysicalPosition::new(most_x, most_y);
    }
    let x = (cursor.0 - width / 2).clamp((work.left + gap).min(most_x), most_x);
    let y = (cursor.1 - height / 2).clamp((work.top + gap).min(most_y), most_y);
    PhysicalPosition::new(x, y)
}

#[cfg(windows)]
pub fn spot(width: f32, height: f32) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    unsafe {
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let (mut dpi, mut same) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let scale = dpi.max(96) as f32 / 96.;
        let size = PhysicalSize::new((width * scale).round() as u32, (height * scale).round() as u32);
        let work = Area { left: info.rcWork.left, top: info.rcWork.top, right: info.rcWork.right, bottom: info.rcWork.bottom };
        Some((beside((cursor.x, cursor.y), work, size, (12. * scale).round() as i32), size))
    }
}

#[cfg(not(windows))]
pub fn spot(window: &Window, width: f32, height: f32) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    let monitor = window.current_monitor().or_else(|| window.primary_monitor())?;
    let scale = monitor.scale_factor() as f32;
    let (at, screen) = (monitor.position(), monitor.size());
    let size = PhysicalSize::new((width * scale).round() as u32, (height * scale).round() as u32);
    let gap = (if cfg!(target_os = "macos") { 34. } else { 60. } * scale).round() as i32;
    let x = at.x + screen.width as i32 - size.width as i32 - (12. * scale).round() as i32;
    let y = if cfg!(target_os = "macos") { at.y + gap } else { at.y + screen.height as i32 - size.height as i32 - gap };
    Some((PhysicalPosition::new(x.max(at.x), y.max(at.y)), size))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Area = Area { left: 0, top: 0, right: 1920, bottom: 1032 };

    fn at(cursor: (i32, i32), work: Area) -> (i32, i32) {
        let spot = beside(cursor, work, PhysicalSize::new(680, 500), 12);
        (spot.x, spot.y)
    }

    #[test]
    fn opens_next_to_the_icon() {
        assert_eq!(at((1700, 1060), WORK), (1228, 520));
        assert_eq!(at((900, 1060), WORK), (560, 520));
        assert_eq!(at((10, 1060), WORK), (12, 520));
        assert_eq!(at((600, 300), WORK), (1228, 520));
        assert_eq!(at((900, 10), Area { top: 48, bottom: 1080, ..WORK }), (560, 60));
    }

    #[test]
    fn stays_on_a_small_screen() {
        assert_eq!(at((300, 470), Area { left: 0, top: 0, right: 640, bottom: 440 }), (0, 0));
    }
}
