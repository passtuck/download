use super::run;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::pictures::person_key;
use crate::i18n::{t, tf};
use crate::platform::browser;
use crate::presentation::errors;
use crate::presentation::picture::{Cropper, VIEW};
use crate::{App, Settings};
use passtuck_api::{Session, Telegram};
use slint::{ComponentHandle, Image, TimerMode};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const MAX_PHOTO: u64 = 10 * 1024 * 1024;

const KINDS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

pub fn show_photo(app: &App) {
    let key = state(|s| s.session.as_ref().map(|x| person_key(x.user_id(), s.photo)));
    app.set_photo(key.unwrap_or_default().into());
}

pub fn clear_profile(app: &App) {
    let page = app.global::<Settings>();
    page.set_cropping(false);
    page.set_logo(false);
    page.set_photo_view(Image::default());
    page.set_place_of_status("".into());
    page.set_tg_code("".into());
    state(|s| {
        s.cropper = None;
        s.photo_job += 1;
        s.telegram_link = None;
        s.telegram.stop();
    });
}

pub fn choose_logo(app: &App) {
    app.global::<Settings>().set_logo(true);
    choose_photo(app);
}

pub fn remove_logo(app: &App) {
    let Some(team) = state(|s| s.session.as_ref().map(|_| s.vault.org.id.clone())) else { return };
    app.global::<Settings>().set_place_of_status("photo".into());
    run(app, move |session| session.remove_logo(&team), |app, ()| folders::reload(app, None));
}

pub fn choose_photo(app: &App) {
    if app.global::<Settings>().get_busy() {
        return;
    }
    let (weak, job) = (app.as_weak(), state(|s| s.photo_job));
    let ask = rfd::AsyncFileDialog::new().add_filter(KINDS.map(|k| format!(".{k}")).join(", "), &KINDS).pick_file();
    let _ = slint::spawn_local(async move {
        let (Some(file), Some(app)) = (ask.await, weak.upgrade()) else { return };
        if state(|s| s.photo_job) == job {
            read_photo(&app, file.path().into());
        }
    });
}

pub fn read_photo(app: &App, path: PathBuf) {
    let page = app.global::<Settings>();
    page.set_error("".into());
    page.set_message("".into());
    page.set_place_of_status("photo".into());
    let job = state(|s| s.photo_job);
    background(
        app,
        move || {
            let mut bytes = Vec::new();
            let read = File::open(path).and_then(|f| f.take(MAX_PHOTO + 1).read_to_end(&mut bytes));
            match read {
                Ok(n) if n as u64 > MAX_PHOTO => Err("set.avatarTooBig"),
                Ok(_) => Cropper::open(&bytes).ok_or("set.avatarBadFile"),
                Err(_) => Err("set.avatarBadFile"),
            }
        },
        move |app, result| {
            if state(|s| s.photo_job) != job {
                return;
            }
            let page = app.global::<Settings>();
            match result {
                Ok(mut cropper) => {
                    if page.get_logo() {
                        cropper.round = VIEW * 0.22;
                    }
                    state(|s| s.cropper = Some(cropper));
                    page.set_photo_zoom(1.);
                    page.set_cropping(true);
                    draw(app);
                }
                Err(key) => page.set_error(t(key).into()),
            }
        },
    );
}

fn draw(app: &App) {
    let side = (VIEW * app.window().scale_factor()).round() as u32;
    if let Some(view) = state(|s| s.cropper.as_ref().map(|c| c.view(side))) {
        app.global::<Settings>().set_photo_view(view);
    }
}

fn change(app: &App, f: impl FnOnce(&mut Cropper)) {
    if app.global::<Settings>().get_busy() {
        return;
    }
    state(|s| s.cropper.as_mut().map(f));
    draw(app);
}

pub fn grab_photo(app: &App) {
    change(app, Cropper::grab);
}

pub fn drag_photo(app: &App, x: f32, y: f32) {
    change(app, |c| c.drag(x, y));
}

