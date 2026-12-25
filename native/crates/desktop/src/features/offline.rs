use crate::app::bind::bind;
use crate::app::feedback::toast;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::approvals::APPROVALS;
use crate::features::auth::{self, adopt, show_quick};
use crate::features::items::list::{refresh, show_rows_only};
use crate::features::log::LOG;
use crate::features::navigation::{folder_view, go, home, leave};
use crate::features::report::REPORT;
use crate::features::sidebar::{show_nav, show_tree};
use crate::features::team::TEAM;
use crate::features::teams::show_teams;
use crate::features::trash::TRASH;
use crate::features::{folders, moves, promo, settings};
use crate::i18n::t;
use crate::platform::keychain::Keychain;
use crate::{App, Offline};
use passtuck_api::{Again, Session};
use slint::{ComponentHandle, Timer, TimerMode};
use std::sync::Arc;
use std::time::Duration;

pub const AWAY: &str = "offline";

const SOON: Duration = Duration::from_secs(3);
const FIRST_CHECK: Duration = Duration::from_secs(5);
const NEXT_CHECK: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct OfflineState {
    pub down: bool,
    on: bool,
    probing: u32,
    sync: Timer,
    health: Timer,
}

pub fn wire(app: &App) {
    let page = app.global::<Offline>();
    bind!(app, page.on_leave, || home(app));
    bind!(app, page.on_sign_in, || auth::lock(app));
}

pub fn on() -> bool {
    state(|s| s.offline.on)
}

pub fn needs_server(place: &str) -> bool {
    on() && [TEAM, LOG, TRASH, REPORT, APPROVALS].contains(&place)
}

pub fn show_away(app: &App, place: &str) {
    leave(app);
    moves::clear(app);
    crate::features::editor::close_editor(app);
    state(|s| {
        s.forget_item();
        s.view.clear();
        s.trash = None;
        s.report = None;
    });
    app.set_find("".into());
    app.set_item("".into());
    app.global::<Offline>().set_away(place.into());
    app.set_section(AWAY.into());
    show_tree(app);
}

pub fn arrived(app: &App) -> bool {
    if app.get_section() != AWAY || on() {
        return false;
    }
    let place = app.global::<Offline>().get_away();
    go(app, &place);
    true
}

pub fn denied(app: &App) -> bool {
    let offline = on();
    if offline {
        toast(app, &t("offline.readonly"));
    }
    offline
}

pub fn look(app: &App) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let (offline, on) = (session.offline(), on());
    if offline && !on {
        lost(app);
    }
    if !offline && on {
        returned(app);
    }
    if !offline && session.take_changed() {
        sync_soon(app);
    }
}

pub fn clear(app: &App) {
    state(|s| {
        s.offline.on = false;
        s.offline.down = false;
        s.offline.sync.stop();
        s.offline.health.stop();
    });
    let page = app.global::<Offline>();
    page.set_on(false);
    page.set_back(false);
    page.set_away("".into());
}

pub fn sync_soon(app: &App) {
    let weak = app.as_weak();
    state(|s| {
        s.offline.sync.start(TimerMode::SingleShot, SOON, move || {
            let Some(app) = weak.upgrade() else { return };
            if let Some(session) = state(|s| s.session.clone()) {
                background(&app, move || session.sync(), |_, _| {});
            }
        });
    });
}

fn lost(app: &App) {
    state(|s| {
        s.offline.on = true;
        s.offline.sync.stop();
        s.vault.read_only();
    });
    app.global::<Offline>().set_on(true);
    show_nav(app);
    show_teams(app);
    show_tree(app);
    let section = app.get_section();
    if needs_server(&section) {
        show_away(app, &section);
    } else if let Some(folder) = state(|s| folder_view(s, &s.view)) {
        app.set_folder(folder);
        show_rows_only(app);
        if state(|s| s.editor.is_none()) {
            crate::features::items::detail::show_detail(app);
        }
    }
    check_later(app, FIRST_CHECK);
}

fn returned(app: &App) {
    state(|s| {
        s.offline.on = false;
        s.offline.health.stop();
        s.loading.clear();
    });
    app.global::<Offline>().set_on(false);
    app.global::<Offline>().set_back(false);
    folders::reload(app, None);
    let seen = state(|s| {
        let wanted = s.wanted();
        let shown = !s.view.is_empty();
        s.items.retain(|id, _| s.open.contains(id) || (shown && wanted.contains(id)));
        s.items.keys().cloned().collect::<Vec<_>>()
    });
    seen.iter().for_each(|id| refresh(app, id));
}

fn check_later(app: &App, wait: Duration) {
    let weak = app.as_weak();
    state(|s| {
        s.offline.health.start(TimerMode::SingleShot, wait, move || {
            if let Some(app) = weak.upgrade() {
                check(&app);
            }
        });
    });
}

fn check(app: &App) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    if session.is_copy() {
        return sign_in_again(app, session);
    }
    background(app, passtuck_api::reachable, move |app, up| {
        if up {
            session.back_online();
            look(app);
        } else {
            check_later(app, NEXT_CHECK);
        }
    });
}

fn sign_in_again(app: &App, session: Arc<Session>) {
    let (weak, epoch) = (app.as_weak(), state(|s| s.epoch));
    std::thread::spawn(move || {
        let again = session.sign_in_again();
        let _ = weak.upgrade_in_event_loop(move |app| {
            let same = state(|s| s.epoch) == epoch;
            match again {
                Again::Open(session) if same => replace(&app, *session),
                Again::Open(session) => crate::features::accounts::sign_out(Arc::new(*session)),
                Again::Offline if same => check_later(&app, NEXT_CHECK),
                Again::Password if same => app.global::<Offline>().set_back(true),
                _ => {}
            }
        });
    });
}

fn replace(app: &App, session: Session) {
    adopt(app, &session);
    state(|s| {
        s.session = Some(Arc::new(session));
        s.epoch += 1;
    });
    settings::show_photo(app);
    returned(app);
    promo::load(app);
    if app.get_section() == "settings" {
        settings::show(app);
    }
}

pub fn probe(app: &App) {
    let turn = state(|s| {
        s.offline.health.stop();
        s.offline.probing += 1;
        s.offline.probing
    });
    let (weak, known) = (app.as_weak(), app.get_known());
    let email = if known.is_empty() { app.get_email() } else { known }.trim().to_lowercase();
    std::thread::spawn(move || {
        let up = passtuck_api::reachable();
        let saved = !up && !email.is_empty() && passtuck_api::has_copy(&Keychain, &email);
        let _ = weak.upgrade_in_event_loop(move |app| {
            if app.get_signed_in() || state(|s| s.offline.probing) != turn {
                return;
            }
            let again = app.as_weak();
            state(|s| {
                s.offline.down = !up;
                if !up {
                    s.offline.health.start(TimerMode::SingleShot, NEXT_CHECK, move || {
                        if let Some(app) = again.upgrade().filter(|app| !app.get_signed_in()) {
                            probe(&app);
                        }
                    });
                }
            });
            show_saved(&app, saved);
        });
    });
}

pub fn show_saved(app: &App, saved: bool) {
    let page = app.global::<Offline>();
    let was = page.get_saved();
    page.set_saved(saved);
    if saved && !app.get_quick().is_empty() {
        app.set_quick("".into());
        app.set_opening(false);
        app.set_code("".into());
        app.set_login_error("".into());
    }
    if was && !saved && app.get_busy().is_empty() && app.get_master().is_empty() && app.get_step().is_empty() {
        show_quick(app, false);
    }
}
