use crate::app::state::state;
use crate::features::auth::lock;
use crate::presentation::errors;
use crate::App;
use passtuck_api::Failure;
use slint::{ComponentHandle, TimerMode};
use std::time::Duration;

pub const TOAST: Duration = Duration::from_secs(3);

pub fn toast(app: &App, text: &str) {
    app.set_toast(text.into());
    let weak = app.as_weak();
    state(|s| {
        s.toast.start(TimerMode::SingleShot, TOAST, move || {
            if let Some(app) = weak.upgrade() {
                app.set_toast("".into());
            }
        });
    });
}

pub fn failed(app: &App, e: &Failure) {
    if matches!(e, Failure::Code(401, _)) {
        lock(app);
        app.set_login_error(errors::text(e).into());
    } else {
        app.set_error(errors::text(e).into());
    }
}
