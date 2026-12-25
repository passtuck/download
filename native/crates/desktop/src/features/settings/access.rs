use super::{forget_key, run, show_key, start_key};
use crate::app::feedback::toast;
use crate::app::state::state;
use crate::features::auth;
use crate::features::folders;
use crate::features::gate::{self, GATE};
use crate::features::items::clipboard::copy;
use crate::i18n::{plural, t, tf};
use crate::platform::{config, print, window};
use crate::presentation::models::model;
use crate::presentation::{dates, qr};
use crate::{App, Choice, Settings};
use passtuck_api::{Protection, Session};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString};
use std::sync::Arc;
use zeroize::Zeroizing;

const WAITS: [u32; 7] = [1, 5, 15, 30, 60, 240, 0];
const POLICIES: [&str; 2] = ["always", "new_ip"];

pub fn clear(page: &Settings) {
    for set in [Settings::set_mode, Settings::set_code, Settings::set_manual] {
        set(page, SharedString::default());
    }
    page.set_qr(Image::default());
    page.set_secrets(ModelRc::default());
    page.set_saved(false);
    page.set_known(false);
    page.set_totp(false);
    forget_key(page);
}

pub fn show_waits(app: &App) {
    let page = app.global::<Settings>();
    let minutes = state(|s| s.config.auto_lock);
    let name = |m: u32| match m {
        0 => t("set.autoLockNever"),
        60.. => plural("dur.hours", (m / 60) as i32),
        _ => plural("dur.minutes", m as i32),
    };
    page.set_waits(model(WAITS.iter().map(|m| Choice { name: name(*m).into(), ..Choice::default() }).collect()));
    page.set_wait(WAITS.iter().position(|m| *m == minutes).unwrap_or(1) as i32);
    let hint = if minutes == 0 { t("set.autoLockNeverHint") } else { tf("set.autoLockHint", &[("minutes", &minutes.to_string())]) };
    page.set_wait_hint(hint.into());
}

pub fn pick_wait(app: &App, n: i32) {
    state(|s| {
        s.config.auto_lock = WAITS[n as usize];
        config::save(&s.config);
    });
    auth::active(app);
    show_waits(app);
}

pub(super) fn show_protection(app: &App, now: &Protection) {
    let page = app.global::<Settings>();
    page.set_known(true);
    page.set_totp(now.two_factor_enabled);
    page.set_policy(i32::from(now.totp_policy == POLICIES[1]));
    page.set_codes_left(tf("bc.left", &[("count", &now.backup_codes_left.to_string())]).into());
    page.set_few_codes(now.backup_codes_left <= 2);
    let created = now.recovery_created_at.as_deref().map(|d| tf("rk.created", &[("date", &dates::day(d))]));
    page.set_recovery(created.unwrap_or_default().into());
    page.set_key_on(now.secret_key);
    page.set_key_offered(now.secret_key_offered);
}

pub fn load_protection(app: &App) {
    run(app, Session::protection, |app, now| show_protection(app, &now));
}

pub fn pick_policy(app: &App, n: i32) {
    let policy = POLICIES[n as usize];
    run(
        app,
        move |session| session.save_totp_policy(policy),
        move |app, ()| {
            let page = app.global::<Settings>();
            page.set_policy(n);
            page.set_message(t("set.saved").into());
        },
    );
}

pub(super) fn reset(app: &App) {
    let page = app.global::<Settings>();
    for set in
        [Settings::set_mode, Settings::set_code, Settings::set_manual, Settings::set_current, Settings::set_error, Settings::set_message]
    {
        set(&page, SharedString::default());
    }
    page.set_qr(Image::default());
    page.set_secrets(ModelRc::default());
    page.set_saved(false);
    forget_key(&page);
}

pub fn cancel(app: &App) {
    let enabled = app.global::<Settings>().get_mode() == "codes";
    reset(app);
    if enabled {
        load_protection(app);
    }
}

pub fn begin(app: &App, mode: &str) {
    reset(app);
    app.global::<Settings>().set_about_key(mode.starts_with("key"));
    if mode == "key" {
        return start_key(app);
    }
    if mode != "setup" {
        return app.global::<Settings>().set_mode(mode.into());
    }
    run(app, Session::start_totp, |app, setup| {
        let page = app.global::<Settings>();
        page.set_qr(qr::image(&setup.otpauth));
        page.set_manual(setup.secret.as_str().into());
        page.set_mode("setup".into());
    });
}

fn show_secrets(app: &App, mode: &str, secrets: Vec<String>) {
    reset(app);
    let page = app.global::<Settings>();
    page.set_secrets(model(secrets.into_iter().map(SharedString::from).collect()));
    page.set_mode(mode.into());
}

