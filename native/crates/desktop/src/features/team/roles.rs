use super::{changed, load, refused, role_name, run, same_place};
use crate::app::state::{state, State};
use crate::app::tasks::background;
use crate::i18n::{t, tf};
use crate::presentation::models::model;
use crate::{App, Ask, PermRow, RoleRow, Team};
use passtuck_api::{Role, RoleChange};
use slint::{ComponentHandle, Model};
use std::sync::Arc;

const PEOPLE: [&str; 4] = ["members.add", "members.remove", "members.assign", "roles.manage"];

const FOLDERS: [&str; 1] = ["folders.create"];

const OTHER: [&str; 3] = ["changes.approve", "log.view", "team.settings"];

const ACTIONS: [&str; 4] = ["create", "edit", "delete", "manage"];

const FULL: &str = "access.manage";

const MAX_NAME: usize = 60;

fn current(s: &State, role: &Role) -> (Vec<String>, Vec<String>) {
    let team = s.team.as_ref();
    let draft = team.and_then(|x| x.drafts.get(&role.id));
    let perms = draft.and_then(|d| d.team.clone()).unwrap_or_else(|| role.perms.clone());
    let saved = || team.and_then(|x| x.data.folders.get(&role.id).cloned()).unwrap_or_default();
    (perms, draft.and_then(|d| d.folders.clone()).unwrap_or_else(saved))
}

pub fn show_roles(app: &App) {
    let page = app.global::<Team>();
    let folders_too = page.get_can_folders();
    let rows: Vec<RoleRow> = state(|s| {
        let roles = s.team.iter().flat_map(|x| &x.data.roles);
        let row = |r: &Role| {
            let (team, folders) = current(s, r);
            let full = team.iter().any(|p| p == FULL);
            let list = |prefix: &str, all: &[&str], on: &dyn Fn(&str) -> bool| {
                model(all.iter().map(|p| PermRow { id: (*p).into(), label: t(&format!("{prefix}{p}")).into(), on: on(p) }).collect())
            };
            let has = |p: &str| team.iter().any(|x| x == p);
            RoleRow {
                id: r.id.as_str().into(),
                name: role_name(Some(r)).into(),
                info: tf("roles.count", &[("count", &r.member_count.to_string())]).into(),
                people: list("perm.", &PEOPLE, &has),
                folders: list("perm.", &FOLDERS, &has),
                other: list("perm.", &OTHER, &has),
                all: list("res.", if folders_too { &ACTIONS } else { &[] }, &|p| full || folders.iter().any(|x| x == p)),
            }
        };
        roles.map(row).collect()
    });
    let shown = page.get_roles();
    if shown.row_count() == rows.len() && shown.iter().zip(&rows).all(|(a, b)| a.id == b.id) {
        rows.into_iter().enumerate().for_each(|(n, row)| shown.set_row_data(n, row));
    } else {
        page.set_roles(model(rows));
    }
}

fn toggled(list: &[String], perm: &str) -> Vec<String> {
    let mut next: Vec<_> = list.iter().filter(|p| *p != perm).cloned().collect();
    if next.len() == list.len() {
        next.push(perm.into());
    }
    next
}

fn change(app: &App, id: &str, f: impl FnOnce(Vec<String>, Vec<String>) -> (Option<Vec<String>>, Option<Vec<String>>)) {
    let known = state(|s| {
        let role = s.team.as_ref()?.data.roles.iter().find(|r| r.id == id)?.clone();
        let (team, folders) = current(s, &role);
        let (team, folders) = f(team, folders);
        let page = s.team.as_mut()?;
        for map in [&mut page.drafts, &mut page.queue] {
            let entry = map.entry(id.into()).or_insert_with(|| RoleChange { id: id.into(), ..RoleChange::default() });
            entry.team = team.clone().or(entry.team.take());
            entry.folders = folders.clone().or(entry.folders.take());
        }
        Some(())
    });
    if known.is_some() {
        show_roles(app);
        send(app);
    }
}

