use crate::app::bind::bind;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::accounts;
use crate::features::items::clipboard::copy_quietly;
use crate::features::settings::{password_problem, recovery_text, save_text, strength_of};
use crate::i18n::t;
use crate::platform::keychain::Keychain;
use crate::presentation::errors;
use crate::presentation::models::model;
use crate::{App, Recover as Page};
use passtuck_api::{Failure, Recovery};
use passtuck_core::crypto;
use slint::{ComponentHandle, ModelRc, SharedString};
use zeroize::Zeroizing;

const LINE: usize = 33;

#[derive(Default)]
pub struct RecoverState {
    job: u32,
    found: Option<Recovery>,
    code: Zeroizing<String>,
}

pub fn clear(app: &App) {
    state(|s| s.recover = RecoverState { job: s.recover.job + 1, ..RecoverState::default() });
    let page = app.global::<Page>();
    for set in
        [Page::set_step, Page::set_email, Page::set_code, Page::set_next, Page::set_repeat, Page::set_error, Page::set_strength_label]
    {
        set(&page, SharedString::default());
    }
    for set in [Page::set_saved, Page::set_copied, Page::set_busy, Page::set_without] {
        set(&page, false);
    }
    page.set_strength(0);
    page.set_lines(ModelRc::default());
}

fn start(app: &App) {
    if !app.get_busy().is_empty() {
        return;
    }
    clear(app);
    let known = app.get_known();
    let page = app.global::<Page>();
    page.set_notice("".into());
    page.set_email(if known.is_empty() { app.get_email() } else { known });
    page.set_step("key".into());
}

fn cancel(app: &App) {
    let page = app.global::<Page>();
    if page.get_busy() && page.get_step() == "password" {
        return;
    }
    clear(app);
    app.set_login_error("".into());
}

fn check(app: &App) {
    let page = app.global::<Page>();
    let (email, code) = (String::from(page.get_email()), Zeroizing::new(String::from(page.get_code())));
    if page.get_busy() || email.trim().is_empty() || code.trim().is_empty() {
        return;
    }
    if crypto::recovery_auth(&code).is_err() {
        return page.set_error(t("rec.badFormat").into());
    }
    page.set_error("".into());
    page.set_busy(true);
    let job = state(|s| s.recover.job);
    background(
        app,
        move || passtuck_api::recover(&email, &code),
        move |app, result| {
            if state(|s| s.recover.job) != job {
                return;
            }
            let page = app.global::<Page>();
            page.set_busy(false);
            match result {
                Ok(found) => {
                    page.set_email(found.email().into());
                    page.set_code("".into());
                    state(|s| s.recover.found = Some(found));
                    page.set_step("password".into());
                }
                Err(e) => page.set_error(errors::text(&e).into()),
            }
        },
    );
}

fn edited(app: &App) {
    let page = app.global::<Page>();
    let (level, label) = strength_of(&page.get_next());
    page.set_strength(level);
    page.set_strength_label(label.into());
}

fn save(app: &App) {
    let page = app.global::<Page>();
    let next = Zeroizing::new(String::from(page.get_next()));
    if page.get_busy() || next.is_empty() {
        return;
    }
    if let Some(text) = password_problem(&next, &page.get_repeat(), "auth.mismatch") {
        return page.set_error(text.into());
    }
    let Some(mut found) = state(|s| s.recover.found.take()) else { return };
    page.set_error("".into());
    page.set_busy(true);
    let without = page.get_without();
    background(
        app,
        move || {
            let result = found.finish(&next, &Keychain, without);
            (found, result)
        },
        |app, (found, result)| {
            let page = app.global::<Page>();
            page.set_busy(false);
            match result {
                Ok(code) => {
                    accounts::revoked(app, found.email());
                    page.set_lines(model(code.as_bytes().chunks(LINE).map(|l| String::from_utf8_lossy(l).as_ref().into()).collect()));
                    page.set_next("".into());
                    page.set_repeat("".into());
                    page.set_strength(0);
                    state(|s| s.recover.code = code);
                    page.set_step("saved".into());
                }
                Err(e) => {
                    page.set_without(page.get_without() || matches!(e, Failure::SecretKeyOff));
                    page.set_error(errors::text(&e).into());
                    state(|s| s.recover.found = Some(found));
                }
            }
        },
    );
}

fn copy(app: &App) {
    if copy_quietly(app, state(|s| s.recover.code.to_string())) {
        let page = app.global::<Page>();
        page.set_copied(true);
        page.set_saved(true);
    }
}

fn download(app: &App) {
    let text = recovery_text(&app.global::<Page>().get_email(), &state(|s| s.recover.code.clone()));
    save_text(app, "passtuck-recovery-key.txt".into(), "txt", text, |app| app.global::<Page>().set_saved(true));
}

fn done(app: &App) {
    let page = app.global::<Page>();
    if page.get_step() != "saved" || !page.get_saved() {
        return;
    }
    let email = String::from(page.get_email());
    clear(app);
    accounts::ask(app, &email);
    page.set_notice(t("rec.success").into());
}

pub fn wire(app: &App) {
    let page = app.global::<Page>();
    bind!(app, page.on_start, || start(app));
    bind!(app, page.on_cancel, || cancel(app));
    bind!(app, page.on_check, || check(app));
    bind!(app, page.on_edited, || edited(app));
    bind!(app, page.on_save, || save(app));
    bind!(app, page.on_copy, || copy(app));
    bind!(app, page.on_download, || download(app));
    bind!(app, page.on_done, || done(app));
}
