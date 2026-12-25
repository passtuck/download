use crate::app::feedback::failed;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::auth::lock;
use crate::features::navigation::{home, show_soon_text};
use crate::features::preferences::{set_theme, show_language};
use crate::features::sidebar::show_tree;
use crate::i18n::{plural, t, tf};
use crate::platform::config;
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, device, errors};
use crate::{App, Ask, Recover, SessionRow, Settings};
use passtuck_api::{Device, Failure, Session};
use passtuck_core::security::strength;
use slint::{ComponentHandle, Model, ModelRc, SharedString};
use std::sync::Arc;
use zeroize::Zeroizing;

mod access;
mod data;
mod desktop;
mod import;
mod profile;
mod secret_key;
mod unlock;
pub use access::*;
pub use data::*;
pub use desktop::*;
pub use import::*;
pub use profile::*;
pub use secret_key::*;
pub use unlock::*;

const MIN_PASSWORD: usize = 12;

pub fn clear(app: &App) {
    let page = app.global::<Settings>();
    for set in [Settings::set_current, Settings::set_next, Settings::set_repeat, Settings::set_error, Settings::set_message] {
        set(&page, SharedString::default());
    }
    access::clear(&page);
    clear_method(&page);
    forget_file(app);
    clear_profile(app);
    page.set_strength(0);
    page.set_busy(false);
    page.set_loading(false);
    page.set_sessions(ModelRc::default());
}

pub fn show(app: &App) {
    home(app);
    clear(app);
    show_soon_text(app);
    let page = app.global::<Settings>();
    page.set_theme(state(|s| s.config.theme.as_str().into()));
    page.set_version(format!("Passtuck · {}", tf("set.version", &[("version", env!("CARGO_PKG_VERSION"))])).into());
    open(app, "profile");
    app.set_section("settings".into());
    show_tree(app);
}

pub fn open(app: &App, section: &str) {
    clear(app);
    let page = app.global::<Settings>();
    page.set_section(section.into());
    page.set_can_import(can_import());
    let tab = match section {
        "data" if page.get_can_import() => "import",
        "data" => "export",
        _ => "password",
    };
    page.set_tab(tab.into());
    match (section, tab) {
        ("profile", _) => load_telegram(app),
        ("appearance", _) => page.set_site_icons(state(|s| s.config.site_icons)),
        ("desktop", _) => show_desktop(app),
        (_, "import") => show_import(app),
        (_, "export") => show_export(app),
        _ => {}
    }
}

pub fn open_tab(app: &App, tab: &str) {
    cancel_note(app);
    if tab == "import" && app.global::<Settings>().get_tab() == tab {
        return;
    }
    clear(app);
    app.global::<Settings>().set_tab(tab.into());
    match tab {
        "import" => show_import(app),
        "export" => show_export(app),
        "sessions" => load_devices(app),
        "unlock" => show_method(app),
        "login" | "recovery" => load_protection(app),
        _ => {}
    }
}

pub fn refresh_language(app: &App) {
    show_language(app);
    if app.get_section() == "settings" {
        show_soon_text(app);
        let version = tf("set.version", &[("version", env!("CARGO_PKG_VERSION"))]);
        app.global::<Settings>().set_version(format!("Passtuck · {version}").into());
    }
}

pub fn pick_theme(app: &App, theme: &str) {
    app.global::<Settings>().set_theme(theme.into());
    set_theme(app, Some(theme));
    let session = state(|s| {
        s.config.theme = theme.into();
        config::save(&s.config);
        s.session.clone()
    });
    if let Some(session) = session {
        let theme = theme.to_string();
        std::thread::spawn(move || session.save_theme(&theme));
    }
}

pub fn password_edited(app: &App) {
    let page = app.global::<Settings>();
    let (level, label) = strength_of(&page.get_next());
    page.set_strength(level);
    page.set_strength_label(label.into());
}

pub fn strength_of(password: &str) -> (i32, String) {
    match strength::rate(password) {
        "weak" => (1, t("strength.weak")),
        "fair" => (2, t("strength.fair")),
        "good" => (3, t("strength.good")),
        _ => (0, String::new()),
    }
}

pub fn password_problem(next: &str, repeat: &str, mismatch: &str) -> Option<String> {
    if next.encode_utf16().count() < MIN_PASSWORD {
        return Some(tf("auth.tooShort", &[("min", &MIN_PASSWORD.to_string())]));
    }
    (repeat != next).then(|| t(mismatch))
}

