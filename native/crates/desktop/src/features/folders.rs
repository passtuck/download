use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::access;
use crate::features::approvals;
use crate::features::billing;
use crate::features::editor::close_editor;
use crate::features::gate::{self, GATE};
use crate::features::items::actions;
use crate::features::items::detail::show_detail;
use crate::features::items::list::{load, show_rows_only};
use crate::features::log::{self, LOG};
use crate::features::moves;
use crate::features::navigation::{folder_view, home, open_view};
use crate::features::offline;
use crate::features::promo;
use crate::features::report::{self, REPORT};
use crate::features::requests;
use crate::features::settings;
use crate::features::sidebar::{show_nav, show_tree};
use crate::features::team::{self, TEAM};
use crate::features::teams::{create_team, show_teams};
use crate::features::trash;
use crate::i18n::{t, tf};
use crate::presentation::errors;
use crate::presentation::models::model;
use crate::{App, Ask, Choice, Form, TreeKind, TreeRow};
use passtuck_api::folders as change;
use passtuck_api::{Change, Failure, Session};
use passtuck_core::security::random;
use passtuck_core::vault::Vault;
use std::sync::Arc;

pub fn open_form(app: &App, kind: &str, id: &str, title: &str, name: &str, group: Option<&str>) {
    let folder = kind == "folder";
    let groups: Vec<Choice> = state(|s| {
        s.vault.groups.iter().map(|g| Choice { id: g.id.as_str().into(), name: g.name.as_str().into(), ..Choice::default() }).collect()
    });
    let choose = folder && !groups.is_empty();
    let options: Vec<_> = std::iter::once(Choice { name: t("ws.noGroup").into(), ..Choice::default() }).chain(groups).collect();
    let at = options.iter().position(|o| Some(o.id.as_str()) == group).unwrap_or(0);
    app.set_form_groups(model(options));
    app.set_form_group(at as i32);
    app.set_form_name(name.into());
    app.set_form(Form {
        shown: true,
        kind: kind.into(),
        id: id.into(),
        title: t(title).into(),
        placeholder: t(match kind {
            "folder" => "ws.folderNamePh",
            "org" => "ws.orgNamePh",
            _ => "ws.groupNamePh",
        })
        .into(),
        choose,
        ..Form::default()
    });
}

pub fn act(app: &App, what: &str, row: &TreeRow) {
    let (id, group) = (row.id.as_str(), row.kind == TreeKind::Group);
    match what {
        "new-group" => open_form(app, "group", "", "ws.newGroup", "", None),
        "new-folder" => open_form(app, "folder", "", "ws.newFolder", "", None),
        "add" => open_form(app, "folder", "", "ws.newFolder", "", Some(id)),
        "edit" if group => open_form(app, "group", id, "ws.renameGroup", &row.name, None),
        "edit" => {
            let parent = state(|s| s.vault.folders.iter().find(|f| f.id == id).and_then(|f| f.group.clone()));
            open_form(app, "folder", id, "ws.editFolder", &row.name, parent.as_deref());
        }
        "access" => access::open(app, "client", id),
        "remove" => ask(app, if group { "group" } else { "folder" }, id, &row.name),
        _ => app.invoke_soon(),
    }
}

pub fn remove_open(app: &App) {
    let folder = app.get_folder();
    ask(app, "folder", &folder.id, &folder.name);
}

pub fn ask(app: &App, kind: &str, id: &str, name: &str) {
    let (title, text) =
        if kind == "group" { ("ws.deleteGroupTitle", "ws.deleteGroupText") } else { ("ws.deleteFolderTitle", "ws.deleteFolderText") };
    app.set_ask(Ask {
        shown: true,
        title: t(title).into(),
        text: tf(text, &[("name", name)]).into(),
        action: t("common.delete").into(),
        kind: kind.into(),
        id: id.into(),
        name: name.into(),
    });
}

