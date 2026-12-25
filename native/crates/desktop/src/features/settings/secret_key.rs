use super::{reset, run, show_protection};
use crate::app::state::state;
use crate::i18n::{t, tf};
use crate::presentation::models::model;
use crate::{App, Settings};
use passtuck_api::Session;
use slint::{ComponentHandle, SharedString};
use std::sync::Arc;
use zeroize::Zeroizing;

const FIRST_DESKTOP: [u32; 3] = [1, 0, 3];

const TAIL: usize = 4;

fn outdated(agent: &str) -> bool {
    let Some((_, rest)) = agent.split_once("Passtuck/") else { return false };
    let version = rest.split(|c: char| !c.is_ascii_digit() && c != '.').next().unwrap_or_default();
    let parts: Vec<u32> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    parts.len() >= 3 && parts[..3] < FIRST_DESKTOP[..]
}

pub fn forget_key(page: &Settings) {
    page.set_step(0);
    page.set_old_desktop(false);
    page.set_about_key(false);
    state(|s| s.prepared = None);
}

fn step(app: &App, n: i32) {
    let page = app.global::<Settings>();
    page.set_step(n);
    page.set_step_text(tf("sk.step", &[("n", &n.to_string())]).into());
    page.set_code("".into());
    page.set_error("".into());
}

pub fn start_key(app: &App) {
    step(app, 1);
    let Some(session) = state(|s| s.session.clone()) else { return };
    crate::app::tasks::background(
        app,
        move || session.devices().is_ok_and(|all| all.iter().any(|d| outdated(d.user_agent.as_deref().unwrap_or_default()))),
        |app, old| {
            let page = app.global::<Settings>();
            page.set_old_desktop(old && page.get_step() == 1);
        },
    );
}

pub fn show_key(app: &App, key: &str) {
    let groups = key.split('-').enumerate().map(|(n, g)| SharedString::from(if n == 0 { g.into() } else { format!("-{g}") }));
    app.global::<Settings>().set_secrets(model(groups.collect()));
}

pub fn key_back(app: &App) {
    step(app, 2);
}

pub fn key_next(app: &App) {
    let page = app.global::<Settings>();
    if page.get_busy() {
        return;
    }
    match page.get_step() {
        1 => {
            let password = Zeroizing::new(String::from(page.get_current()));
            if password.is_empty() {
                return;
            }
            run(
                app,
                move |session| session.prepare_secret_key(&password),
                |app, prepared| {
                    app.global::<Settings>().set_current("".into());
                    show_key(app, &prepared.key);
                    state(|s| s.prepared = Some(Arc::new(prepared)));
                    step(app, 2);
                },
            );
        }
        2 if page.get_saved() => step(app, 3),
        3 => {
            let Some(prepared) = state(|s| s.prepared.clone()) else { return };
            let tail = page.get_code().trim().to_uppercase();
            if tail.chars().count() != TAIL || !prepared.key.ends_with(&tail) {
                return page.set_error(t("sk.tailWrong").into());
            }
            run(
                app,
                move |session| turn_on(session, &prepared),
                |app, now| {
                    reset(app);
                    show_protection(app, &now);
                    let page = app.global::<Settings>();
                    page.set_about_key(true);
                    page.set_message(t("sk.enabled").into());
                },
            );
        }
        _ => {}
    }
}

fn turn_on(session: &Session, prepared: &passtuck_api::PreparedKey) -> passtuck_api::Result<passtuck_api::Protection> {
    session.enable_secret_key(prepared)?;
    session.protection()
}

#[cfg(test)]
mod tests {
    use super::outdated;

    #[test]
    fn spots_apps_without_the_secret_key() {
        assert!(outdated("Mozilla/5.0 Passtuck/1.0.2 Electron/30"));
        assert!(!outdated("Mozilla/5.0 Passtuck/1.0.3 Electron/30"));
        assert!(!outdated("Passtuck/1.0.12"));
        assert!(!outdated("PasstuckNative/0.1.0 (Windows)"));
        assert!(!outdated("Mozilla/5.0 Chrome/120.0.0"));
    }
}
