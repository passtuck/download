use crate::app::feedback::failed;
use crate::app::state::{state, State, ALL, FAVORITES, SEARCH};
use crate::app::tasks::background;
use crate::features::approvals::{self, APPROVALS};
use crate::features::items::detail::open_item;
use crate::features::log;
use crate::features::mini;
use crate::features::moves;
use crate::features::pictures::icon_key;
use crate::features::report::REPORT;
use crate::features::sidebar::show_tree;
use crate::features::trash::{self, TRASH};
use crate::i18n::tf;
use crate::presentation::models::model;
use crate::presentation::{entry, palette};
use crate::{App, Issues, ItemRow};
use passtuck_api::Failure;
use passtuck_core::crypto::Key;
use passtuck_core::vault::{item, search, Item};
use std::sync::Arc;

pub fn load(app: &App, folder: &str) {
    if state(|s| !s.items.contains_key(folder)) {
        refresh(app, folder);
    }
}

pub fn refresh(app: &App, folder: &str) {
    let job = state(|s| {
        if !s.loading.insert(folder.into()) {
            return None;
        }
        let key: Option<Key> = s.vault.folders.iter().find(|f| f.id == folder)?.key.clone();
        Some((s.session.clone()?, key?))
    });
    let Some((session, key)) = job else { return };
    let (id, owner) = (folder.to_string(), Arc::downgrade(&session));
    let wanted = id.clone();
    background(
        app,
        move || {
            let mut items = session.items(&id, &key)?;
            items.sort_by(|a, b| search::natural(&a.meta.name, &b.meta.name));
            Ok::<_, Failure>(items)
        },
        move |app, result| {
            let same =
                state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())) && s.loading.remove(&wanted));
            if !same {
                return;
            }
            match result {
                Ok(items) => {
                    let (visible, open) = state(|s| {
                        s.items.insert(wanted.clone(), items);
                        (s.view == wanted || s.collection(), s.open.contains(&wanted))
                    });
                    if visible {
                        show_items(app);
                    }
                    log::show_log(app);
                    if open {
                        show_tree(app);
                    }
                }
                Err(e) => failed(app, &e),
            }
        },
    );
}

pub fn show_items(app: &App) {
    show_rows_only(app);
    select_first(app);
}

pub fn show_rows_only(app: &App) {
    fill(app);
    moves::sync(app);
}

fn fill(app: &App) {
    if state(|s| s.view == TRASH) {
        return trash::rows(app);
    }
    if state(|s| s.view == APPROVALS) {
        return approvals::rows(app);
    }
    if app.get_compact() && state(|s| s.view == ALL) {
        return mini::rows(app);
    }
    let filter = app.get_filter().trim().to_lowercase();
    let find = app.get_find().trim().to_lowercase();
    let (rows, loading) = state(|s| {
        let row = |i: &Item, sub: String| {
            let (tile, ink) = palette::tile(&i.meta.name);
            let flag = if i.pending.is_some() {
                "pending"
            } else if i.rotate {
                "rotate"
            } else if s.vault.favorites.contains(&i.id) {
                "favorite"
            } else {
                ""
            };
            ItemRow {
                id: i.id.as_str().into(),
                name: i.meta.name.as_str().into(),
                sub: sub.into(),
                kind: Some(entry::subtitle(&i.meta))
                    .filter(|x| s.collection() && !x.is_empty())
                    .unwrap_or_else(|| entry::kind_label(&i.meta.kind))
                    .into(),
                letter: palette::letter(&i.meta.name).into(),
                brand: entry::brand(&i.meta).into(),
                tile,
                ink,
                picture: icon_key(item::icon_domain(&i.meta)).into(),
                flag: flag.into(),
                ..ItemRow::default()
            }
        };
        if !s.collection() {
            let items = s.items.get(&s.view);
            let rows: Vec<_> =
                items.into_iter().flatten().filter(|i| search::in_folder(i, &filter)).map(|i| row(i, entry::subtitle(&i.meta))).collect();
            return (rows, items.is_none());
        }
        if s.view == REPORT {
            let Some(report) = &s.report else { return (Vec::new(), false) };
            let shown = report.shown().into_iter().filter_map(|(id, issues)| {
                let (f, i) = s.locate(&id)?;
                let path = s.vault.path(f);
                let on = search::everywhere(i, &path, &entry::kind_label(&i.meta.kind), &filter);
                let [breached, weak, reused, rotate, old] = issues.all();
                on.then(|| ItemRow { checked: true, issues: Issues { breached, weak, reused, rotate, old }, ..row(i, path) })
            });
            return (shown.collect(), report.rows.is_none() || s.waiting());
        }
        let mut found = Vec::new();
        for f in s.vault.folders.iter().filter(|f| s.everywhere() || f.group.as_ref() == Some(&s.view)) {
            let path = s.vault.path(f);
            for i in s.items.get(&f.id).into_iter().flatten() {
                let label = entry::kind_label(&i.meta.kind);
                let wanted = if s.view == SEARCH {
                    search::everywhere(i, &path, &label, &find)
                } else {
                    (s.view != FAVORITES || s.vault.favorites.contains(&i.id)) && search::everywhere(i, &path, &label, &filter)
                };
                if wanted {
                    found.push((i, path.clone()));
                }
            }
        }
        found.sort_by(|a, b| search::natural(&a.0.meta.name, &b.0.meta.name));
        (found.into_iter().map(|(i, path)| row(i, path)).collect(), s.waiting())
    });
    if app.get_folder().id == SEARCH {
        let mut folder = app.get_folder();
        folder.group = tf("search.found", &[("count", &rows.len().to_string())]).into();
        app.set_folder(folder);
    }
    app.set_loading(loading);
    app.set_items(model(rows));
}

pub fn select_first(app: &App) {
    use slint::Model;
    let rows = app.get_items();
    let current = app.get_item();
    let gone = current.is_empty() || !rows.iter().any(|r| r.id == current);
    let first = rows.row_data(0).map(|r| r.id);
    if state(|s| s.editor.is_some() || s.view == TRASH || s.view == APPROVALS || (s.collection() && s.waiting())) {
        return;
    }
    match first {
        Some(id) if gone && (current.is_empty() || app.get_folder().collection) => open_item(app, &id),
        None if app.get_folder().collection => {
            state(State::forget_item);
            app.set_item("".into());
        }
        _ => {}
    }
}

pub fn refresh_folder(app: &App, folder: &str, items: Option<Vec<Item>>) {
    state(|s| match items {
        Some(mut items) => {
            items.sort_by(|a, b| search::natural(&a.meta.name, &b.meta.name));
            s.items.insert(folder.into(), items);
        }
        None => {
            s.items.remove(folder);
        }
    });
    let (visible, stale) = state(|s| (s.view == folder || s.collection(), !s.items.contains_key(folder)));
    if stale {
        load(app, folder);
    }
    if visible {
        show_rows_only(app);
    }
    show_tree(app);
}
