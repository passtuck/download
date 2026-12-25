use crate::app::feedback::failed;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::approvals::{self, APPROVALS};
use crate::features::editor::close_editor;
use crate::features::pictures::icon_key;
use crate::features::report::show_notices;
use crate::features::sidebar::show_tree;
use crate::features::trash::{self, TRASH};
use crate::i18n::t;
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, entry, palette};
use crate::{App, CardView, Detail, FieldRow};
use passtuck_core::security::strength;
use passtuck_core::security::totp::Totp;
use passtuck_core::vault::{card, item, template, Kind, Secret};
use slint::{ComponentHandle, SharedString, TimerMode};
use std::time::Duration;

pub fn open_item(app: &App, id: &str) {
    if state(|s| s.view == TRASH) {
        return trash::select(app, id);
    }
    if state(|s| s.view == APPROVALS) {
        return approvals::select(app, id);
    }
    close_editor(app);
    let has_totp = state(|s| {
        s.forget_item();
        s.item = Some(id.into());
        s.current().is_some_and(|(_, i)| {
            template::template(&i.meta.kind).iter().any(|f| f.kind == Kind::Totp && template::has_field(&i.meta, f))
                && i.meta.secret_keys.is_some()
        })
    });
    app.set_error("".into());
    show_detail(app);
    app.set_item(id.into());
    if state(|s| s.open.contains(&s.view)) {
        show_tree(app);
    }
    if has_totp {
        reveal(app, "totp", None, |app, secret| {
            let code = secret.fields.get("totp").and_then(|v| Totp::parse(v));
            let weak = app.as_weak();
            state(|s| {
                s.totp = code;
                s.tick.start(TimerMode::Repeated, Duration::from_secs(1), move || {
                    if let Some(app) = weak.upgrade() {
                        tick(&app);
                    }
                });
            });
            show_detail(app);
        });
    }
}

pub fn code_text(code: &str) -> String {
    let half = code.len() / 2;
    format!("{} {}", &code[..half], &code[half..])
}

pub fn tick(app: &App) {
    use slint::Model;
    let Some((code, left)) = state(|s| s.totp.as_ref().map(Totp::now)) else { return };
    let fields = app.get_fields();
    let found = fields.iter().enumerate().find(|(_, f)| f.totp);
    if let Some((n, mut row)) = found {
        row.value = code_text(&code).into();
        row.left = left;
        fields.set_row_data(n, row);
    }
}

