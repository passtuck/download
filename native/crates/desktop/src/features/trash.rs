use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::pictures::icon_key;
use crate::features::sidebar::show_tree;
use crate::i18n::{plural, t, tf};
use crate::presentation::models::model;
use crate::presentation::{dates, entry, palette};
use crate::{App, Ask, ItemRow, TrashView};
use chrono::{DateTime, TimeDelta, Utc};
use passtuck_api::folders::labelled;
use passtuck_api::{Change, Failure, TrashKeys};
use passtuck_core::vault::{item, Trashed};
use serde_json::json;
use slint::{Color, SharedString};

pub const TRASH: &str = "trash";

pub fn expires(entry: &Trashed, days: i32) -> Option<DateTime<Utc>> {
    let at = DateTime::parse_from_rfc3339(&entry.at).ok()?;
    Some(at.with_timezone(&Utc) + TimeDelta::days(days.into()))
}

pub fn left(entry: &Trashed, days: i32) -> i32 {
    let ms = expires(entry, days).map_or(0, |at| (at - Utc::now()).num_milliseconds());
    (ms.max(0) as f64 / 86_400_000.).ceil() as i32
}

fn picture(entry: &Trashed) -> SharedString {
    icon_key(entry.meta.as_ref().and_then(item::icon_domain)).into()
}

pub fn look(entry: &Trashed) -> (SharedString, Color, Color, SharedString) {
    let (tile, ink) = palette::tile(&entry.name);
    let brand = entry.meta.as_ref().map_or_else(|| "folder".into(), entry::brand);
    (palette::letter(&entry.name).into(), tile, ink, brand.into())
}

pub fn rows(app: &App) {
    let query = app.get_filter().trim().to_lowercase();
    let (rows, days, loading) = state(|s| {
        let Some(trash) = &s.trash else { return (Vec::new(), 30, true) };
        let matches = |e: &&Trashed| query.is_empty() || e.name.to_lowercase().contains(&query) || e.place.to_lowercase().contains(&query);
        let row = |e: &Trashed| {
            let (letter, tile, ink, brand) = look(e);
            let left = left(e, trash.days);
            ItemRow {
                id: e.id.as_str().into(),
                name: e.name.as_str().into(),
                sub: if e.meta.is_none() { plural("trash.folderItems", e.count) } else { e.place.clone() }.into(),
                days: plural("trash.daysShort", left).into(),
                soon: left <= 3,
                letter,
                tile,
                ink,
                brand,
                picture: picture(e),
                ..ItemRow::default()
            }
        };
        (trash.entries.iter().filter(matches).map(row).collect(), trash.days, false)
    });
    let mut folder = app.get_folder();
    folder.group = plural("trash.keepDays", days).into();
    folder.empty_text = plural("trash.hint", days).into();
    app.set_folder(folder);
    app.set_loading(loading);
    app.set_items(model(rows));
}

pub fn detail(app: &App) {
    let id = app.get_item();
    let shown = state(|s| {
        let trash = s.trash.as_ref()?;
        let entry = trash.entries.iter().find(|e| e.id == id.as_str())?;
        let (letter, tile, ink, brand) = look(entry);
        Some(TrashView {
            name: entry.name.as_str().into(),
            picture: picture(entry),
            kind: entry.meta.as_ref().map_or_else(|| t("trash.folder"), |m| entry::kind_label(&m.kind)).into(),
            folder: entry.meta.is_none(),
            letter,
            tile,
            ink,
            brand,
            place: if entry.meta.is_none() { plural("trash.items", entry.count) } else { entry.place.clone() }.into(),
            by: entry.by.as_deref().unwrap_or("—").into(),
            deleted: dates::date(&entry.at).into(),
            purge: expires(entry, trash.days).map(|d| dates::date(&d.to_rfc3339())).unwrap_or_default().into(),
            left: plural("trash.daysLeft", left(entry, trash.days)).into(),
            busy: s.trash_busy,
        })
    });
    match shown {
        Some(trash) => app.set_trashed(trash),
        None => {
            app.set_item("".into());
            app.set_trashed(TrashView::default());
        }
    }
}

pub fn select(app: &App, id: &str) {
    app.set_error("".into());
    app.set_item(id.into());
    detail(app);
}

pub fn load(app: &App) {
    let Some((session, keys)) = state(|s| Some((s.session.clone()?, TrashKeys::of(&s.vault)))) else { return };
    let owner = keys.org.clone();
    background(
        app,
        move || session.trash(&keys),
        move |app, result| {
            if state(|s| s.view != TRASH || s.vault.org.id != owner) {
                return;
            }
            match result {
                Ok(trash) => {
                    state(|s| s.trash = Some(trash));
                    rows(app);
                    detail(app);
                }
                Err(e) => failed(app, &e),
            }
        },
    );
}

pub fn selected(app: &App) -> Option<(String, String, &'static str)> {
    let id = app.get_item();
    state(|s| {
        let entry = s.trash.as_ref()?.entries.iter().find(|e| e.id == id.as_str())?;
        Some((entry.id.clone(), entry.name.clone(), if entry.meta.is_none() { "projects" } else { "items" }))
    })
}

pub fn apply(app: &App, change: Result<Change, Failure>, message: String) {
    let session = state(|s| {
        if s.trash_busy {
            return None;
        }
        s.trash_busy = s.session.is_some();
        s.session.clone()
    });
    let Some(session) = session else { return };
    detail(app);
    background(
        app,
        move || session.apply(change?),
        move |app, result| {
            state(|s| s.trash_busy = false);
            match result {
                Ok(_) => {
                    state(|s| s.items.clear());
                    if state(|s| s.view == TRASH) {
                        app.set_item("".into());
                        app.set_reading(false);
                        load(app);
                    }
                    folders::reload(app, None);
                    show_tree(app);
                    toast(app, &message);
                }
                Err(e) => {
                    detail(app);
                    failed(app, &e);
                }
            }
        },
    );
}

pub fn restore(app: &App) {
    if let Some((id, name, kind)) = selected(app) {
        let change = Change { method: "POST", path: format!("/api/{kind}/{id}/restore"), body: json!({}) };
        apply(app, Ok(change), tf("trash.restored", &[("name", &name)]));
    }
}

pub fn ask_purge(app: &App) {
    if let Some((id, name, kind)) = selected(app) {
        let text = if kind == "projects" { "trash.purgeFolderText" } else { "trash.purgeItemText" };
        app.set_ask(Ask {
            shown: true,
            title: t("trash.purgeTitle").into(),
            text: tf(text, &[("name", &name)]).into(),
            action: t("trash.purge").into(),
            kind: "purge".into(),
            id: id.into(),
            name: name.into(),
        });
    }
}

pub fn purge(app: &App) {
    if let Some((id, name, kind)) = selected(app) {
        let change = state(|s| labelled(&s.vault, format!("/api/{kind}/{id}/purge"), &name));
        apply(app, change, t("trash.purged"));
    }
}
