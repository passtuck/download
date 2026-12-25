use crate::app::bind::bind;
use crate::app::feedback::failed;
use crate::app::state::{state, State};
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::pictures::person_key;
use crate::features::team::role_name;
use crate::i18n::{plural, t, tf};
use crate::presentation::models::model;
use crate::presentation::{dates, errors, palette};
use crate::{App, BadgeRow, Choice, GrantRow, PermRow, Sharing};
use chrono::{SecondsFormat, TimeDelta, Utc};
use passtuck_api::{Access, Failure, Grant, Role, Session, Target};
use slint::{ComponentHandle, ModelRc};
use std::collections::VecDeque;
use std::sync::Arc;

const ACTIONS: [&str; 4] = ["create", "edit", "delete", "manage"];

const FULL: &str = "access.manage";

const HOURS: [i64; 5] = [0, 1, 24, 24 * 7, 24 * 30];

const BADGES: usize = 3;

enum Step {
    Grant { kind: String, id: String, perms: Vec<String>, until: Option<String> },
    Restrict(bool),
}

pub struct SharingState {
    target: Target,
    name: String,
    restricted: bool,
    data: Option<Access>,
    options: Vec<(&'static str, String)>,
    queue: VecDeque<Step>,
    sending: bool,
}

fn same(s: &State, session: &std::sync::Weak<Session>, team: &str) -> bool {
    s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), session.as_ptr())) && s.vault.org.id == team
}

fn parent_closed(s: &State, target: &Target) -> bool {
    target.kind == "project" && s.vault.folders.iter().any(|f| f.id == target.id && s.vault.closed_above(f))
}

fn subject(data: &Access, g: &Grant) -> String {
    if g.subject_kind == "role" {
        return role_name(data.roles.iter().find(|r| r.id == g.subject_id));
    }
    data.members.iter().find(|m| m.user_id == g.subject_id).map_or_else(|| "—".into(), |m| m.email.clone())
}

fn shown_grants(data: &Access, closed: bool) -> impl Iterator<Item = &Grant> {
    data.grants.iter().filter(move |g| !(closed && g.inherited && g.target_kind == "org"))
}

pub fn show_badges(app: &App) {
    let (rows, hidden) = state(|s| {
        let Some(data) = s.access.get(&s.view) else { return (Vec::new(), 0) };
        let closed = s.vault.folders.iter().any(|f| f.id == s.view && (f.restricted || s.vault.closed_above(f)));
        let all: Vec<_> = shown_grants(data, closed).collect();
        let row = |g: &&Grant| {
            let names: Vec<_> = ACTIONS.iter().filter(|a| g.perms.iter().any(|p| p == **a)).collect();
            let names: Vec<_> = names.iter().map(|a| t(&format!("res.{a}")).to_lowercase()).collect();
            let perms = if names.is_empty() { t("access.viewOnly") } else { names.join(", ") };
            BadgeRow { name: subject(data, g).into(), perms: perms.into() }
        };
        (all.iter().take(BADGES).map(row).collect(), all.len().saturating_sub(BADGES))
    });
    let page = app.global::<Sharing>();
    page.set_badges(model(rows));
    page.set_hidden(hidden as i32);
}

pub fn load_badges(app: &App) {
    show_badges(app);
    let found = state(|s| {
        let folder = s.vault.folders.iter().find(|f| f.id == s.view && f.key.is_some())?;
        Some((s.session.clone()?, Target { team: s.vault.org.id.clone(), kind: "project", id: folder.id.clone() }))
    });
    let Some((session, target)) = found else { return };
    fetch(app, session, target, None);
}

fn fetch(app: &App, session: Arc<Session>, target: Target, failure: Option<Failure>) {
    let (owner, wanted) = (Arc::downgrade(&session), target.clone());
    background(
        app,
        move || session.access(&target),
        move |app, result| {
            if !state(|s| same(s, &owner, &wanted.team)) {
                return;
            }
            match result {
                Ok(data) => {
                    arrived(app, &wanted, data);
                    if let Some(e) = failure {
                        refused(app, &wanted, &e);
                    }
                }
                Err(e) => refused(app, &wanted, failure.as_ref().unwrap_or(&e)),
            }
        },
    );
}

fn arrived(app: &App, target: &Target, data: Access) {
    let open = state(|s| {
        if target.kind == "project" {
            s.access.insert(target.id.clone(), data.clone());
        }
        let quiet = s.sharing.as_mut().filter(|x| x.target == *target && !x.sending);
        quiet.map(|x| x.data = Some(data)).is_some()
    });
    if open {
        show_dialog(app);
    }
    show_badges(app);
}

