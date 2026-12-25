use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::editor::close_editor;
use crate::features::items::clipboard::clear_clipboard;
use crate::features::pictures;
use crate::features::preferences::{set_theme, show_account, show_language};
use crate::features::settings;
use crate::features::team;
use crate::features::teams::enter_team;
use crate::features::{access, accounts, approvals, billing, log, mini, moves, offline, promo, recover, requests, tour};
use crate::i18n::{self, t, tf, Lang};
use crate::platform::config;
use crate::platform::keychain::Keychain;
use crate::presentation::errors;
use crate::{App, Ask, CardView, Choice, Detail, FolderView, Form, TrashView};
use passtuck_api;
use passtuck_api::{is_pin, Credentials, Failure, Session, UnlockMethod};
use passtuck_core::crypto;
use passtuck_core::vault::Vault;
use slint::{ComponentHandle, ModelRc, SharedString, TimerMode};
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

pub fn sign_in(app: &App) {
    if !app.get_busy().is_empty() {
        return;
    }
    let known = app.get_known();
    let credentials = Credentials {
        email: if known.is_empty() { app.get_email() } else { known }.trim().to_lowercase(),
        password: Zeroizing::new(app.get_master().into()),
        secret_key: Zeroizing::new(app.get_secret_key().into()),
        code: app.get_code().into(),
        without_key: state(|s| s.without_key || app.get_step() == "off"),
    };
    if credentials.email.is_empty() || credentials.password.is_empty() {
        return;
    }
    state(|s| s.without_key = credentials.without_key);
    let down = state(|s| s.offline.down);
    app.set_busy(t(if down { "auth.busyOpening" } else { "auth.busyChecking" }).into());
    app.set_login_error("".into());
    let email = credentials.email.clone();
    background(
        app,
        move || {
            let session = passtuck_api::open(&credentials, Arc::new(Keychain), down)?;
            let vault = session.vault(None)?;
            Ok::<_, Failure>((session, vault))
        },
        move |app, result| {
            app.set_busy("".into());
            match result {
                Ok((session, vault)) => signed_in(app, &email, session, vault),
                Err(e) => {
                    if e.unreachable() {
                        offline::probe(app);
                    }
                    let mut text = errors::text(&e);
                    match &e {
                        Failure::NeedSecretKey | Failure::WrongSecretKey | Failure::Crypto(crypto::Error::BadSecretKey) => {
                            app.set_step("key".into())
                        }
                        Failure::SecretKeyOff => {
                            app.set_off_text(tf("sk.offText", &[("email", &email)]).into());
                            app.set_step("off".into());
                        }
                        Failure::Code(_, code) if code == "totp_required" => {
                            app.set_step("code".into());
                            text.clear();
                        }
                        Failure::Code(_, code) if code == "invalid_totp" => app.set_code("".into()),
                        Failure::Code(_, code) if code == "invalid_credentials" => app.set_step("".into()),
                        _ => {}
                    }
                    app.set_login_error(text.into());
                }
            }
        },
    );
}

pub fn clear_login(app: &App) {
    state(|s| s.without_key = false);
    app.global::<crate::Recover>().set_notice(SharedString::default());
    for clear in [App::set_master, App::set_secret_key, App::set_code, App::set_login_error, App::set_step, App::set_email] {
        clear(app, SharedString::default());
    }
}

pub fn show_quick(app: &App, open: bool) {
    let known = app.get_known();
    let method = if known.is_empty() { UnlockMethod::Password } else { passtuck_api::unlock_method(&Keychain, &known) };
    state(|s| s.unlock = method);
    app.set_quick(
        match method {
            UnlockMethod::None => "none",
            UnlockMethod::Pin => "pin",
            UnlockMethod::Totp => "totp",
            UnlockMethod::Password => "",
        }
        .into(),
    );
    if open && method == UnlockMethod::None {
        app.set_opening(true);
        quick_unlock(app);
    }
    offline::probe(app);
}

pub fn quick_edited(app: &App) {
    let most = if app.get_quick() == "pin" { 8 } else { 6 };
    app.set_code(settings::digits(&app.get_code(), most));
}

pub fn quick_unlock(app: &App) {
    let entered = Zeroizing::new(String::from(app.get_code()));
    let method = state(|s| s.unlock);
    let ready = match method {
        UnlockMethod::None => true,
        UnlockMethod::Pin => is_pin(&entered),
        UnlockMethod::Totp => entered.len() == 6,
        UnlockMethod::Password => false,
    };
    if !ready || !app.get_busy().is_empty() {
        return;
    }
    app.set_busy(t("auth.busyOpening").into());
    app.set_login_error("".into());
    let email = String::from(app.get_known());
    let wanted = email.clone();
    background(
        app,
        move || {
            let session = passtuck_api::unlock(&email, &entered, Arc::new(Keychain))?;
            let vault = session.vault(None)?;
            Ok::<_, Failure>((session, vault))
        },
        move |app, result| {
            app.set_busy("".into());
            app.set_opening(false);
            if app.get_known() != wanted.as_str() {
                if let Ok((session, _)) = result {
                    std::thread::spawn(move || session.sign_out());
                }
                return;
            }
            app.set_code("".into());
            match result {
                Ok((session, vault)) => signed_in(app, &wanted, session, vault),
                Err(e) => {
                    let spent = matches!(&e, Failure::Code(401, code) if code == "unlock_revoked") && method != UnlockMethod::None;
                    show_quick(app, false);
                    if e.unreachable() && passtuck_api::has_copy(&Keychain, &wanted) {
                        state(|s| s.offline.down = true);
                        return offline::show_saved(app, true);
                    }
                    app.set_login_error(if spent { t("auth.unlockRevoked") } else { errors::text(&e) }.into());
                }
            }
        },
    );
}