pub fn zoom_photo(app: &App, zoom: f32) {
    change(app, |c| c.zoom(zoom));
    app.global::<Settings>().set_photo_zoom(zoom);
}

pub fn cancel_photo(app: &App) {
    let page = app.global::<Settings>();
    if page.get_busy() {
        return;
    }
    page.set_cropping(false);
    page.set_photo_view(Image::default());
    page.set_error("".into());
    state(|s| s.cropper = None);
}

pub fn save_photo(app: &App) {
    let page = app.global::<Settings>();
    if page.get_busy() {
        return;
    }
    let Some(image) = state(|s| s.cropper.as_ref().map(Cropper::save)) else { return };
    let Some(image) = image else { return page.set_error(t("err.invalid_image").into()) };
    if page.get_logo() {
        let team = state(|s| s.vault.org.id.clone());
        return run(
            app,
            move |session| session.save_logo(&team, &image),
            |app, ()| {
                cancel_photo(app);
                folders::reload(app, None);
            },
        );
    }
    run(
        app,
        move |session| session.save_photo(&image),
        |app, version| {
            cancel_photo(app);
            state(|s| s.photo = version);
            show_photo(app);
        },
    );
}

pub fn remove_photo(app: &App) {
    app.global::<Settings>().set_place_of_status("photo".into());
    run(app, Session::remove_photo, |app, ()| {
        state(|s| s.photo = None);
        show_photo(app);
    });
}

pub fn show_telegram(app: &App, now: &Telegram) {
    let page = app.global::<Settings>();
    page.set_tg_shown(now.available);
    page.set_tg_linked(now.linked);
    let name = now.username.as_deref().filter(|n| !n.is_empty()).map(|n| format!("@{n}"));
    let known = name.into_iter().chain(now.phone.clone()).collect::<Vec<_>>().join(" · ");
    let text = match (now.linked, known.is_empty()) {
        (false, _) => t("tg.hint"),
        (true, true) => t("tg.linkedHint"),
        (true, false) => known,
    };
    page.set_tg_text(text.into());
    page.set_tg_hint(tf("tg.codeHint", &[("bot", &format!("@{}", now.bot))]).into());
    if now.linked {
        page.set_tg_code("".into());
        state(|s| {
            s.telegram_link = None;
            s.telegram.stop();
        });
    }
}

pub(super) fn load_telegram(app: &App) {
    let page = app.global::<Settings>();
    page.set_tg_shown(false);
    page.set_place_of_status("telegram".into());
    run(app, Session::telegram, |app, now| show_telegram(app, &now));
}

pub fn connect_telegram(app: &App) {
    app.global::<Settings>().set_place_of_status("telegram".into());
    run(app, Session::link_telegram, |app, link| {
        if app.global::<Settings>().get_section() != "profile" {
            return;
        }
        app.global::<Settings>().set_tg_code(link.code.as_str().into());
        let weak = app.as_weak();
        state(|s| {
            s.telegram_link = Some(link.url);
            s.telegram.start(TimerMode::Repeated, Duration::from_secs(3), move || {
                if let Some(app) = weak.upgrade() {
                    check_telegram(&app);
                }
            });
        });
        open_telegram(app);
    });
}

fn check_telegram(app: &App) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || session.telegram(),
        move |app, result| {
            let waiting =
                state(|s| s.telegram_link.is_some() && s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())));
            if let (true, Ok(now)) = (waiting, result) {
                if now.linked {
                    show_telegram(app, &now);
                }
            }
        },
    );
}

pub fn open_telegram(app: &App) {
    let Some(url) = state(|s| s.telegram_link.clone()) else { return };
    if !browser::open(&url) {
        app.global::<Settings>().set_error(errors::text(&passtuck_api::Failure::Network).into());
    }
}

pub fn unlink_telegram(app: &App) {
    app.global::<Settings>().set_place_of_status("telegram".into());
    run(
        app,
        |session| {
            session.unlink_telegram()?;
            session.telegram()
        },
        |app, now| {
            show_telegram(app, &now);
            app.global::<Settings>().set_message(t("tg.unlinked").into());
        },
    );
}