fn refused(app: &App, target: &Target, e: &Failure) {
    if matches!(e, Failure::Code(401, code) if code == "unauthorized") {
        return failed(app, e);
    }
    if state(|s| s.sharing.as_ref().is_some_and(|x| x.target == *target)) {
        app.global::<Sharing>().set_error(errors::text(e).into());
    }
}

fn is_full(role: &Role) -> bool {
    role.perms.iter().any(|p| p == FULL)
}

fn show_dialog(app: &App) {
    let page = app.global::<Sharing>();
    let chosen = state(|s| s.sharing.as_ref()?.options.get(usize::try_from(page.get_choice()).ok()?).cloned());
    let choice = |name: String| Choice { name: name.into(), ..Choice::default() };
    let checks = |g: &Grant| {
        let on = |a: &str| g.perms.iter().any(|p| p == a);
        model(ACTIONS.iter().map(|a| PermRow { id: (*a).into(), label: t(&format!("res.{a}")).into(), on: on(a) }).collect())
    };
    let found = state(|s| {
        let x = s.sharing.as_ref()?;
        let above = parent_closed(s, &x.target);
        let closed = x.restricted || above;
        let empty = Access::default();
        let data = x.data.as_ref().unwrap_or(&empty);
        let full: Vec<_> = data.roles.iter().filter(|r| is_full(r)).collect();
        let names = [t("role.owner")].into_iter().chain(full.iter().map(|r| role_name(Some(r)))).collect::<Vec<_>>().join(", ");
        let hint = if above {
            t("access.parentClosed")
        } else if closed {
            tf("access.selectedHint", &[("names", &names)])
        } else {
            t("access.everyoneHint")
        };
        let row = |g: &Grant| {
            let role = g.subject_kind == "role";
            let member = data.members.iter().find(|m| m.user_id == g.subject_id);
            let name = subject(data, g);
            let via = || match g.target_kind.as_str() {
                "org" => t("access.viaOrg"),
                _ => {
                    let group = s.vault.groups.iter().find(|c| c.id == g.target_id);
                    tf("access.viaGroup", &[("name", group.map(|c| c.name.as_str()).unwrap_or_default())])
                }
            };
            let until = g.expires_at.as_ref().map(|at| tf("access.until", &[("date", &dates::date(at))]));
            GrantRow {
                id: g.subject_id.as_str().into(),
                letter: palette::letter(&name).into(),
                name: name.into(),
                role,
                picture: person_key(&g.subject_id, member.and_then(|m| m.avatar_version)).into(),
                info: if role { t("access.roleTag") } else { until.unwrap_or_default() }.into(),
                side: if g.inherited { via() } else { String::new() }.into(),
                inherited: g.inherited,
                perms: checks(g),
            }
        };
        let (inherited, direct): (Vec<_>, Vec<_>) = shown_grants(data, closed).partition(|g| g.inherited);
        let taken = |kind: &str, id: &str| direct.iter().any(|g| g.subject_kind == kind && g.subject_id == id);
        let roles = data.roles.iter().filter(|r| !taken("role", &r.id) && !is_full(r));
        let ruled = |id: &Option<String>| full.iter().any(|r| Some(&r.id) == id.as_ref());
        let people = data.members.iter().filter(|m| m.status == "active" && m.role != "owner");
        let people = people.filter(|m| !taken("user", &m.user_id) && !ruled(&m.role_id));
        let roles: Vec<_> = roles.map(|r| (("role", r.id.clone()), role_name(Some(r)))).collect();
        let people: Vec<_> = people.map(|m| (("user", m.user_id.clone()), m.email.clone())).collect();
        let (mut ids, mut options, mut groups) = (Vec::new(), Vec::new(), 0);
        for (title, list) in [("access.roles", roles), ("access.people", people)] {
            groups += i32::from(!list.is_empty());
            for (n, (id, name)) in list.into_iter().enumerate() {
                let group = if n == 0 { t(title) } else { String::new() };
                options.push(Choice { group: group.into(), ..choice(name) });
                ids.push(id);
            }
        }
        let title = if x.target.kind == "client" { "access.titleGroup" } else { "access.title" };
        let rows: Vec<_> = direct.iter().chain(&inherited).map(|g| row(g)).collect();
        Some((tf(title, &[("name", &x.name)]), closed, above, hint, rows, ids, options, groups, x.data.is_some()))
    });
    let Some((title, closed, above, hint, rows, ids, options, groups, loaded)) = found else { return };
    let at = chosen.and_then(|c| ids.iter().position(|id| *id == c));
    page.set_title(title.into());
    page.set_closed(closed);
    page.set_parent_closed(above);
    page.set_hint(hint.into());
    page.set_rows(model(rows));
    page.set_sample(checks(&Grant::default()));
    page.set_choice(-1);
    page.set_options(model(options));
    page.set_groups(groups);
    page.set_choice(at.map_or(-1, |n| n as i32));
    page.set_person(at.is_some_and(|n| ids[n].0 == "user"));
    let durations = [t("access.forever"), plural("dur.hours", 1), plural("dur.days", 1), plural("dur.days", 7), plural("dur.days", 30)];
    page.set_durations(model(durations.map(choice).into()));
    page.set_loaded(loaded);
    state(|s| {
        if let Some(x) = s.sharing.as_mut() {
            x.options = ids;
        }
    });
}