pub fn submit(app: &App) {
    use slint::Model;
    let mut form = app.get_form();
    let name = app.get_form_name().trim().chars().take(100).collect::<String>();
    if name.is_empty() || form.busy || !form.shown {
        return;
    }
    let group = app.get_form_groups().row_data(app.get_form_group() as usize).map(|g| g.id.to_string()).filter(|g| !g.is_empty());
    let is_new = form.id.is_empty();
    let id = if is_new { random::uuid() } else { form.id.to_string() };
    if form.kind == "org" {
        form.busy = true;
        app.set_form(form);
        return create_team(app, name);
    }
    if form.kind == "pair" {
        form.busy = true;
        app.set_form(form);
        return moves::combine(app, name);
    }
    let folder = form.kind == "folder";
    let change = state(|s| {
        let session = s.session.clone()?;
        let vault = &s.vault;
        let change = match (folder, is_new) {
            (true, true) => change::new_folder(vault, &session, &id, &name, group.as_deref()).map(|(change, _)| change),
            (true, false) => change::edit_folder(vault, &id, &name, group.as_deref()),
            (false, true) => change::new_group(vault, &id, &name),
            (false, false) => change::rename_group(vault, &id, &name),
        };
        Some((session, change))
    });
    let Some((session, change)) = change else { return };
    form.busy = true;
    app.set_form(form);
    let opens = (folder && is_new).then_some(id);
    send(app, session, change, move |app, _| {
        app.set_form(Form::default());
        reload(app, opens);
    });
}

pub fn send(app: &App, session: Arc<Session>, change: Result<Change, Failure>, done: impl FnOnce(&App, bool) + Send + 'static) {
    background(
        app,
        move || session.apply(change?),
        move |app, result| match result {
            Ok(pending) => done(app, pending),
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
        },
    );
}

pub fn remove(app: &App, ask: &Ask) {
    let path = format!("/api/{}/{}", if ask.kind == "group" { "clients" } else { "projects" }, ask.id);
    let found = state(|s| Some((s.session.clone()?, change::labelled(&s.vault, path, &ask.name))));
    let Some((session, change)) = found else { return };
    send(app, session, change, |app, pending| {
        if pending {
            toast(app, &t("chg.sent"));
        } else {
            reload(app, None);
        }
    });
}

pub fn reload(app: &App, open: Option<String>) {
    let Some((session, org)) = state(|s| Some((s.session.clone()?, s.vault.org.id.clone()))) else { return };
    let owner = Arc::downgrade(&session);
    let wanted = org.clone();
    background(
        app,
        move || session.vault(Some(&org)),
        move |app, result| {
            if state(|s| s.session.as_ref().is_none_or(|x| !std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())) || s.vault.org.id != wanted) {
                return;
            }
            match result {
                Ok(vault) => arrived(app, vault, open),
                Err(e) => failed(app, &e),
            }
        },
    );
}

pub fn show_view(app: &App) {
    if let Some(folder) = state(|s| folder_view(s, &s.view)) {
        app.set_folder(folder);
        state(|s| s.wanted()).iter().for_each(|f| load(app, f));
        show_rows_only(app);
    }
}

pub fn arrived(app: &App, mut vault: Vault, open: Option<String>) {
    if offline::on() {
        vault.read_only();
    }
    state(|s| {
        s.items.retain(|id, _| vault.folders.iter().any(|f| f.id == *id));
        s.vault = vault;
    });
    show_nav(app);
    show_teams(app);
    team::hand_out_keys();
    access::refresh(app);
    requests::refresh(app);
    if app.get_section() == GATE || (gate::closed() && app.get_section() != "settings") {
        return home(app);
    }
    if offline::arrived(app) {
        return;
    }
    if app.get_section() == TEAM {
        team::show_team(app);
    }
    if app.get_section() == LOG {
        log::show_log(app);
    }
    if let Some(id) = open {
        return open_view(app, &id);
    }
    let (current, busy) = state(|s| (s.view.clone(), s.editor.is_some()));
    if matches!(app.get_section().as_str(), "home" | "soon" | "settings" | offline::AWAY | TEAM | LOG) {
        return show_tree(app);
    }
    match state(|s| folder_view(s, &current)) {
        Some(folder) => {
            app.set_folder(folder);
            access::load_badges(app);
            if current == REPORT {
                report::show_state(app);
            }
            state(|s| s.wanted()).iter().for_each(|f| load(app, f));
            show_rows_only(app);
            if !busy {
                show_detail(app);
            }
            show_tree(app);
        }
        None => {
            close_editor(app);
            home(app);
        }
    }
}

pub fn answered(app: &App) {
    let ask = app.get_ask();
    match ask.kind.as_str() {
        "item" => actions::remove(app),
        "devices" => settings::end_others(app),
        "plan-change" => billing::change(app),
        "plan-cancel" => billing::cancel(app),
        "purge" => trash::purge(app),
        "promo" => promo::decline(app),
        "withdraw" => approvals::withdraw(app, &ask.id),
        "checked" => report::checked(app, &ask.id),
        "member" => team::remove_member(app, &ask.id),
        "role" => team::delete_role(app, &ask.id),
        _ => remove(app, &ask),
    }
}
