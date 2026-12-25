use crate::app::bind::bind;
use crate::app::state::state;
use crate::features::mini;
use crate::i18n::{t, tf};
use crate::platform::installer::{self, Mode};
use crate::platform::{browser, config};
use crate::{App, Updates};
use passtuck_api::updates::{newest, Release, RELEASES};
use slint::{ComponentHandle, Timer, TimerMode};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const FIRST_CHECK: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_secs(10 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Clone, Default, PartialEq)]
enum Status {
    #[default]
    Idle,
    Unsupported,
    Checking,
    Latest,
    Available(String),
    Downloading(String, u8),
    Ready(String),
    Failed(String),
}

#[derive(Default)]
pub struct UpdatesState {
    status: Status,
    ready: Option<(Release, PathBuf)>,
    checked: Option<SystemTime>,
    prompt: Option<Status>,
    told: String,
    manual: bool,
    restart: bool,
    first: Timer,
    clock: Timer,
}

fn feed() -> String {
    let own = std::env::var("PASSTUCK_UPDATE_FEED").ok().filter(|_| cfg!(feature = "bench"));
    own.unwrap_or_else(|| RELEASES.into())
}

pub fn wire(app: &App) {
    let page = app.global::<Updates>();
    bind!(app, page.on_check, || check(app, false));
    bind!(app, page.on_install, || install(app));
    bind!(app, page.on_switch_auto, || switch_auto(app));
    page.on_download(|| {
        browser::open(&format!("{RELEASES}/latest"));
    });
    if installer::mode() == Mode::Off {
        return set(app, Status::Unsupported);
    }
    let weak = app.as_weak();
    let look = move || {
        let Some(app) = weak.upgrade() else { return };
        let due = state(|s| {
            let since = s.updates.checked.map(|at| at.elapsed().unwrap_or(CHECK_EVERY));
            s.config.auto_update && since.is_none_or(|t| t >= CHECK_EVERY)
        });
        if due {
            check(&app, false);
        }
    };
    state(|s| {
        s.updates.first.start(TimerMode::SingleShot, FIRST_CHECK, look.clone());
        s.updates.clock.start(TimerMode::Repeated, LOOK_EVERY, look);
    });
    show(app);
}

fn set(app: &App, status: Status) {
    state(|s| s.updates.status = status);
    show(app);
}

pub fn show(app: &App) {
    let (status, prompt, auto) = state(|s| (s.updates.status.clone(), s.updates.prompt.clone(), s.config.auto_update));
    let supported = status != Status::Unsupported;
    let (name, text) = match &status {
        Status::Idle => ("", String::new()),
        Status::Unsupported => ("unsupported", t("desk.unsupported")),
        Status::Checking => ("checking", t("desk.checking")),
        Status::Latest => ("latest", t("desk.latest")),
        Status::Available(version) => ("available", tf("desk.available", &[("version", version)])),
        Status::Downloading(version, percent) => {
            ("downloading", tf("desk.downloading", &[("version", version), ("percent", &percent.to_string())]))
        }
        Status::Ready(version) => ("ready", tf("desk.ready", &[("version", version)])),
        Status::Failed(error) => ("error", tf("desk.error", &[("error", error)])),
    };
    let page = app.global::<Updates>();
    page.set_status(name.into());
    page.set_text(text.into());
    page.set_supported(supported);
    page.set_auto(auto);
    let percent = if let Status::Downloading(_, percent) = status { percent } else { 0 };
    page.set_percent(percent.into());
    let menu = match &status {
        Status::Ready(version) => tf("tray.restart", &[("version", version)]),
        Status::Downloading(..) => tf("tray.downloading", &[("percent", &percent.to_string())]),
        _ => t("tray.check"),
    };
    let own = concat!("Passtuck ", env!("CARGO_PKG_VERSION"));
    let about = if name == "ready" { format!("Passtuck · {menu}") } else { own.into() };
    state(|s| {
        if let Some(tray) = &s.tray {
            tray.set_updates(supported);
            tray.set_can_update(name != "checking" && name != "downloading");
            tray.set_update_text(menu.into());
            tray.set_about(about.into());
        }
    });
    if let Some(prompt) = prompt {
        words(app, &prompt);
    }
}

