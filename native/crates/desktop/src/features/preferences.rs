use crate::app::state::state;
use crate::app::tray;
use crate::features::items::detail::show_detail;
use crate::features::items::list::show_rows_only;
use crate::features::promo;
use crate::features::settings;
use crate::features::sidebar::{show_nav, show_tree};
use crate::features::updates;
use crate::i18n::{self, Lang};
use crate::platform::{config, window};
use crate::presentation::models::model;
use crate::presentation::palette;
use crate::{App, Choice, Theme, S};
use slint::{ComponentHandle, Model};

pub fn show_language(app: &App) {
    i18n::apply(&app.global::<S>());
    app.set_locale(i18n::current().id().into());
    state(|s| s.tray.as_ref().map(tray::show_language));
    updates::show(app);
}

pub fn set_theme(app: &App, theme: Option<&str>) {
    let dark = match theme {
        Some("light") => false,
        Some("dark") => true,
        _ => !window::system_is_light(app),
    };
    app.global::<Theme>().set_dark(dark);
    palette::set_light(!dark);
    let known = app.get_known();
    if !known.is_empty() {
        show_account(app, &known);
    }
    let repaint = |mut team: Choice| {
        (team.tile, team.ink) = palette::tile(&team.name);
        team
    };
    app.set_team(repaint(app.get_team()));
    app.set_teams(model(app.get_teams().iter().map(repaint).collect()));
    if app.get_signed_in() {
        show_tree(app);
        show_rows_only(app);
        show_detail(app);
    }
}

pub fn follow_system_theme(app: &App) {
    if !matches!(state(|s| s.config.theme.clone()).as_str(), "light" | "dark") {
        set_theme(app, None);
    }
}

pub fn show_account(app: &App, email: &str) {
    let (tile, ink) = palette::tile(email);
    app.set_known_letter(palette::letter(email).into());
    app.set_known_tile(tile);
    app.set_known_ink(ink);
    app.set_known(email.into());
}

pub fn set_locale(app: &App, id: &str) {
    let Some(lang) = Lang::parse(id) else { return };
    i18n::set(lang);
    settings::refresh_language(app);
    if app.get_signed_in() {
        show_nav(app);
        promo::repaint(app);
        show_tree(app);
        show_rows_only(app);
        show_detail(app);
    }
    let session = state(|s| {
        s.config.locale = id.into();
        config::save(&s.config);
        s.session.clone()
    });
    if let Some(session) = session {
        std::thread::spawn(move || session.save_locale(lang.id()));
    }
}