pub fn open(app: &App, kind: &'static str, id: &str) {
    let found = state(|s| {
        let (name, restricted) = if kind == "client" {
            s.vault.groups.iter().find(|g| g.id == id && g.can("manage")).map(|g| (g.name.clone(), g.restricted))?
        } else {
            s.vault.folders.iter().find(|f| f.id == id && f.can("manage")).map(|f| (f.name.clone(), f.restricted))?
        };
        let target = Target { team: s.vault.org.id.clone(), kind, id: id.into() };
        s.sharing = Some(SharingState {
            data: s.access.get(id).cloned(),
            target: target.clone(),
            name,
            restricted,
            options: Vec::new(),
            queue: VecDeque::new(),
            sending: false,
        });
        Some((s.session.clone()?, target))
    });
    let Some((session, target)) = found else { return };
    let page = app.global::<Sharing>();
    page.set_error("".into());
    page.set_busy(false);
    page.set_choice(-1);
    page.set_duration(0);
    show_dialog(app);
    page.set_shown(true);
    fetch(app, session, target, None);
}

pub fn close(app: &App) {
    state(|s| s.sharing = None);
    let page = app.global::<Sharing>();
    page.set_shown(false);
    page.set_menu("".into());
    page.set_rows(ModelRc::default());
    page.set_options(ModelRc::default());
    page.set_title("".into());
    page.set_error("".into());
}

pub fn clear(app: &App) {
    close(app);
    state(|s| s.access.clear());
    app.global::<Sharing>().set_badges(ModelRc::default());
    app.global::<Sharing>().set_hidden(0);
}

pub fn refresh(app: &App) {
    let open = state(|s| {
        let vault = &s.vault;
        let x = s.sharing.as_mut()?;
        let found = if x.target.kind == "client" {
            vault.groups.iter().find(|g| g.id == x.target.id && g.can("manage")).map(|g| (&g.name, g.restricted))
        } else {
            vault.folders.iter().find(|f| f.id == x.target.id && f.can("manage")).map(|f| (&f.name, f.restricted))
        };
        if let Some((name, restricted)) = found {
            x.name.clone_from(name);
            if !x.sending {
                x.restricted = restricted;
            }
        }
        Some(found.is_some())
    });
    match open {
        Some(true) => show_dialog(app),
        Some(false) => close(app),
        None => {}
    }
}

fn push(app: &App, step: Step) {
    app.global::<Sharing>().set_error("".into());
    let known = state(|s| {
        let x = s.sharing.as_mut()?;
        match &step {
            Step::Restrict(on) => x.restricted = *on,
            Step::Grant { kind, id, perms, .. } => {
                let data = x.data.as_mut()?;
                let mine = |g: &Grant| !g.inherited && g.subject_kind == *kind && g.subject_id == *id;
                if perms.is_empty() {
                    data.grants.retain(|g| !mine(g));
                } else {
                    data.grants.iter_mut().filter(|g| mine(g)).for_each(|g| g.perms.clone_from(perms));
                }
            }
        }
        x.queue.push_back(step);
        Some(())
    });
    if known.is_some() {
        show_dialog(app);
        send(app);
    }
}

fn send(app: &App) {
    let found = state(|s| {
        let session = s.session.clone()?;
        let x = s.sharing.as_mut().filter(|x| !x.sending)?;
        let step = x.queue.pop_front()?;
        x.sending = true;
        Some((session, x.target.clone(), step))
    });
    let Some((session, target, step)) = found else { return };
    let (owner, wanted) = (Arc::downgrade(&session), target.clone());
    let worker = session.clone();
    background(
        app,
        move || match step {
            Step::Grant { kind, id, perms, until } => worker.set_grant(&target, (&kind, &id), &perms, until.as_deref()),
            Step::Restrict(on) => worker.set_restricted(&target, on),
        },
        move |app, result| {
            if !state(|s| same(s, &owner, &wanted.team)) {
                return;
            }
            let failure = result.err();
            let waiting = state(|s| {
                let Some(x) = s.sharing.as_mut().filter(|x| x.target == wanted) else { return false };
                x.sending = false;
                if failure.is_some() {
                    x.queue.clear();
                }
                !x.queue.is_empty()
            });
            if waiting {
                return send(app);
            }
            if state(|s| s.sharing.as_ref().is_some_and(|x| x.target == wanted)) {
                app.global::<Sharing>().set_busy(false);
            }
            fetch(app, session, wanted, failure);
            folders::reload(app, None);
        },
    );
}