pub fn adopt(app: &App, session: &Session) {
    if let Some(lang) = session.locale.as_deref().and_then(Lang::parse) {
        i18n::set(lang);
    }
    show_language(app);
    if !session.is_copy() {
        set_theme(app, session.theme.as_deref());
    }
    state(|s| {
        s.config.locale = i18n::current().id().into();
        if !session.is_copy() {
            s.config.theme = session.theme.clone().unwrap_or_default();
        }
        s.photo = session.photo;
    });
}

pub fn signed_in(app: &App, email: &str, session: Session, vault: Vault) {
    adopt(app, &session);
    enter(app, email, Arc::new(session), vault);
}

pub fn enter(app: &App, email: &str, session: Arc<Session>, vault: Vault) {
    clear_login(app);
    recover::clear(app);
    offline::clear(app);
    app.global::<crate::Offline>().set_saved(false);
    app.set_account(email.into());
    show_account(app, email);
    let older = state(|s| {
        s.config.remember(email);
        config::save(&s.config);
        s.unlock = session.unlock_method();
        s.session = Some(session);
        s.epoch += 1;
        s.others.iter().position(|o| o.email == email).map(|at| s.others.remove(at))
    });
    if let Some(older) = older {
        accounts::sign_out(older.session);
    }
    accounts::show(app);
    settings::show_photo(app);
    app.set_quick("".into());
    app.set_signed_in(true);
    active(app);
    enter_team(app, vault);
    promo::load(app);
    offline::look(app);
}

pub fn watch_idle(app: &App, wait: Duration) {
    let weak = app.as_weak();
    state(|s| {
        s.idle.start(TimerMode::SingleShot, wait, move || {
            let Some(app) = weak.upgrade() else { return };
            if app.get_signed_in() && state(|s| s.unlock == UnlockMethod::None) {
                return accounts::close_others(&app, false);
            }
            clear_clipboard();
            lock(&app);
        });
    });
}

pub fn active(app: &App) {
    let (open, others) = (app.get_signed_in(), state(|s| !s.others.is_empty()));
    if !open && !others {
        return state(|s| s.idle.stop());
    }
    if open {
        billing::returned(app);
    }
    match state(|s| if open && !others && s.unlock == UnlockMethod::None { 0 } else { s.config.auto_lock }) {
        0 => state(|s| s.idle.stop()),
        minutes => watch_idle(app, Duration::from_secs(u64::from(minutes) * 60)),
    }
}

pub fn lock(app: &App) {
    let session = close_account(app);
    accounts::close_others(app, true);
    show_quick(app, false);
    if let Some(session) = session {
        accounts::sign_out(session);
    }
}

pub fn close_account(app: &App) -> Option<Arc<Session>> {
    let session = state(|s| {
        s.forget_item();
        s.idle.stop();
        s.items.clear();
        s.loading.clear();
        s.open.clear();
        s.view.clear();
        s.trash = None;
        s.report = None;
        s.photo = None;
        s.vault = Vault::default();
        let session = s.session.take();
        s.epoch += u64::from(session.is_some());
        session
    });
    tour::clear(app);
    offline::clear(app);
    app.set_signed_in(false);
    app.set_photo("".into());
    pictures::forget();
    app.set_tree(ModelRc::default());
    app.set_items(ModelRc::default());
    app.set_fields(ModelRc::default());
    app.set_tags(ModelRc::default());
    app.set_teams(ModelRc::default());
    app.set_detail(Detail::default());
    app.set_card(CardView::default());
    close_editor(app);
    settings::clear(app);
    team::clear(app);
    log::clear(app);
    access::clear(app);
    approvals::clear(app);
    requests::close(app);
    mini::clear(app);
    billing::clear(app);
    promo::clear(app);
    moves::clear(app);
    app.set_notices(ModelRc::default());
    app.set_section("home".into());
    app.set_moving(false);
    app.set_form(Form::default());
    app.set_form_name("".into());
    app.set_form_groups(ModelRc::default());
    app.set_trashed(TrashView::default());
    app.set_targets(ModelRc::default());
    app.set_folder(FolderView::default());
    app.set_team(Choice::default());
    app.set_ask(Ask::default());
    for clear in [App::set_item, App::set_filter, App::set_find, App::set_error, App::set_menu, App::set_toast] {
        clear(app, SharedString::default());
    }
    session
}
