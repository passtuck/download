use super::{changed, run};
use crate::app::state::state;
use crate::i18n::{t, tf};
use crate::presentation::dates;
use crate::presentation::models::model;
use crate::{App, LeaverRow, Team};
use passtuck_api::{Leaver, LeaverItem};
use slint::{ComponentHandle, ModelRc};

pub fn show_leaver(app: &App, report: Leaver) {
    let page = app.global::<Team>();
    let (email, rows, left, markable) = state(|s| {
        let folder = |i: &LeaverItem| s.vault.folders.iter().find(|f| f.id == i.folder);
        let rows: Vec<_> = report
            .items
            .iter()
            .map(|i| {
                let done = i.rotated || i.checked;
                let seen = i.viewed.as_ref().map_or_else(|| t("off.hadAccess"), |at| tf("off.viewed", &[("date", &dates::date(at))]));
                LeaverRow {
                    id: i.id.as_str().into(),
                    name: i.name.as_str().into(),
                    info: format!("{} · {seen}", folder(i).map(|f| f.name.as_str()).unwrap_or_default()).into(),
                    done,
                    rotated: i.rotated,
                    can: !done && folder(i).is_some_and(|f| f.can("edit")),
                }
            })
            .collect();
        let members = s.team.iter().flat_map(|x| &x.data.members);
        let email = members.filter(|m| m.user_id == report.user).map(|m| m.email.clone()).next().unwrap_or_default();
        let left = rows.iter().filter(|r| !r.done).count();
        let markable = rows.iter().filter(|r| r.can).count();
        (email, rows, left, markable)
    });
    let total = rows.len().to_string();
    let text = if left > 0 { tf("off.left", &[("todo", &left.to_string()), ("total", &total)]) } else { t("off.allDone") };
    page.set_leaver_title(tf("off.title", &[("email", &email)]).into());
    page.set_leaver_text(text.into());
    page.set_leaver_left(left as i32);
    page.set_leaver_all(markable > 1);
    page.set_leaver_rows(model(rows));
    page.set_leaving(true);
    state(|s| {
        if let Some(team) = &mut s.team {
            team.leaver = report;
        }
    });
}

pub fn mark(app: &App, id: &str) {
    use slint::Model;
    let page = app.global::<Team>();
    if page.get_busy() {
        return;
    }
    let ids: Vec<String> = page.get_leaver_rows().iter().filter(|r| r.can && (id.is_empty() || r.id == id)).map(|r| r.id.into()).collect();
    let Some(user) = state(|s| {
        let team = s.team.as_ref()?;
        let touched: Vec<_> = team.leaver.items.iter().filter(|i| ids.contains(&i.id)).map(|i| i.folder.clone()).collect();
        touched.iter().for_each(|f| {
            s.items.remove(f);
        });
        Some(team.leaver.user.clone())
    }) else {
        return;
    };
    run(
        app,
        move |session, team| {
            ids.iter().try_for_each(|id| session.rotation_ok(id))?;
            session.offboarding(team, &user)
        },
        |app, report| {
            if app.global::<Team>().get_leaving() {
                show_leaver(app, report);
            }
            changed(app);
        },
    );
}

pub fn close_leaver(app: &App) {
    let page = app.global::<Team>();
    page.set_leaving(false);
    page.set_leaver_error("".into());
    page.set_leaver_rows(ModelRc::default());
}