pub fn change_password(app: &App) {
    let page = app.global::<Settings>();
    let (current, next) = (Zeroizing::new(String::from(page.get_current())), Zeroizing::new(String::from(page.get_next())));
    if page.get_busy() || current.is_empty() || next.is_empty() {
        return;
    }
    let same = || (next == current).then(|| t("set.pwSame"));
    let problem = password_problem(&next, &page.get_repeat(), "set.pwMismatch").or_else(same);
    if let Some(text) = problem {
        return page.set_error(text.into());
    }
    run(
        app,
        move |session| session.change_password(&current, &next),
        |app, ()| {
            clear(app);
            lock(app);
            app.global::<Recover>().set_notice(t("auth.passwordChanged").into());
        },
    );
}

fn run<T: Send + 'static>(
    app: &App,
    work: impl FnOnce(&Session) -> Result<T, Failure> + Send + 'static,
    done: impl FnOnce(&App, T) + Send + 'static,
) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let page = app.global::<Settings>();
    page.set_busy(true);
    page.set_error("".into());
    page.set_message("".into());
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || work(&session),
        move |app, result| {
            if state(|s| s.session.as_ref().is_none_or(|x| !std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            let page = app.global::<Settings>();
            page.set_busy(false);
            page.set_loading(false);
            match result {
                Ok(value) => done(app, value),
                Err(Failure::Code(401, code)) if code == "unauthorized" => failed(app, &Failure::Code(401, code)),
                Err(e) => page.set_error(errors::text(&e).into()),
            }
        },
    );
}

fn show_devices(app: &App, devices: Vec<Device>) {
    let rows = devices.into_iter().map(|d| {
        let (name, picture) = device::describe(d.user_agent.as_deref().unwrap_or_default(), &d.kind);
        let seen = if d.current { t("ses.activeNow") } else { tf("ses.lastSeen", &[("date", &dates::date(&d.last_seen_at))]) };
        let since = tf("ses.since", &[("date", &dates::date(&d.created_at))]);
        let info = d.ip.into_iter().chain([seen, since]).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
        SessionRow {
            id: d.id.into(),
            name: name.into(),
            info: info.into(),
            icon: icon(picture),
            current: d.current,
            label: d.label.unwrap_or_default().into(),
        }
    });
    app.global::<Settings>().set_sessions(model(rows.collect()));
}

fn load_devices(app: &App) {
    run(app, Session::devices, show_devices);
    app.global::<Settings>().set_loading(true);
}

pub fn end_device(app: &App, id: &str) {
    let id = id.to_string();
    run(
        app,
        move |session| {
            session.end_device(&id)?;
            session.devices()
        },
        |app, devices| {
            show_devices(app, devices);
            app.global::<Settings>().set_message(t("ses.revoked").into());
        },
    );
}

const MAX_NOTE: usize = 40;

pub fn start_note(app: &App, id: &str) {
    let page = app.global::<Settings>();
    let Some(row) = page.get_sessions().iter().find(|s| s.id == id) else { return };
    page.set_note(row.label);
    page.set_noting(id.into());
}

pub fn cancel_note(app: &App) {
    app.global::<Settings>().set_noting("".into());
}

pub fn save_note(app: &App) {
    let page = app.global::<Settings>();
    let id = page.get_noting().to_string();
    if id.is_empty() || page.get_busy() {
        return;
    }
    let label: String = page.get_note().trim().chars().filter(|c| !c.is_control()).take(MAX_NOTE).collect();
    run(
        app,
        move |session| {
            session.label_device(&id, label.trim_end())?;
            session.devices()
        },
        |app, devices| {
            cancel_note(app);
            show_devices(app, devices);
            app.global::<Settings>().set_message(t("ses.noteSaved").into());
        },
    );
}

pub fn ask_end_others(app: &App) {
    app.set_ask(Ask {
        shown: true,
        title: t("ses.othersTitle").into(),
        text: t("ses.othersText").into(),
        action: t("ses.othersConfirm").into(),
        kind: "devices".into(),
        ..Ask::default()
    });
}

pub fn end_others(app: &App) {
    run(
        app,
        |session| Ok((session.end_other_devices()?, session.devices()?)),
        |app, (count, devices)| {
            show_devices(app, devices);
            app.global::<Settings>().set_message(if count > 0 { plural("ses.othersDone", count) } else { t("ses.othersLocked") }.into());
        },
    );
}
