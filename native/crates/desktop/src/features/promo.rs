use crate::app::bind::bind;
use crate::app::feedback::failed;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::billing::PRICING;
use crate::i18n::{t, tf};
use crate::platform::{browser, clipboard};
use crate::presentation::errors;
use crate::{App, Ask, Promo as Page};
use passtuck_api::{Failure, Session};
use passtuck_core::billing::Promo;
use slint::{ComponentHandle, TimerMode};
use std::sync::{Arc, Weak};
use std::time::Duration;

const COPIED: Duration = Duration::from_millis(1600);

fn plain(code: &str) -> bool {
    !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn same(owner: &Weak<Session>) -> bool {
    state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())))
}

fn show(app: &App, promo: Option<&Promo>) {
    let page = app.global::<Page>();
    let Some(promo) = promo.filter(|p| plain(&p.code)) else {
        page.set_code("".into());
        page.set_shown(false);
        return;
    };
    let percent = promo.percent.to_string();
    let plan = match promo.plan.as_str() {
        "pro" => t("plan.pro"),
        "agency" => t("plan.agency"),
        _ => String::new(),
    };
    page.set_code(promo.code.as_str().into());
    page.set_badge(tf("promo.badge", &[("percent", &percent)]).into());
    page.set_percent(format!("−{percent}%").into());
    page.set_scope(if plan.is_empty() { t("promo.forAny") } else { tf("promo.forPlan", &[("plan", &plan)]) }.into());
    page.set_note(t(if promo.story.is_empty() { "promo.onceRoot" } else { "promo.once" }).into());
}

pub fn repaint(app: &App) {
    let promo = state(|s| s.promo.clone());
    show(app, promo.as_ref());
}

pub fn clear(app: &App) {
    state(|s| {
        s.promo = None;
        s.promo_copied.stop();
    });
    let page = app.global::<Page>();
    page.set_error("".into());
    page.set_copied(false);
    show(app, None);
}

pub fn load(app: &App) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || session.promo(),
        move |app, result| {
            let Ok(promo) = result else { return };
            if same(&owner) {
                state(|s| s.promo = promo);
                repaint(app);
            }
        },
    );
}

fn copy(app: &App) {
    let page = app.global::<Page>();
    if !clipboard::put(&page.get_code()) {
        return page.set_error(t("ws.copyFailed").into());
    }
    page.set_copied(true);
    let weak = app.as_weak();
    state(|s| {
        s.promo_copied.start(TimerMode::SingleShot, COPIED, move || {
            if let Some(app) = weak.upgrade() {
                app.global::<Page>().set_copied(false);
            }
        });
    });
}

fn ask(app: &App) {
    let code = app.global::<Page>().get_code();
    app.set_ask(Ask {
        shown: true,
        title: t("confirm.title").into(),
        text: tf("promo.declineConfirm", &[("code", &code)]).into(),
        action: t("promo.decline").into(),
        kind: "promo".into(),
        id: code,
        ..Ask::default()
    });
}

pub fn decline(app: &App) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let owner = Arc::downgrade(&session);
    app.global::<Page>().set_error("".into());
    background(
        app,
        move || session.decline_promo(),
        move |app, result| {
            if !same(&owner) {
                return;
            }
            match result {
                Ok(()) => {
                    clear(app);
                    load(app);
                }
                Err(e @ Failure::Code(401, _)) => failed(app, &e),
                Err(e) => app.global::<Page>().set_error(errors::text(&e).into()),
            }
        },
    );
}

pub fn wire(app: &App) {
    let page = app.global::<Page>();
    bind!(app, page.on_copy, || copy(app));
    bind!(app, page.on_decline, || ask(app));
    bind!(app, page.on_use, || browser::open(&format!("{PRICING}?promo={}", app.global::<Page>().get_code())));
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn only_plain_codes_reach_the_link() {
        assert!(plain("STORY-20"));
        for bad in ["", "A&b=1", "A B", "A#x", "КОД"] {
            assert!(!plain(bad), "{bad}");
        }
    }
}
