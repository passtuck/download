use slint::PlatformError;

#[cfg(all(unix, not(target_os = "macos")))]
pub fn prepare() -> Result<(), PlatformError> {
    use slint::winit_030::winit::event_loop::EventLoop;
    use slint::winit_030::winit::platform::x11::EventLoopBuilderExtX11;

    if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return Ok(());
    }
    let mut events = EventLoop::with_user_event();
    events.with_x11();
    slint::BackendSelector::new().with_winit_event_loop_builder(events).select()
}

#[cfg(any(windows, target_os = "macos"))]
pub fn prepare() -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn on_reopen(_: impl Fn() + Send + Sync + 'static) {}

#[cfg(target_os = "macos")]
pub fn on_reopen(again: impl Fn() + Send + Sync + 'static) {
    use objc2::ffi::class_addMethod;
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use std::sync::OnceLock;

    static AGAIN: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    extern "C-unwind" fn reopen(_: *mut AnyObject, _: Sel, _: *mut AnyObject, _: Bool) -> Bool {
        if let Some(again) = AGAIN.get() {
            again();
        }
        Bool::NO
    }

    if AGAIN.set(Box::new(again)).is_err() {
        return;
    }
    unsafe {
        let program: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![program, delegate];
        let Some(object) = delegate.as_ref() else { return };
        let kind = std::ptr::from_ref::<AnyClass>(object.class()).cast_mut();
        let method = std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, Bool) -> Bool, Imp>(reopen);
        class_addMethod(kind, sel!(applicationShouldHandleReopen:hasVisibleWindows:), method, c"B@:@B".as_ptr());
        let _: () = msg_send![program, setDelegate: delegate];
    }
}

#[cfg(not(target_os = "macos"))]
pub fn round(_: f32) {}

#[cfg(target_os = "macos")]
pub fn round(radius: f32) {
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};

    unsafe {
        let program: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let windows: *mut AnyObject = msg_send![program, windows];
        let count: usize = msg_send![windows, count];
        for n in 0..count {
            let window: *mut AnyObject = msg_send![windows, objectAtIndex: n];
            let Some(object) = window.as_ref() else { continue };
            if !object.class().name().to_string_lossy().contains("WinitWindow") {
                continue;
            }
            let view: *mut AnyObject = msg_send![window, contentView];
            let _: () = msg_send![view, setWantsLayer: Bool::YES];
            let layer: *mut AnyObject = msg_send![view, layer];
            let _: () = msg_send![layer, setCornerRadius: f64::from(radius)];
            let _: () = msg_send![layer, setMasksToBounds: Bool::YES];
            let _: () = msg_send![window, invalidateShadow];
        }
    }
}