pub fn toggle_perm(app: &App, id: &str, perm: &str) {
    change(app, id, |team, _| (Some(toggled(&team, perm)), None));
}

pub fn toggle_folder_perm(app: &App, id: &str, perm: &str) {
    change(app, id, |team, folders| {
        let full = team.iter().any(|p| p == FULL);
        let on = |p: &str| full || folders.iter().any(|x| x == p);
        let actions: Vec<String> = ACTIONS.iter().filter(|p| on(p) != (**p == perm)).map(|p| (*p).into()).collect();
        let next = if actions.is_empty() { actions } else { std::iter::once("view".into()).chain(actions).collect() };
        (full.then(|| team.into_iter().filter(|p| p != FULL).collect()), Some(next))
    });
}

fn send(app: &App) {
    let job = state(|s| {
        let (session, org) = (s.session.clone()?, s.vault.org.id.clone());
        let team = s.team.as_mut().filter(|x| !x.sending)?;
        let id = team.queue.keys().next()?.clone();
        let change = team.queue.remove(&id)?;
        team.sending = true;
        Some((session, org, change))
    });
    let Some((session, org, change)) = job else { return };
    let (owner, id) = (Arc::downgrade(&session), org.clone());
    app.global::<Team>().set_error("".into());
    background(
        app,
        move || session.change_role(&org, &change),
        move |app, result| {
            if !same_place(app, &owner, &id) {
                return;
            }
            let more = state(|s| {
                let Some(team) = &mut s.team else { return false };
                team.sending = false;
                if result.is_err() {
                    team.queue.clear();
                    team.drafts.clear();
                }
                !team.queue.is_empty()
            });
            match result {
                Ok(()) if more => send(app),
                Ok(()) => {
                    load(app);
                    changed(app);
                }
                Err(e) => {
                    show_roles(app);
                    load(app);
                    refused(app, e);
                }
            }
        },
    );
}

pub fn typing(id: &str, name: &str) {
    state(|s| {
        if let Some(team) = &mut s.team {
            team.renaming = Some((id.into(), name.into()));
        }
    });
}

pub fn rename(app: &App) {
    let found = state(|s| {
        let team = s.team.as_mut()?;
        let (id, name) = team.renaming.take()?;
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        let role = team.data.roles.iter().find(|r| r.id == id)?;
        (!name.is_empty() && name != role_name(Some(role))).then_some((id, name))
    });
    let Some((id, name)) = found else { return };
    run(app, move |session, team| session.rename_role(&team.id, &id, &name), |app, ()| changed(app));
}

pub fn create_role(app: &App) {
    let page = app.global::<Team>();
    let name: String = page.get_new_role().trim().chars().take(MAX_NAME).collect();
    if name.is_empty() || page.get_busy() {
        return;
    }
    run(app, move |session, team| session.create_role(&team.id, &name), |app, ()| app.global::<Team>().set_new_role("".into()));
}

pub fn ask_delete_role(app: &App, id: &str) {
    let name = state(|s| s.team.as_ref()?.data.roles.iter().find(|r| r.id == id).map(|r| role_name(Some(r))));
    let Some(name) = name else { return };
    app.set_ask(Ask {
        shown: true,
        title: t("roles.delete").into(),
        text: tf("roles.deleteText", &[("name", &name)]).into(),
        action: t("common.delete").into(),
        kind: "role".into(),
        id: id.into(),
        ..Ask::default()
    });
}

pub fn delete_role(app: &App, id: &str) {
    let id = id.to_string();
    run(app, move |session, team| session.delete_role(&team.id, &id), |app, ()| changed(app));
}

#[cfg(test)]
mod tests {
    use super::toggled;

    #[test]
    fn switches_one_permission() {
        let list = vec!["log.view".to_string(), "members.add".into()];
        assert_eq!(toggled(&list, "log.view"), ["members.add"]);
        assert_eq!(toggled(&list, "team.settings"), ["log.view", "members.add", "team.settings"]);
    }
}
