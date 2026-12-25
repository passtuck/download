use crate::app::bind::bind;
use crate::app::feedback::failed;
use crate::app::state::{state, State};
use crate::app::tasks::background;
use crate::features::billing;
use crate::features::folders;
use crate::features::navigation::home;
use crate::features::settings as account;
use crate::i18n::{plural, t};
use crate::presentation::errors;
use crate::{App, Team};
use passtuck_api::{Failure, OrgAccess, Role, RoleChange, Session, Team as TeamData};
use passtuck_core::vault::Gate;
use slint::{ComponentHandle, ModelRc, SharedString};
use std::collections::HashMap;
use std::sync::Arc;

mod leaver;
mod members;
mod roles;
mod settings;
pub use leaver::*;
pub use members::*;
pub use roles::*;
pub use settings::*;

pub const TEAM: &str = "team";

#[derive(Default)]
pub struct TeamState {
    data: TeamData,
    options: Vec<String>,
    drafts: HashMap<String, RoleChange>,
    queue: HashMap<String, RoleChange>,
    sending: bool,
    renaming: Option<(String, String)>,
    leaver: passtuck_api::Leaver,
}

pub fn access(s: &State) -> Option<(Arc<Session>, OrgAccess)> {
    if s.vault.org.id.is_empty() || s.vault.gate != Gate::Open {
        return None;
    }
    let folders = s.vault.folders.iter().filter_map(|f| Some((f.id.clone(), f.key.clone()?))).collect();
    Some((s.session.clone()?, OrgAccess { id: s.vault.org.id.clone(), key: s.vault.org_key.clone(), folders }))
}

pub fn hand_out_keys() {
    if let Some((session, team)) = state(|s| access(s)) {
        std::thread::spawn(move || session.hand_out_keys(&team));
    }
}

pub fn role_name(role: Option<&Role>) -> String {
    match role {
        Some(Role { name, preset: Some(preset), .. }) if name.is_empty() => t(&format!("role.{preset}")),
        Some(role) => role.name.clone(),
        None => "—".into(),
    }
}

pub fn clear(app: &App) {
    state(|s| s.team = None);
    let page = app.global::<Team>();
    let texts = [Team::set_error, Team::set_message, Team::set_problem, Team::set_add_email, Team::set_new_role, Team::set_leaver_error];
    texts.iter().for_each(|set| set(&page, SharedString::default()));
    page.set_loaded(false);
    page.set_busy(false);
    page.set_leaving(false);
    page.set_active(0);
    page.set_members(ModelRc::default());
    page.set_invites(ModelRc::default());
    page.set_former(ModelRc::default());
    page.set_roles(ModelRc::default());
    page.set_leaver_rows(ModelRc::default());
    page.set_role_options(ModelRc::default());
    page.set_assign_options(ModelRc::default());
}

pub fn leave(app: &App) {
    if app.get_section() != TEAM {
        return;
    }
    commit_all(app);
    account::clear(app);
    clear(app);
}

pub fn show(app: &App) {
    home(app);
    account::clear(app);
    clear(app);
    state(|s| s.team = Some(TeamState::default()));
    fill(app);
    show_team(app);
    let first = if app.global::<Team>().get_can_settings() { "settings" } else { "members" };
    app.global::<Team>().set_tab(first.into());
    app.set_section(TEAM.into());
    load(app);
}

pub fn open_tab(app: &App, tab: &str) {
    commit_all(app);
    app.global::<Team>().set_tab(tab.into());
    if tab == "plan" {
        billing::open(app);
    }
}

pub fn show_team(app: &App) {
    let org = state(|s| s.vault.org.clone());
    let page = app.global::<Team>();
    page.set_team_name(org.name.as_str().into());
    page.set_owner(org.role == "owner");
    page.set_can_settings(org.can("team.settings"));
    page.set_can_add(org.can("members.add"));
    page.set_can_roles(org.can("roles.manage"));
    page.set_can_folders(org.can("roles.manage") || org.can("access.manage"));
    show_facts(app, &org);
    billing::show(app);
    if page.get_tab() == "plan" && !page.get_owner() {
        page.set_tab("members".into());
    }
    if page.get_tab() == "settings" && !page.get_can_settings() {
        page.set_tab("members".into());
    }
    if page.get_loaded() {
        show_members(app);
        show_roles(app);
    }
}

pub fn load(app: &App) {
    run(app, |_, _| Ok(()), |_, ()| {});
}

