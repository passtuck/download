use crate::app::state::{state, State, ALL, FAVORITES, SEARCH};
use crate::features::access;
use crate::features::approvals::{self, APPROVALS};
use crate::features::editor::close_editor;
use crate::features::gate;
use crate::features::items::list::{load, show_items};
use crate::features::log::{self, LOG};
use crate::features::moves;
use crate::features::offline;
use crate::features::report::{self, REPORT};
use crate::features::requests;
use crate::features::settings;
use crate::features::sidebar::show_tree;
use crate::features::team::{self, TEAM};
use crate::features::trash::{self, TRASH};
use crate::i18n::{self, t, tf, Lang};
use crate::{App, FolderView};
use slint::ModelRc;

pub fn folder_view(s: &State, id: &str) -> Option<FolderView> {
    let collection = |title: &str, empty: &str, text: &str, filter| FolderView {
        id: id.into(),
        name: t(title).into(),
        collection: true,
        filter,
        empty_title: t(empty).into(),
        empty_text: t(text).into(),
        ..FolderView::default()
    };
    match id {
        ALL => Some(FolderView { name: t("mini.all").into(), ..collection("fav.title", "ws.groupNoItems", "ws.groupNoItemsText", true) }),
        FAVORITES => Some(collection("fav.title", "fav.empty", "fav.emptyText", true)),
        SEARCH => Some(collection("search.title", "search.empty", "search.emptyText", false)),
        REPORT => Some(FolderView { group: t("rep.loading").into(), ..collection("rep.title", "rep.loading", "rep.cleanText", true) }),
        APPROVALS => Some(collection("chg.title", "chg.emptyPending", "chg.hintMine", false)),
        TRASH => Some(collection("trash.title", "trash.empty", "trash.empty", true)),
        _ if s.vault.groups.iter().any(|g| g.id == id) => {
            let group = s.vault.groups.iter().find(|g| g.id == id)?;
            let folders = s.vault.folders.iter().filter(|f| f.group.as_deref() == Some(id)).count();
            Some(FolderView {
                name: group.name.as_str().into(),
                group: tf("ws.groupFolders", &[("count", &folders.to_string())]).into(),
                group_view: true,
                ..collection("fav.title", "ws.groupNoItems", "ws.groupNoItemsText", true)
            })
        }
        _ => {
            let f = s.vault.folders.iter().find(|f| f.id == id && f.key.is_some())?;
            let group = f.group.as_ref().and_then(|g| s.vault.groups.iter().find(|x| x.id == *g));
            Some(FolderView {
                id: id.into(),
                name: f.name.as_str().into(),
                group: group.map(|g| g.name.as_str()).unwrap_or_default().into(),
                restricted: f.restricted || s.vault.closed_above(f),
                submitted: f.submitted,
                can_create: f.can("create"),
                can_manage: f.can("manage"),
                can_drag: f.can("delete"),
                filter: true,
                ..FolderView::default()
            })
        }
    }
}

pub fn leave(app: &App) {
    team::leave(app);
    log::leave(app);
    access::close(app);
    requests::close(app);
    approvals::clear(app);
}

pub fn open_view(app: &App, id: &str) {
    if gate::closed() {
        return home(app);
    }
    if offline::needs_server(id) {
        return offline::show_away(app, id);
    }
    let folder = state(|s| {
        let folder = folder_view(s, id)?;
        s.forget_item();
        s.trash = None;
        s.view = id.into();
        Some(folder)
    });
    let Some(folder) = folder else { return };
    leave(app);
    moves::clear(app);
    state(|s| s.report = None);
    app.set_notices(ModelRc::default());
    app.set_folder(folder);
    app.set_filter("".into());
    app.set_error("".into());
    close_editor(app);
    app.set_item("".into());
    app.set_reading(false);
    app.set_items(ModelRc::default());
    app.set_section(
        match id {
            TRASH => "trash",
            APPROVALS => APPROVALS,
            REPORT => "report",
            _ => "list",
        }
        .into(),
    );
    if id != SEARCH {
        app.set_find("".into());
    }
    state(|s| s.wanted()).iter().for_each(|f| load(app, f));
    if id == TRASH {
        trash::load(app);
    }
    if id == APPROVALS {
        approvals::start(app);
    }
    if id == REPORT {
        report::start(app);
    }
    access::load_badges(app);
    show_items(app);
    show_tree(app);
    app.invoke_reset_list();
}

pub fn find(app: &App) {
    if app.get_find().trim().is_empty() {
        if state(|s| s.view == SEARCH) {
            home(app);
        }
    } else if state(|s| s.view != SEARCH) || app.get_section() != "list" {
        open_view(app, SEARCH);
    } else {
        show_items(app);
        app.invoke_reset_list();
    }
}

pub fn home(app: &App) {
    leave(app);
    moves::clear(app);
    close_editor(app);
    state(|s| {
        s.forget_item();
        s.view.clear();
        s.report = None;
    });
    app.set_find("".into());
    app.set_item("".into());
    gate::rest(app);
    show_tree(app);
}

pub fn soon_text() -> (&'static str, &'static str, &'static str) {
    match i18n::current() {
        Lang::En => ("Not here yet", "This part is still being moved to the new app. Use it in the browser for now.", "Open in browser"),
        Lang::Uk => {
            ("Ще не перенесено", "Цей розділ ще переноситься в нову програму. Поки що він працює в браузері.", "Відкрити в браузері")
        }
        Lang::Ru => {
            ("Ещё не перенесено", "Этот раздел ещё переносится в новую программу. Пока он работает в браузере.", "Открыть в браузере")
        }
    }
}

pub fn show_soon_text(app: &App) {
    let (title, text, action) = soon_text();
    app.set_soon_title(title.into());
    app.set_soon_text(text.into());
    app.set_soon_action(action.into());
}

pub fn go(app: &App, place: &str) {
    if [TRASH, REPORT, APPROVALS].contains(&place) {
        return open_view(app, place);
    }
    if place == "settings" {
        return settings::show(app);
    }
    if gate::closed() {
        return home(app);
    }
    if offline::needs_server(place) {
        return offline::show_away(app, place);
    }
    if place == TEAM {
        return team::show(app);
    }
    if place == LOG {
        return log::show(app);
    }
    home(app);
    show_soon_text(app);
    app.set_section("soon".into());
}
