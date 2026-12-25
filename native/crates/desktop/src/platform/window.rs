use super::place;
use crate::App;
use slint::winit_030::winit::dpi::{PhysicalPosition, PhysicalSize};
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::window::{Theme, Window, WindowLevel};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, LogicalSize};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const SMALL: (f32, f32) = (680., 500.);
const FULL: (f32, f32) = (1100., 720.);
const TOGGLE: Duration = Duration::from_millis(300);
const SETTLE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
struct Placement {
    at: Option<PhysicalPosition<i32>>,
    size: PhysicalSize<u32>,
    maximized: bool,
}

thread_local! {
    static FULL_PLACE: Cell<Option<Placement>> = const { Cell::new(None) };
    static HIDDEN: Cell<Option<Instant>> = const { Cell::new(None) };
    static OPENED: Cell<Option<Instant>> = const { Cell::new(None) };
    static FOCUSED: Cell<bool> = const { Cell::new(false) };
}

pub fn shape(app: &App) {
    let radius = if app.get_square() { 0. } else { app.get_corner() * app.window().scale_factor() };
    i_slint_renderer_software::CORNER_RADIUS.store(radius.round() as u32, Ordering::Relaxed);
    super::system::round(if app.get_square() { 0. } else { app.get_corner() });
}

pub fn system_is_light(app: &App) -> bool {
    app.window().with_winit_window(|w| w.theme()).flatten() == Some(Theme::Light)
}

pub fn drag(app: &App) {
    app.window().with_winit_window(|w| w.drag_window());
}

pub fn show(app: &App) {
    let _ = app.show();
    app.window().with_winit_window(|w| {
        w.set_visible(true);
        w.set_minimized(false);
        if cfg!(not(feature = "bench")) {
            w.focus_window();
        }
    });
    app.window().request_redraw();
}

pub fn visible(app: &App) -> bool {
    app.window().with_winit_window(|w| w.is_visible().unwrap_or(true)).unwrap_or(false)
}

pub fn hide(app: &App) {
    HIDDEN.set(Some(Instant::now()));
    app.window().with_winit_window(|w| w.set_visible(false));
}

pub fn just_hidden() -> bool {
    HIDDEN.get().is_some_and(|at| at.elapsed() < TOGGLE)
}

pub fn just_opened() -> bool {
    OPENED.get().is_some_and(|at| at.elapsed() < SETTLE)
}

fn fixed(on: bool) {
    #[cfg(windows)]
    super::frame::FIXED.store(on, Ordering::Relaxed);
    #[cfg(not(windows))]
    let _ = on;
}

fn popup(window: &Window, on: bool) {
    #[cfg(windows)]
    slint::winit_030::winit::platform::windows::WindowExtWindows::set_skip_taskbar(window, on);
    window.set_window_level(if on { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
}

pub fn shrink(app: &App) {
    app.window().with_winit_window(|w| {
        let maximized = w.is_maximized();
        w.set_visible(false);
        w.set_minimized(false);
        w.set_maximized(false);
        FULL_PLACE.set(Some(Placement { at: w.outer_position().ok(), size: w.inner_size(), maximized }));
        w.set_min_inner_size(None::<PhysicalSize<u32>>);
        w.set_max_inner_size(None::<PhysicalSize<u32>>);
    });
    app.set_compact(true);
    fixed(true);
}

fn place_small(app: &App) {
    #[cfg(windows)]
    let spot = place::spot(SMALL.0, SMALL.1);
    #[cfg(not(windows))]
    let spot = app.window().with_winit_window(|w| place::spot(w, SMALL.0, SMALL.1)).flatten();
    match spot.filter(|_| cfg!(not(feature = "bench"))) {
        Some((at, size)) => {
            app.window().set_position(slint::PhysicalPosition::new(at.x, at.y));
            app.window().set_size(slint::PhysicalSize::new(size.width, size.height));
        }
        None => app.window().set_size(LogicalSize::new(SMALL.0, SMALL.1)),
    }
}

pub fn show_small(app: &App) {
    OPENED.set(Some(Instant::now()));
    place_small(app);
    let _ = app.show();
    app.window().with_winit_window(|w| popup(w, true));
    place_small(app);
    show(app);
}

pub fn grow(app: &App) {
    app.window().with_winit_window(|w| {
        w.set_visible(false);
        w.set_min_inner_size(None::<PhysicalSize<u32>>);
        w.set_max_inner_size(None::<PhysicalSize<u32>>);
    });
    app.set_compact(false);
    fixed(false);
    let place = FULL_PLACE.take();
    match place {
        Some(p) => app.window().set_size(slint::PhysicalSize::new(p.size.width, p.size.height)),
        None => app.window().set_size(LogicalSize::new(FULL.0, FULL.1)),
    }
    app.window().with_winit_window(|w| {
        popup(w, false);
        match place.and_then(|p| p.at) {
            Some(at) => w.set_outer_position(at),
            None => center(w),
        }
        w.set_maximized(place.is_some_and(|p| p.maximized));
    });
    show(app);
}

fn center(window: &Window) {
    if cfg!(feature = "bench") {
        return;
    }
    if let Some(monitor) = window.current_monitor() {
        let (at, screen, scale) = (monitor.position(), monitor.size(), monitor.scale_factor());
        let left = |from: i32, whole: u32, part: f32| from + ((f64::from(whole) - f64::from(part) * scale) / 2.).max(0.) as i32;
        window.set_outer_position(PhysicalPosition::new(left(at.x, screen.width, FULL.0), left(at.y, screen.height, FULL.1)));
    }
}

pub fn close(app: &App, to_tray: bool) {
    if to_tray {
        app.window().with_winit_window(|w| w.set_visible(false));
    } else {
        let _ = slint::quit_event_loop();
    }
}

pub enum Dragged {
    Over(bool),
    Dropped(PathBuf),
}

pub fn attach(
    app: &App,
    theme_changed: impl Fn(&App) + 'static,
    active: impl Fn(&App) + 'static,
    dragged: impl Fn(&App, Dragged) + 'static,
    left: impl Fn(&App) + 'static,
) {
    let weak = app.as_weak();
    let mut ready = false;
    app.window().on_winit_window_event(move |_, event| {
        if let Some(app) = weak.upgrade() {
            match event {
                WindowEvent::HoveredFile(_) => dragged(&app, Dragged::Over(true)),
                WindowEvent::HoveredFileCancelled => dragged(&app, Dragged::Over(false)),
                WindowEvent::Focused(true) => FOCUSED.set(true),
                WindowEvent::Focused(false) if FOCUSED.take() && cfg!(not(feature = "bench")) => left(&app),
                WindowEvent::DroppedFile(path) => dragged(&app, Dragged::Dropped(path.clone())),
                _ => {}
            }
            if !ready {
                ready = true;
                #[cfg(windows)]
                app.window().with_winit_window(|w| super::frame::install(w, app.get_corner()));
                if app.get_compact() {
                    if cfg!(not(windows)) {
                        place_small(&app);
                    }
                    app.window().with_winit_window(|w| popup(w, true));
                }
                shape(&app);
                theme_changed(&app);
            } else if matches!(event, WindowEvent::ThemeChanged(_)) {
                theme_changed(&app);
            } else if matches!(
                event,
                WindowEvent::KeyboardInput { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::Touch(_)
            ) {
                active(&app);
            }
        }
        EventResult::Propagate
    });
}

pub fn handle(app: &App) -> isize {
    #[cfg(windows)]
    return app.window().with_winit_window(super::frame::handle).unwrap_or_default();
    #[cfg(not(windows))]
    {
        let _ = app;
        0
    }
}