pub fn show_detail(app: &App) {
    if state(|s| s.view == TRASH) {
        return trash::detail(app);
    }
    if state(|s| s.view == APPROVALS) {
        return approvals::detail(app);
    }
    let content = state(|s| {
        let (folder, item) = s.current()?;
        let meta = &item.meta;
        let (tile, ink) = palette::tile(&meta.name);
        let kind = entry::kind_label(&meta.kind);
        let movable = s.vault.folders.iter().any(|f| f.id != folder.id && f.key.is_some() && f.can("create"));
        let detail = Detail {
            id: item.id.as_str().into(),
            name: meta.name.as_str().into(),
            kind: if s.collection() { format!("{kind} · {}", s.vault.path(folder)) } else { kind }.into(),
            letter: palette::letter(&meta.name).into(),
            brand: entry::brand(meta).into(),
            tile,
            ink,
            picture: icon_key(item::icon_domain(meta)).into(),
            site: item::site(meta).unwrap_or_default().into(),
            favorite: s.vault.favorites.contains(&item.id),
            can_edit: folder.can("edit"),
            can_delete: folder.can("delete"),
            can_move: folder.can("delete") && movable,
            in_collection: s.collection() && !app.get_compact(),
            has_notes: meta.has_notes != Some(false),
            notes: match s.secret.as_ref().filter(|_| s.notes_shown) {
                Some(secret) if secret.notes.is_empty() => t("item.noNotes").into(),
                Some(secret) => secret.notes.as_str().into(),
                None => "".into(),
            },
            notes_shown: s.notes_shown,
            updated: dates::date(&item.updated_at).into(),
            created: dates::date(&item.created_at).into(),
            rotate: item.rotate,
            pending: item.pending.as_ref().map(approvals::notice).unwrap_or_default().into(),
            can_withdraw: item.pending.as_ref().is_some_and(|p| p.mine),
        };
        let revealed = |key: &str| s.secret.as_ref().filter(|_| s.shown.contains(key)).and_then(|x| x.fields.get(key));
        let has = |key: &str| meta.secret_keys.as_ref().is_none_or(|keys| keys.iter().any(|k| k == key));
        let text = |key: &str| meta.fields.get(key).cloned().unwrap_or_default();
        let is_card = meta.kind == "card";
        let fields = template::template(&meta.kind)
            .iter()
            .filter(|f| template::has_field(meta, f) && f.kind != Kind::CardNumber)
            .filter(|f| f.kind != Kind::Totp || meta.secret_keys.is_some())
            .map(|f| {
                let totp = f.kind == Kind::Totp;
                let value = if f.secret { revealed(f.key) } else { meta.fields.get(f.key) };
                let now = s.totp.as_ref().filter(|_| totp).map(Totp::now);
                let level = if f.kind == Kind::Password {
                    value.map_or_else(|| meta.strength.get(f.key).cloned().unwrap_or_default(), |v| strength::rate(v).into())
                } else {
                    String::new()
                };
                FieldRow {
                    key: f.key.into(),
                    label: entry::field_title(f).into(),
                    value: match (&now, value) {
                        (Some((code, _)), _) => code_text(code).into(),
                        _ if totp => "••• •••".into(),
                        (_, Some(v)) => v.as_str().into(),
                        _ if f.kind == Kind::Code => "••••".into(),
                        _ => "•".repeat(12).into(),
                    },
                    icon: icon(f.icon),
                    secret: f.secret,
                    shown: f.secret && value.is_some(),
                    link: f.kind == Kind::Url,
                    mono: f.secret,
                    totp,
                    left: now.map_or(30, |(_, left)| left),
                    strength: level.into(),
                }
            })
            .collect::<Vec<_>>();
        let (state_name, status) = entry::expiry(meta.fields.get("expiry"));
        let number = revealed("cardNumber");
        let card = CardView {
            shown: is_card,
            brand: entry::brand(meta).into(),
            bank: Some(text("bank")).filter(|b| !b.is_empty()).unwrap_or_else(|| meta.name.clone()).into(),
            number: number.map_or_else(|| entry::masked_card(meta), |n| card::group_digits(n, &entry::brand(meta))).into(),
            revealed: number.is_some(),
            holder: text("cardholder").into(),
            expiry: text("expiry").into(),
            state: state_name.into(),
            status: status.into(),
            last4: meta.card.as_ref().map(|c| c.last4.clone()).unwrap_or_default().into(),
            has_number: has("cardNumber"),
            has_cvv: has("cvv"),
            has_holder: !text("cardholder").is_empty(),
        };
        let tags: Vec<SharedString> = meta.tags.iter().map(|x| x.as_str().into()).collect();
        Some((detail, fields, card, tags))
    });
    if let Some((detail, fields, card, tags)) = content {
        app.set_detail(detail);
        app.set_fields(model(fields));
        app.set_card(card);
        app.set_tags(model(tags));
    }
    show_notices(app);
}

pub fn reveal(app: &App, action: &'static str, field: Option<String>, done: impl FnOnce(&App, Secret) + Send + 'static) {
    let found = state(|s| {
        let (folder, item) = s.current()?;
        Some((s.session.clone()?, folder.key.clone()?, item.id.clone()))
    });
    let Some((session, key, id)) = found else { return };
    let wanted = id.clone();
    background(
        app,
        move || session.secret(&id, &key, action, field.as_deref()),
        move |app, result| {
            if state(|s| s.item.as_ref() != Some(&wanted)) {
                return;
            }
            match result {
                Ok(secret) => done(app, secret),
                Err(e) => failed(app, &e),
            }
        },
    );
}

pub fn toggle_field(app: &App, key: &str) {
    if state(|s| s.shown.remove(key)) {
        return show_detail(app);
    }
    let key = key.to_string();
    reveal(app, "show", Some(key.clone()), move |app, secret| {
        state(|s| {
            s.secret = Some(secret);
            s.shown.insert(key);
        });
        show_detail(app);
    });
}

pub fn show_notes(app: &App) {
    reveal(app, "notes", None, |app, secret| {
        state(|s| {
            s.secret = Some(secret);
            s.notes_shown = true;
        });
        show_detail(app);
    });
}
