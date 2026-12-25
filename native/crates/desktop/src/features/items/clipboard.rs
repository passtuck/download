use crate::app::feedback::toast;
use crate::app::state::state;
use crate::i18n::{t, tf};
use crate::platform::clipboard;
use crate::App;
use slint::TimerMode;
use std::time::Duration;
use zeroize::Zeroizing;

pub const CLIPBOARD_CLEAR: Duration = Duration::from_secs(30);

pub fn clear_clipboard() {
    let Some(copied) = state(|s| s.copied.take()) else { return };
    clipboard::clear_if(&copied);
}

pub fn copy_quietly(app: &App, value: String) -> bool {
    let value = Zeroizing::new(value);
    if !clipboard::put(&value) {
        toast(app, &t("ws.copyFailed"));
        return false;
    }
    state(|s| {
        s.copied = Some(value);
        s.clipboard.start(TimerMode::SingleShot, CLIPBOARD_CLEAR, clear_clipboard);
    });
    true
}

pub fn copy(app: &App, value: String, label: &str) {
    if !copy_quietly(app, value) {
        return;
    }
    toast(app, &tf("ws.copied", &[("label", label), ("seconds", &CLIPBOARD_CLEAR.as_secs().to_string())]));
}
