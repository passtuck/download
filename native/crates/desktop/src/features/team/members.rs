use super::{changed, role_name, run, show_leaver};
use crate::app::feedback::toast;
use crate::app::state::state;
use crate::features::pictures::person_key;
use crate::i18n::{t, tf};
use crate::presentation::models::model;
use crate::presentation::{dates, errors, palette};
use crate::{App, Ask, Choice, MemberRow, PersonRow, Team};
use passtuck_api::{Failure, Member, Session};
use slint::ComponentHandle;

const OWNER: &str = "owner";

fn limit(key: &str, count: i32, most: i32) -> (String, bool) {
    if most <= 0 {
        return (String::new(), false);
    }
    (tf(key, &[("count", &count.to_string()), ("limit", &most.to_string())]), count >= most)
}

pub fn show_members(app: &App) {
    let page = app.global::<Team>();
    state(|s| {
        let Some(team) = &s.team else { return };
        let (org, data) = (&s.vault.org, &team.data);
        let me = s.session.as_ref().map(|x| x.user_id()).unwrap_or_default();
        let owner = org.role == OWNER;
        let others = |m: &Member| m.user_id != me && (owner || m.role != OWNER);
        let choice = |id: &str, name: String| Choice { id: id.into(), name: name.into(), ..Choice::default() };
        let roles: Vec<_> = data.roles.iter().map(|r| choice(&r.id, role_name(Some(r)))).collect();
        let assign: Vec<_> = owner.then(|| choice(OWNER, t("role.owner"))).into_iter().chain(roles.iter().cloned()).collect();
        let row = |m: &Member| {
            let pending = m.status == "pending";
            let role = if m.role == OWNER { OWNER } else { m.role_id.as_deref().unwrap_or_default() };
            let title = if role == OWNER { t("role.owner") } else { role_name(data.roles.iter().find(|r| r.id == role)) };
            let since = tf("team.since", &[("date", &dates::day(&m.joined_at))]);
            MemberRow {
                id: m.user_id.as_str().into(),
                email: m.email.as_str().into(),
                letter: palette::letter(&m.email).into(),
                picture: person_key(&m.user_id, m.avatar_version).into(),
                info: if pending {
                    t("team.activating")
                } else {
                    format!("{} · {since}", t(if m.protected { "team.tfaOn" } else { "team.tfaOff" }))
                }
                .into(),
                role: title.into(),
                current: assign.iter().position(|a| a.id == role).map_or(-1, |n| n as i32),
                you: m.user_id == me,
                pending,
                assign: !pending && org.can("members.assign") && others(m),
                remove: org.can("members.remove") && others(m),
            }
        };
        let with = |status: &'static str| data.members.iter().filter(move |m| m.status == status);
        page.set_members(model(with("active").chain(with("pending")).map(row).collect()));
        let invites = data.invites.iter().map(|i| PersonRow {
            id: i.id.as_str().into(),
            name: i.email.as_str().into(),
            info: i.role_id.as_ref().map(|id| role_name(data.roles.iter().find(|r| r.id == *id))).unwrap_or_default().into(),
        });
        page.set_invites(model(invites.collect()));
        let former = with("removed").filter(|_| org.can("members.remove")).map(|m| PersonRow {
            id: m.user_id.as_str().into(),
            name: m.email.as_str().into(),
            info: m.removed_at.as_ref().map(|at| tf("team.removedAt", &[("date", &dates::day(at))])).unwrap_or_default().into(),
        });
        page.set_former(model(former.collect()));
        page.set_role_options(model(roles));
        page.set_assign_options(model(assign));
        let plan = org.plan.clone().unwrap_or_default();
        let (text, full) = limit("plan.membersLimit", plan.usage.members, plan.limits.members);
        page.set_members_limit(text.into());
        page.set_members_full(full);
        let (text, full) = limit("plan.totpLimit", plan.usage.totp_items, plan.limits.totp_items);
        page.set_totp_limit(text.into());
        page.set_totp_full(full);
    });
}

pub fn add(app: &App) {
    let page = app.global::<Team>();
    let email = page.get_add_email().trim().to_lowercase();
    let role = state(|s| s.team.as_ref()?.options.get(page.get_add_role() as usize).cloned());
    let Some(role) = role.filter(|_| !email.is_empty() && !page.get_busy()) else { return };
    if !email.split_once('@').is_some_and(|(name, host)| !name.is_empty() && !host.is_empty()) {
        return page.set_error(errors::text(&Failure::Code(400, "invalid_email".into())).into());
    }
    let wanted = email.clone();
    run(
        app,
        move |session, team| {
            let added = session.add_member(team, &email, &role)?;
            if added {
                session.hand_out_keys(team)?;
            }
            Ok(added)
        },
        move |app, added| {
            if !added {
                return app.global::<Team>().set_error(tf("team.notRegistered", &[("email", &wanted)]).into());
            }
            app.global::<Team>().set_add_email("".into());
            changed(app);
            toast(app, &tf("team.added", &[("email", &wanted)]));
        },
    );
}

fn member(id: &str) -> Option<Member> {
    state(|s| s.team.as_ref()?.data.members.iter().find(|m| m.user_id == id).cloned())
}

pub fn set_role(app: &App, id: &str, n: i32) {
    use slint::Model;
    let page = app.global::<Team>();
    let (Some(m), Some(choice)) = (member(id), page.get_assign_options().row_data(n as usize)) else { return };
    let was_owner = m.role == OWNER;
    let same = if was_owner { choice.id == OWNER } else { m.role_id.as_deref() == Some(choice.id.as_str()) };
    if same || page.get_busy() {
        return;
    }
    let role = Some(String::from(choice.id)).filter(|r| r != OWNER);
    run(
        app,
        move |session, team| {
            session.set_role(&team.id, &m.user_id, role.as_deref(), was_owner)?;
            session.hand_out_keys(team).map(|_| ())
        },
        |app, ()| changed(app),
    );
}

pub fn ask_remove_member(app: &App, id: &str) {
    let Some(m) = member(id) else { return };
    app.set_ask(Ask {
        shown: true,
        title: t("team.removeTitle").into(),
        text: tf("team.removeText", &[("email", &m.email)]).into(),
        action: t("common.delete").into(),
        kind: "member".into(),
        id: id.into(),
        ..Ask::default()
    });
}

pub fn remove_member(app: &App, id: &str) {
    let id = id.to_string();
    run(
        app,
        move |session, team| session.remove_member(team, &id),
        |app, report| {
            changed(app);
            show_leaver(app, report);
        },
    );
}

pub fn report(app: &App, id: &str) {
    let id = id.to_string();
    run(app, move |session, team| session.offboarding(team, &id), show_leaver);
}

pub fn revoke_invite(app: &App, id: &str) {
    let id = id.to_string();
    run(app, move |session: &Session, _| session.revoke_invite(&id), |_, ()| {});
}