fn restrict(app: &App, on: bool) {
    if state(|s| s.sharing.as_ref().is_some_and(|x| x.restricted != on)) {
        push(app, Step::Restrict(on));
    }
}

fn direct(n: i32) -> Option<(Grant, bool)> {
    state(|s| {
        let x = s.sharing.as_ref()?;
        let closed = x.restricted || parent_closed(s, &x.target);
        Some((x.data.as_ref()?.grants.iter().filter(|g| !g.inherited).nth(usize::try_from(n).ok()?)?.clone(), closed))
    })
}

fn toggled(perms: &[String], perm: &str, closed: bool) -> Vec<String> {
    let on = |a: &str| perms.iter().any(|p| p == a) != (a == perm);
    let actions: Vec<_> = ACTIONS.iter().filter(|a| on(a)).map(|a| (*a).to_string()).collect();
    if actions.is_empty() && !closed {
        return actions;
    }
    ["view".to_string()].into_iter().chain(actions).collect()
}

fn toggle(app: &App, n: i32, perm: &str) {
    let Some((g, closed)) = direct(n) else { return };
    let perms = toggled(&g.perms, perm, closed);
    let until = g.expires_at.filter(|_| !perms.is_empty());
    push(app, Step::Grant { kind: g.subject_kind, id: g.subject_id, perms, until });
}

fn revoke(app: &App, n: i32) {
    if let Some((g, _)) = direct(n) {
        push(app, Step::Grant { kind: g.subject_kind, id: g.subject_id, perms: Vec::new(), until: None });
    }
}

fn pick(app: &App, n: i32) {
    let page = app.global::<Sharing>();
    page.set_choice(n);
    page.set_person(state(|s| s.sharing.as_ref()?.options.get(n as usize).map(|(kind, _)| *kind == "user")).unwrap_or(false));
}

fn add(app: &App) {
    let page = app.global::<Sharing>();
    let found = state(|s| {
        let x = s.sharing.as_ref()?;
        let (kind, id) = x.options.get(usize::try_from(page.get_choice()).ok()?)?.clone();
        Some((kind, id, x.restricted || parent_closed(s, &x.target)))
    });
    let Some((kind, id, closed)) = found.filter(|_| !page.get_busy()) else { return };
    let hours = HOURS.get(page.get_duration() as usize).copied().filter(|h| kind == "user" && *h > 0);
    let until = hours.and_then(TimeDelta::try_hours).map(|h| (Utc::now() + h).to_rfc3339_opts(SecondsFormat::Millis, true));
    let perms = if closed { &["view"][..] } else { &["view", "create", "edit"] };
    page.set_choice(-1);
    page.set_person(false);
    page.set_busy(true);
    push(app, Step::Grant { kind: kind.into(), id, perms: perms.iter().map(|p| (*p).into()).collect(), until });
}

pub fn wire(app: &App) {
    let page = app.global::<Sharing>();
    bind!(app, page.on_open, || open(app, "project", &app.get_folder().id));
    bind!(app, page.on_close, || close(app));
    bind!(app, page.on_restrict, |on| restrict(app, on));
    bind!(app, page.on_perm, |n, perm| toggle(app, n, &perm));
    bind!(app, page.on_revoke, |n| revoke(app, n));
    bind!(app, page.on_pick, |n| pick(app, n));
    bind!(app, page.on_add, || add(app));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_viewing_only_where_it_matters() {
        let perms = |list: &[&str]| list.iter().map(|p| (*p).to_string()).collect::<Vec<_>>();
        assert_eq!(toggled(&perms(&["view", "edit"]), "create", false), perms(&["view", "create", "edit"]));
        assert_eq!(toggled(&perms(&["view", "edit"]), "edit", false), perms(&[]));
        assert_eq!(toggled(&perms(&["view", "edit"]), "edit", true), perms(&["view"]));
    }

    #[test]
    fn hides_team_wide_access_in_closed_folders() {
        let grant = |kind: &str, inherited| Grant { target_kind: kind.into(), inherited, ..Grant::default() };
        let data = Access { grants: vec![grant("project", false), grant("org", true), grant("client", true)], ..Access::default() };
        assert_eq!((shown_grants(&data, true).count(), shown_grants(&data, false).count()), (2, 3));
    }
}