fn words(app: &App, prompt: &Status) {
    let own = env!("CARGO_PKG_VERSION");
    let (title, text, detail) = match prompt {
        Status::Ready(version) => (t("desk.readyTitle"), tf("desk.readyText", &[("version", version)]), ""),
        Status::Available(version) => (t("desk.availableTitle"), tf("desk.availableText", &[("version", version)]), ""),
        Status::Failed(error) => (t("desk.errorTitle"), t("desk.errorText"), error.as_str()),
        _ => (t("desk.latestTitle"), tf("desk.latestText", &[("version", own)]), ""),
    };
    let page = app.global::<Updates>();
    page.set_prompt_title(title.into());
    page.set_prompt_text(text.into());
    page.set_prompt_detail(detail.into());
}

fn prompt(app: &App, status: Status, reveal: bool) {
    let kind = match &status {
        Status::Ready(_) => "ready",
        Status::Available(_) => "available",
        Status::Failed(_) => "error",
        _ => "latest",
    };
    words(app, &status);
    state(|s| s.updates.prompt = Some(status));
    app.global::<Updates>().set_prompt(kind.into());
    if reveal && !app.window().is_visible() {
        mini::open(app, false);
    }
}

fn settle(app: &App, status: Status) {
    set(app, status.clone());
    let manual = state(|s| std::mem::take(&mut s.updates.manual));
    match &status {
        Status::Ready(version) | Status::Available(version) => {
            if state(|s| std::mem::replace(&mut s.updates.told, version.clone())) != *version {
                prompt(app, status, false);
            }
        }
        _ if manual => prompt(app, status, true),
        _ => {}
    }
}

pub fn check(app: &App, manual: bool) {
    let status = state(|s| s.updates.status.clone());
    match status {
        Status::Unsupported | Status::Checking | Status::Downloading(..) => return,
        Status::Ready(_) => {
            if manual {
                prompt(app, status, true);
            }
            return;
        }
        _ => {}
    }
    state(|s| {
        s.updates.checked = Some(SystemTime::now());
        s.updates.manual = manual;
    });
    set(app, Status::Checking);
    let weak = app.as_weak();
    std::thread::spawn(move || {
        let tell = |step: Box<dyn FnOnce(&App) + Send>| {
            let _ = weak.upgrade_in_event_loop(move |app| step(&app));
        };
        let feed = feed();
        let release = match newest(&feed, env!("CARGO_PKG_VERSION")) {
            Ok(Some(release)) => release,
            Ok(None) => return tell(Box::new(|app| settle(app, Status::Latest))),
            Err(e) => return tell(Box::new(move |app| settle(app, Status::Failed(e)))),
        };
        let version = release.version.clone();
        if installer::mode() == Mode::Link {
            return tell(Box::new(move |app| settle(app, Status::Available(version))));
        }
        let progress = |percent| {
            let version = version.clone();
            tell(Box::new(move |app| set(app, Status::Downloading(version, percent))));
        };
        progress(0);
        let dir = config::dir().map(|d| d.join("updates")).ok_or_else(|| "No folder for the update".to_string());
        let file = dir.and_then(|dir| release.download(&feed, &dir, progress));
        tell(Box::new(move |app| match file {
            Ok(file) => {
                state(|s| s.updates.ready = Some((release, file)));
                settle(app, Status::Ready(version));
            }
            Err(e) => settle(app, Status::Failed(e)),
        }));
    });
}

pub fn from_tray(app: &App) {
    if matches!(state(|s| s.updates.status.clone()), Status::Ready(_)) {
        install(app);
    } else {
        check(app, true);
    }
}

fn install(app: &App) {
    let Some((release, file)) = state(|s| s.updates.ready.clone()) else { return };
    if release.verified(&file).is_none() {
        state(|s| {
            s.updates.ready = None;
            s.updates.told.clear();
        });
        set(app, Status::Idle);
        return check(app, true);
    }
    state(|s| s.updates.restart = true);
    let _ = slint::quit_event_loop();
}

fn switch_auto(app: &App) {
    let on = state(|s| {
        s.config.auto_update = !s.config.auto_update;
        config::save(&s.config);
        s.config.auto_update
    });
    show(app);
    if on {
        check(app, false);
    }
}

pub fn finish() {
    let (ready, restart) = state(|s| (s.updates.ready.take(), s.updates.restart));
    if let Some((release, file)) = ready {
        installer::start(&release, &file, restart);
    }
}
