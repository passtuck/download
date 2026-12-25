use crate::app::bind::bind;
use crate::app::feedback::toast;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::auth::{active, clear_login, close_account, enter, show_quick};
use crate::features::offline;
use crate::features::preferences::show_account;
use crate::i18n::tf;
use crate::platform::config;
use crate::platform::keychain::Keychain;
use crate::presentation::models::model;
use crate::presentation::{errors, palette};
use crate::{Accounts, App, Choice};
use passtuck_api::{Failure, Session, UnlockMethod};
use slint::ComponentHandle;
use std::sync::Arc;

pub struct Open {
    pub email: String,
    pub session: Arc<Session>,
    pub photo: Option<i64>,
}

fn choice(email: &str, mark: &str) -> Choice {
    let (tile, ink) = palette::tile(email);
    Choice {
        id: email.into(),
        name: email.into(),
        letter: palette::letter(email).into(),
        tile,
        ink,
        mark: mark.into(),
        ..Choice::default()
    }
}

pub fn show(app: &App) {
    let current = app.get_account();
    let (picks, others) = state(|s| {
        let known = s.config.remembered();
        let open: Vec<&String> = s.others.iter().map(|o| &o.email).collect();
        let picks: Vec<_> = known.iter().map(|e| choice(e, "")).collect();
        let locked = known.iter().filter(|e| !open.contains(e) && current != e.as_str());
        let others: Vec<_> = open.iter().map(|e| choice(e, "open")).chain(locked.map(|e| choice(e, "locked"))).collect();
        (picks, others)
    });
    let page = app.global::<Accounts>();
    page.set_picks(model(picks));
    page.set_others(model(others));
}

pub fn sign_out(session: Arc<Session>) {
    session.stop_copying();
    std::thread::spawn(move || session.sign_out());
}

pub fn close_others(app: &App, every: bool) {
    let closed: Vec<Open> = state(|s| {
        let (closed, kept) =
            std::mem::take(&mut s.others).into_iter().partition(|o| every || o.session.unlock_method() != UnlockMethod::None);
        s.others = kept;
        closed
    });
    closed.into_iter().for_each(|o| sign_out(o.session));
    show(app);
}

pub fn revoked(app: &App, email: &str) {
    state(|s| s.others.retain(|o| o.email != email));
    show(app);
}

fn suspend(app: &App) {
    let (email, photo) = (String::from(app.get_account()), state(|s| s.photo));
    if let Some(session) = close_account(app) {
        state(|s| s.others.push(Open { email, session, photo }));
    }
}

pub fn ask(app: &App, email: &str) {
    clear_login(app);
    app.global::<Accounts>().set_choosing(false);
    show_account(app, email);
    show(app);
    show_quick(app, true);
    active(app);
}

fn choose(app: &App, picking: bool) {
    clear_login(app);
    app.set_quick("".into());
    app.set_known("".into());
    show(app);
    app.global::<Accounts>().set_choosing(picking);
    offline::probe(app);
    active(app);
}

fn add(app: &App) {
    suspend(app);
    choose(app, false);
}

fn switch(app: &App, email: &str) {
    if !app.get_busy().is_empty() {
        return;
    }
    let Some(session) = state(|s| s.others.iter().find(|o| o.email == email).map(|o| o.session.clone())) else {
        suspend(app);
        return ask(app, email);
    };
    let (wanted, target) = (email.to_string(), session.clone());
    background(
        app,
        move || session.vault(None),
        move |app, result| {
            let at = state(|s| s.others.iter().position(|o| Arc::ptr_eq(&o.session, &target)));
            let Some(at) = at else { return };
            match result {
                Ok(vault) => {
                    let open = state(|s| s.others.remove(at));
                    suspend(app);
                    state(|s| s.photo = open.photo);
                    enter(app, &open.email, open.session, vault);
                }
                Err(e @ Failure::Code(401, _)) => {
                    state(|s| s.others.remove(at));
                    suspend(app);
                    ask(app, &wanted);
                    app.set_login_error(errors::text(&e).into());
                }
                Err(e) if app.get_signed_in() => toast(app, &errors::text(&e)),
                Err(e) => app.set_login_error(errors::text(&e).into()),
            }
        },
    );
}

fn forget(app: &App, email: &str) {
    if !app.get_busy().is_empty() {
        return;
    }
    state(|s| s.others.iter().filter(|o| o.email == email).for_each(|o| o.session.stop_copying()));
    if !passtuck_api::forget(&Keychain, email) {
        return app.set_login_error(tf("err.generic", &[("status", "keychain")]).into());
    }
    let closed = state(|s| {
        s.config.forget(email);
        config::save(&s.config);
        let at = s.others.iter().position(|o| o.email == email)?;
        Some(s.others.remove(at))
    });
    if let Some(open) = closed {
        sign_out(open.session);
    }
    app.set_login_error("".into());
    show(app);
}

pub fn wire(app: &App) {
    let page = app.global::<Accounts>();
    bind!(app, page.on_switch, |email| switch(app, &email));
    bind!(app, page.on_forget, |email| forget(app, &email));
    bind!(app, page.on_add, || add(app));
    bind!(app, page.on_choose, |picking| choose(app, picking));
    show(app);
}