pub fn submit(app: &App) {
    let page = app.global::<Settings>();
    if page.get_busy() {
        return;
    }
    let mode = page.get_mode();
    let password = Zeroizing::new(String::from(page.get_current()));
    let code: String = page.get_code().chars().filter(char::is_ascii_digit).collect();
    let coded = mode == "setup" || mode == "disable";
    if coded && code.len() != 6 {
        return page.set_error(t("err.invalid_totp").into());
    }
    if mode != "setup" && password.is_empty() {
        return;
    }
    match mode.as_str() {
        "setup" => run(app, move |session| session.enable_totp(&code), |app, codes| show_secrets(app, "codes", codes)),
        "disable" => run(
            app,
            move |session| {
                session.disable_totp(&password, &code)?;
                session.protection()
            },
            |app, now| {
                reset(app);
                show_protection(app, &now);
                app.global::<Settings>().set_message(t("set.tfaDisabled").into());
            },
        ),
        "backup" => run(app, move |session| session.new_backup_codes(&password), |app, codes| show_secrets(app, "backup-codes", codes)),
        "key-show" => run(
            app,
            move |session| {
                let key = session.reveal_secret_key(&password)?;
                let link = session.secret_key_link(&key);
                Ok((key, link))
            },
            |app, (key, link)| {
                reset(app);
                let page = app.global::<Settings>();
                page.set_about_key(true);
                page.set_qr(qr::image(&link));
                page.set_mode("key-shown".into());
                show_key(app, &key);
            },
        ),
        "key-off" => run(
            app,
            move |session| {
                session.disable_secret_key(&password)?;
                session.protection()
            },
            |app, now| {
                reset(app);
                show_protection(app, &now);
                let page = app.global::<Settings>();
                page.set_about_key(true);
                page.set_message(t("sk.disabled").into());
            },
        ),
        "recovery" => run(
            app,
            move |session| session.new_recovery_key(&password),
            |app, code| show_secrets(app, "recovery-key", vec![code.to_string()]),
        ),
        _ => {}
    }
}

pub fn done(app: &App) {
    reset(app);
    if gate::closed() {
        folders::reload(app, None);
    }
    if app.get_section() == GATE {
        return;
    }
    load_protection(app);
}

fn secrets(app: &App) -> Zeroizing<String> {
    let page = app.global::<Settings>();
    let between = if page.get_about_key() { "" } else { "\n" };
    Zeroizing::new(page.get_secrets().iter().map(String::from).collect::<Vec<_>>().join(between))
}

fn sheet(app: &App) -> (&'static str, &'static str, String, Zeroizing<String>) {
    let page = app.global::<Settings>();
    let (label, prefix, name) = match () {
        _ if page.get_about_key() => ("sk.title", "sk", "passtuck-secret-key.txt"),
        _ if page.get_mode() == "recovery-key" => ("rk.title", "rk", "passtuck-recovery-key.txt"),
        _ => ("bc.title", "bc", "passtuck-backup-codes.txt"),
    };
    let (title, text) = file(prefix, &app.get_account(), &secrets(app));
    (label, name, title, text)
}

fn file(prefix: &str, account: &str, values: &str) -> (String, Zeroizing<String>) {
    let (title, hint) = match prefix {
        "sk" => (t("sk.fileTitle"), t("sk.fileHint")),
        "rk" => (t("rk.fileTitle"), t("rk.fileHint")),
        _ => (t("bc.fileTitle"), t("bc.fileHint")),
    };
    let title = title.replace("{app}", "Passtuck");
    let (who, when) = (t("rk.fileAccount"), t("rk.fileCreated"));
    let text = format!("{title}\n{who}: {account}\n{when}: {}\n\n{values}\n\n{hint}\n", dates::now());
    (title, Zeroizing::new(text))
}

pub fn recovery_text(account: &str, code: &str) -> Zeroizing<String> {
    file("rk", account, code).1
}

pub fn print_secrets(app: &App) {
    let (_, _, title, text) = sheet(app);
    print::print(window::handle(app), title, text);
    app.global::<Settings>().set_saved(true);
}

pub fn copy_secrets(app: &App) {
    let label = t(sheet(app).0);
    copy(app, secrets(app).to_string(), &label);
    app.global::<Settings>().set_saved(true);
}

pub fn save_secrets(app: &App) {
    let (_, name, _, text) = sheet(app);
    save_text(app, name.into(), "txt", text, |app| app.global::<Settings>().set_saved(true));
}

pub fn save_text(app: &App, name: String, kind: &str, text: Zeroizing<String>, done: impl FnOnce(&App) + 'static) {
    #[cfg(feature = "bench")]
    if let Some(dir) = std::env::var_os("PASSTUCK_BENCH_SAVE") {
        std::fs::write(std::path::Path::new(&dir).join(&name), text.as_bytes()).unwrap();
        return done(app);
    }
    let owner = state(|s| s.session.as_ref().map(Arc::downgrade));
    let weak = app.as_weak();
    let ask = rfd::AsyncFileDialog::new().set_file_name(name).add_filter(kind.to_uppercase(), &[kind]).save_file();
    let _ = slint::spawn_local(async move {
        let Some(file) = ask.await else { return };
        let Some(app) = weak.upgrade() else { return };
        let session = state(|s| s.session.as_ref().map(Arc::as_ptr));
        if session != owner.map(|o| o.as_ptr()) {
            return;
        }
        match std::fs::write(file.path(), text.as_bytes()) {
            Ok(()) => done(&app),
            Err(e) => toast(&app, &tf("err.generic", &[("status", &e.to_string())])),
        }
    });
}
