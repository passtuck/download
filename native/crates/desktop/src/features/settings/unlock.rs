use super::{load_protection, run, show_waits};
use crate::app::state::state;
use crate::features::auth::active;
use crate::i18n::t;
use crate::{App, Settings};
use passtuck_api::{is_pin, Session, UnlockMethod};
use slint::{ComponentHandle, SharedString};
use zeroize::Zeroizing;

const METHODS: [UnlockMethod; 4] = [UnlockMethod::None, UnlockMethod::Pin, UnlockMethod::Totp, UnlockMethod::Password];

const PIN_DIGITS: usize = 8;

fn position(method: UnlockMethod) -> i32 {
    METHODS.iter().position(|m| *m == method).unwrap_or(METHODS.len() - 1) as i32
}

pub fn clear_method(page: &Settings) {
    page.set_asking(-1);
    for set in [Settings::set_pin, Settings::set_pin_repeat, Settings::set_current] {
        set(page, SharedString::default());
    }
}

pub fn show_method(app: &App) {
    app.global::<Settings>().set_method(position(state(|s| s.unlock)));
    show_waits(app);
    load_protection(app);
    app.global::<Settings>().set_loading(true);
}

fn use_method(app: &App, method: UnlockMethod) {
    state(|s| s.unlock = method);
    active(app);
    let page = app.global::<Settings>();
    clear_method(&page);
    page.set_method(position(method));
    page.set_message(t("unl.saved").into());
}

pub fn pick_method(app: &App, n: i32) {
    let page = app.global::<Settings>();
    if n == page.get_method() || (page.get_busy() && !page.get_loading()) {
        return;
    }
    if METHODS[n as usize] == UnlockMethod::Password {
        return run(app, Session::require_password, |app, ()| use_method(app, UnlockMethod::Password));
    }
    clear_method(&page);
    page.set_error("".into());
    page.set_message("".into());
    page.set_asking(n);
}

pub fn cancel_method(app: &App) {
    let page = app.global::<Settings>();
    if page.get_busy() && !page.get_loading() {
        return;
    }
    clear_method(&page);
    page.set_error("".into());
}

pub fn pin_edited(app: &App) {
    let page = app.global::<Settings>();
    page.set_pin(digits(&page.get_pin(), PIN_DIGITS));
    page.set_pin_repeat(digits(&page.get_pin_repeat(), PIN_DIGITS));
}

pub fn digits(text: &str, most: usize) -> SharedString {
    text.chars().filter(char::is_ascii_digit).take(most).collect::<String>().into()
}

pub fn confirm_method(app: &App) {
    let page = app.global::<Settings>();
    let Some(method) = usize::try_from(page.get_asking()).ok().and_then(|n| METHODS.get(n)).copied() else { return };
    let password = Zeroizing::new(String::from(page.get_current()));
    let pin = Zeroizing::new(String::from(page.get_pin()));
    if page.get_busy() || password.is_empty() {
        return;
    }
    if method == UnlockMethod::Pin {
        if !is_pin(&pin) {
            return page.set_error(t("unl.pinHint").into());
        }
        if page.get_pin_repeat() != pin.as_str() {
            return page.set_error(t("unl.pinMismatch").into());
        }
    }
    run(app, move |session| session.set_unlock(method, &pin, &password), move |app, ()| use_method(app, method));
}