fn arrived(app: &App, data: TeamData) {
    let page = app.global::<Team>();
    let active = data.members.iter().filter(|m| m.status == "active").count() as i32;
    let kept = state(|s| {
        let team = s.team.as_mut()?;
        let chosen = team.options.get(page.get_add_role() as usize).filter(|id| data.roles.iter().any(|r| r.id == **id));
        let first = data.roles.iter().find(|r| r.preset.as_deref() == Some("member")).or(data.roles.first()).map(|r| &r.id);
        let chosen = chosen.or(first).and_then(|id| data.roles.iter().position(|r| r.id == *id)).unwrap_or(0);
        if !team.sending {
            team.drafts.clear();
        }
        team.options = data.roles.iter().map(|r| r.id.clone()).collect();
        team.data = data;
        Some(chosen)
    });
    let Some(chosen) = kept else { return };
    page.set_active(active);
    page.set_count_text(plural("team.membersCount", active).into());
    page.set_loaded(true);
    show_members(app);
    page.set_add_role(chosen as i32);
    show_roles(app);
}

pub fn same_place(app: &App, session: &std::sync::Weak<Session>, team: &str) -> bool {
    app.get_section() == TEAM
        && state(|s| s.vault.org.id == team && s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), session.as_ptr())))
}

pub fn refused(app: &App, e: Failure) {
    if matches!(&e, Failure::Code(401, code) if code == "unauthorized") {
        return failed(app, &e);
    }
    let page = app.global::<Team>();
    let text = errors::text(&e).into();
    if page.get_leaving() {
        page.set_leaver_error(text);
    } else {
        page.set_error(text);
    }
}

fn run<T: Send + 'static>(
    app: &App,
    work: impl FnOnce(&Session, &OrgAccess) -> Result<T, Failure> + Send + 'static,
    done: impl FnOnce(&App, T) + Send + 'static,
) {
    let found = state(|s| {
        let (invites, grants) = (s.vault.org.can("members.add"), s.vault.org.can("roles.manage") || s.vault.org.can("access.manage"));
        access(s).map(|(session, team)| (session, team, invites, grants))
    });
    let Some((session, team, invites, grants)) = found else { return };
    let page = app.global::<Team>();
    page.set_busy(true);
    page.set_error("".into());
    page.set_leaver_error("".into());
    let (owner, id) = (Arc::downgrade(&session), team.id.clone());
    background(
        app,
        move || {
            let value = work(&session, &team)?;
            Ok((value, session.team(&team.id, invites, grants)))
        },
        move |app, result: Result<_, Failure>| {
            if !same_place(app, &owner, &id) {
                return;
            }
            app.global::<Team>().set_busy(false);
            match result {
                Ok((value, data)) => {
                    match data {
                        Ok(data) => arrived(app, data),
                        Err(e) => refused(app, e),
                    }
                    done(app, value);
                }
                Err(e) => refused(app, e),
            }
        },
    );
}

fn changed(app: &App) {
    folders::reload(app, None);
}

pub fn wire(app: &App) {
    let page = app.global::<Team>();
    bind!(app, page.on_open_tab, |tab| open_tab(app, &tab));
    bind!(app, page.on_edited, |key| edited(app, &key));
    bind!(app, page.on_commit, |key| commit(app, &key));
    bind!(app, page.on_switch, |what| switch(app, &what));
    bind!(app, page.on_choose_logo, || account::choose_logo(app));
    bind!(app, page.on_remove_logo, || account::remove_logo(app));
    bind!(app, page.on_add, || add(app));
    bind!(app, page.on_set_role, |id, n| set_role(app, &id, n));
    bind!(app, page.on_remove, |id| ask_remove_member(app, &id));
    bind!(app, page.on_revoke_invite, |id| revoke_invite(app, &id));
    bind!(app, page.on_report, |id| report(app, &id));
    bind!(app, page.on_perm, |id, perm| toggle_perm(app, &id, &perm));
    bind!(app, page.on_folder_perm, |id, perm| toggle_folder_perm(app, &id, &perm));
    bind!(app, page.on_rename, || rename(app));
    bind!(app, page.on_delete_role, |id| ask_delete_role(app, &id));
    bind!(app, page.on_create_role, || create_role(app));
    bind!(app, page.on_mark, |id| mark(app, &id));
    bind!(app, page.on_close_leaver, || close_leaver(app));
    page.on_typing(|id, name| typing(&id, &name));
}
