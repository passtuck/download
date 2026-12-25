use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::items::clipboard::copy;
use crate::features::items::detail::{reveal, show_detail};
use crate::features::items::list::show_items;
use crate::features::offline;
use crate::features::sidebar::show_tree;
use crate::i18n::{t, tf};
use crate::presentation::entry;
use crate::{App, Ask};
use passtuck_core::vault::{template, Kind};

pub fn event(app: &App, action: &'static str, field: &str) {
    let found = state(|s| Some((s.session.clone()?, s.item.clone()?)));
    if let Some((session, id)) = found {
        let field = field.to_string();
        background(app, move || session.event(&id, action, &field), |_, ()| {});
    }
}

pub fn copy_field(app: &App, key: &str) {
    let found = state(|s| {
        let (_, item) = s.current()?;
        let def = template::template(&item.meta.kind).into_iter().find(|f| f.key == key)?;
        let open = if def.kind == Kind::Totp {
            Some(s.totp.as_ref()?.now().0)
        } else {
            item.meta.fields.get(key).cloned().filter(|_| !def.secret)
        };
        Some((entry::field_title(&def), open))
    });
    match found {
        Some((label, Some(value))) => {
            copy(app, value, &if key == "totp" { t("set.tfaCode") } else { label });
            event(app, "copy", key);
        }
        Some((label, None)) => {
            let key = key.to_string();
            reveal(app, "copy", Some(key.clone()), move |app, secret| {
                if let Some(value) = secret.fields.get(&key) {
                    copy(app, value.clone(), &label);
                }
            });
        }
        None => {}
    }
}

pub fn favorite(app: &App) {
    if offline::denied(app) {
        return;
    }
    let found = state(|s| {
        let (session, id) = (s.session.clone()?, s.item.clone()?);
        let on = !s.vault.favorites.remove(&id);
        if on {
            s.vault.favorites.insert(id.clone());
        }
        Some((session, id, on))
    });
    let Some((session, id, on)) = found else { return };
    let refresh = |app: &App| {
        show_tree(app);
        show_items(app);
        show_detail(app);
    };
    refresh(app);
    let undo = id.clone();
    background(
        app,
        move || session.favorite(&id, on),
        move |app, result| match result {
            Ok(()) => toast(app, &t(if on { "fav.added" } else { "fav.removed" })),
            Err(e) => {
                state(|s| if on { s.vault.favorites.remove(&undo) } else { s.vault.favorites.insert(undo) });
                refresh(app);
                failed(app, &e);
            }
        },
    );
}

pub fn ask_remove(app: &App) {
    let Some(name) = state(|s| Some(s.current()?.1.meta.name.clone())) else { return };
    app.set_ask(Ask {
        shown: true,
        title: t("project.deleteItemTitle").into(),
        text: tf("project.deleteItemText", &[("name", &name)]).into(),
        action: t("common.delete").into(),
        kind: "item".into(),
        ..Ask::default()
    });
}

pub fn remove(app: &App) {
    let found = state(|s| {
        let (folder, item) = s.current()?;
        Some((s.session.clone()?, folder.id.clone(), item.id.clone(), s.vault.seal_label(&item.meta.name).ok()?))
    });
    let Some((session, folder, id, label)) = found else { return };
    let gone = id.clone();
    background(
        app,
        move || session.delete(&id, &label),
        move |app, result| match result {
            Ok(pending) => {
                if !pending {
                    state(|s| {
                        if let Some(items) = s.items.get_mut(&folder) {
                            items.retain(|i| i.id != gone);
                        }
                        s.vault.favorites.remove(&gone);
                        if s.item.as_ref() == Some(&gone) {
                            s.forget_item();
                        }
                    });
                    if app.get_item() == gone.as_str() {
                        app.set_item("".into());
                    }
                    show_items(app);
                    show_tree(app);
                }
                toast(app, &t(if pending { "chg.sent" } else { "project.deleted" }));
            }
            Err(e) => failed(app, &e),
        },
    );
}
