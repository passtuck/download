use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::access;
use crate::features::billing;
use crate::features::editor::close_editor;
use crate::features::gate;
use crate::features::mini;
use crate::features::moves;
use crate::features::navigation::leave;
use crate::features::pictures::team_key;
use crate::features::sidebar::{show_nav, show_tree};
use crate::features::team;
use crate::presentation::models::model;
use crate::presentation::{errors, palette};
use crate::{App, Choice, Form};
use passtuck_api::Failure;
use passtuck_core::vault::{Org, Vault};
use std::sync::Arc;

pub fn show_teams(app: &App) {
    let choice = |org: &Org, current: &str| {
        let (tile, ink) = palette::tile(&org.name);
        Choice {
            id: org.id.as_str().into(),
            name: org.name.as_str().into(),
            letter: palette::letter(&org.name).into(),
            tile,
            ink,
            picture: team_key(&org.id, org.avatar_version).into(),
            current: org.id == current,
            ..Choice::default()
        }
    };
    let (team, teams) = state(|s| {
        let org = &s.vault.org;
        let same = |o: &Org| if o.id == org.id { choice(org, &org.id) } else { choice(o, &org.id) };
        (choice(org, &org.id), s.vault.orgs.iter().map(same).collect())
    });
    app.set_team(team);
    billing::show_badge(app);
    app.set_teams(model(teams));
}

pub fn enter_team(app: &App, vault: Vault) {
    leave(app);
    moves::clear(app);
    mini::clear(app);
    billing::clear(app);
    access::clear(app);
    close_editor(app);
    state(|s| {
        s.forget_item();
        s.items.clear();
        s.loading.clear();
        s.open.clear();
        s.view.clear();
        s.report = None;
        s.vault = vault;
    });
    show_teams(app);
    team::hand_out_keys();
    app.set_find("".into());
    gate::rest(app);
    show_nav(app);
    show_tree(app);
}

pub fn create_team(app: &App, name: String) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || {
            let id = session.new_team(&name)?;
            session.vault(Some(&id))
        },
        move |app, result| {
            if !state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            match result {
                Ok(vault) => {
                    app.set_form(Form::default());
                    enter_team(app, vault);
                }
                Err(e) => {
                    let mut form = app.get_form();
                    form.busy = false;
                    app.set_form(form);
                    if matches!(e, Failure::Code(401, _)) {
                        failed(app, &e);
                    } else {
                        toast(app, &errors::text(&e));
                    }
                }
            }
        },
    );
}

pub fn pick_team(app: &App, id: &str) {
    let found = state(|s| (s.vault.org.id != id).then(|| s.session.clone()).flatten());
    let Some(session) = found else { return };
    let id = id.to_string();
    background(
        app,
        move || session.vault(Some(&id)),
        |app, result| match result {
            Ok(vault) if app.get_signed_in() => enter_team(app, vault),
            Ok(_) => {}
            Err(e) => {
                toast(app, &errors::text(&e));
            }
        },
    );
}
