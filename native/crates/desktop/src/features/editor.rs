use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::items::detail::{open_item, reveal};
use crate::features::items::list::{refresh_folder, show_items};
use crate::features::pictures::icon_key;
use crate::i18n::t;
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{entry, errors, palette};
use crate::{App, CardView, DraftView, EditRow, Gen, PasskeyRow, Tags, TypeRow};
use passtuck_api::Failure;
use passtuck_core::security::{generator, strength};
use passtuck_core::vault::{card, item, template, BadTotp, Editor, FieldDef, Kind, Meta};
use slint::{ComponentHandle, Model, ModelRc, SharedString, TimerMode};
use std::time::Duration;

const ICON_WAIT: Duration = Duration::from_millis(700);

pub fn editing<T>(f: impl FnOnce(&mut Editor) -> T) -> Option<T> {
    state(|s| s.editor.as_mut().map(f))
}

pub fn close_editor(app: &App) {
    state(|s| {
        s.editor = None;
        s.draft_icon = None;
        s.draft_wait.stop();
    });
    app.set_draft(DraftView::default());
    app.set_edit_rows(ModelRc::default());
    app.set_edit_tags(ModelRc::default());
    app.global::<Tags>().set_hints(ModelRc::default());
    app.set_passkeys(ModelRc::default());
    app.set_edit_card(CardView::default());
    app.set_gen(Gen::default());
    for clear in [App::set_edit_name, App::set_edit_notes, App::set_edit_tag] {
        clear(app, SharedString::default());
    }
}

pub fn start_editor(app: &App, editor: Editor) {
    let (name, notes) = (editor.name.as_str().into(), editor.notes.as_str().into());
    close_editor(app);
    state(|s| s.editor = Some(editor));
    app.set_edit_name(name);
    app.set_edit_notes(notes);
    show_rows(app);
    show_passkeys(app);
    change_tags(app, |_| {});
    show_draft(app);
}

pub fn add_item(app: &App) {
    let editor = state(|s| {
        s.forget_item();
        Editor::create(&s.view)
    });
    app.set_error("".into());
    app.set_item("".into());
    start_editor(app, editor);
}

pub fn edit_item(app: &App) {
    reveal(app, "edit", None, |app, secret| {
        let editor = state(|s| s.current().map(|(f, i)| Editor::open(&f.id, i.id.clone(), i.meta.clone(), secret)));
        if let Some(editor) = editor {
            start_editor(app, editor);
        }
    });
}

pub fn cancel_edit(app: &App) {
    close_editor(app);
    if state(|s| s.item.is_none()) {
        show_items(app);
    }
}

fn draft_icon(app: &App) -> String {
    let now = editing(|e| {
        let fields = ["url", "domain", "host"].map(|k| (k.to_string(), e.value(k).to_string()));
        icon_key(item::icon_domain(&Meta { kind: e.kind.clone(), fields: fields.into(), ..Meta::default() }))
    })
    .unwrap_or_default();
    let weak = app.as_weak();
    state(|s| {
        let settled = s.draft_icon.get_or_insert_with(|| now.clone()).clone();
        if settled == now {
            s.draft_wait.stop();
        } else {
            s.draft_wait.start(TimerMode::SingleShot, ICON_WAIT, move || {
                state(|s| s.draft_icon = Some(now.clone()));
                if let Some(app) = weak.upgrade() {
                    show_draft(&app);
                }
            });
        }
        settled
    })
}

pub fn show_draft(app: &App) {
    let icon_name = draft_icon(app);
    let name = app.get_edit_name();
    let shown = editing(|e| {
        e.name = name.as_str().into();
        let title = if name.trim().is_empty() { "?" } else { name.as_str() };
        let (tile, ink) = palette::tile(title);
        let is_card = e.kind == "card";
        let number = e.value("cardNumber");
        let brand = if is_card { card::detect_brand(number) } else { "" };
        let types: Vec<_> = template::TYPES
            .iter()
            .map(|(id, i)| TypeRow { id: (*id).into(), label: entry::kind_label(id).into(), icon: icon(i), on: *id == e.kind })
            .collect();
        let draft = DraftView {
            active: true,
            is_new: e.is_new,
            kind: e.kind.as_str().into(),
            kind_label: entry::kind_label(&e.kind).into(),
            letter: palette::letter(title).into(),
            tile,
            ink,
            brand: brand.into(),
            picture: icon_name.as_str().into(),
            saving: e.saving,
            error: e.error.as_str().into(),
            note_placeholder: t("ph.notes").into(),
            name_placeholder: t(&format!("ph.name.{}", e.kind)).into(),
            passkey_removed: !e.dropped.is_empty(),
        };
        let bank = if e.value("bank").is_empty() { &e.name } else { e.value("bank") };
        let digits = card::group_digits(number, brand);
        let card = CardView {
            shown: is_card,
            brand: brand.into(),
            bank: bank.into(),
            number: if digits.is_empty() { "•••• •••• •••• ••••".into() } else { digits.into() },
            holder: e.value("cardholder").into(),
            expiry: e.value("expiry").into(),
            ..CardView::default()
        };
        (draft, types, card)
    });
    let Some((draft, types, card)) = shown else { return };
    if app.get_draft().kind != draft.kind || !app.get_draft().active {
        app.set_types(model(types));
    }
    app.set_edit_card(card);
    app.set_draft(draft);
}

pub fn show_passkeys(app: &App) {
    let rows = editing(|e| e.passkeys()).unwrap_or_default();
    app.set_passkeys(model(rows.into_iter().map(|(id, label)| PasskeyRow { id: id.into(), label: label.into() }).collect()));
}

pub fn change_tags(app: &App, change: impl FnOnce(&mut Editor)) {
    let tags = editing(|e| {
        change(e);
        e.tags.iter().map(|t| t.as_str().into()).collect::<Vec<SharedString>>()
    });
    app.set_edit_tags(model(tags.unwrap_or_default()));
}

pub fn look_tags(app: &App, typed: &str) {
    let found = state(|s| {
        let editor = s.editor.as_ref()?;
        let known = s.items.values().flatten().flat_map(|i| i.meta.tags.iter());
        Some(editor.suggest(known, typed))
    });
    let page = app.global::<Tags>();
    page.set_at(-1);
    page.set_hints(model(found.unwrap_or_default().into_iter().map(SharedString::from).collect()));
}

pub fn pick_tag(app: &App, tag: &str) {
    app.set_edit_tag("".into());
    app.global::<Tags>().set_hints(ModelRc::default());
    change_tags(app, |e| {
        e.add_tag(tag);
    });
}

pub fn edit_row(e: &Editor, f: &FieldDef) -> EditRow {
    use Kind;
    let value = e.value(f.key);
    let level = if f.kind == Kind::Password { strength::rate(value) } else { "" };
    let kind = match f.kind {
        Kind::Text | Kind::Url => "text",
        Kind::Number => "number",
        Kind::Password => "password",
        Kind::Totp => "totp",
        Kind::Area => "area",
        Kind::CardNumber => "cardNumber",
        Kind::Expiry => "expiry",
        Kind::Code => "code",
    };
    let bad = f.kind == Kind::CardNumber && value.chars().filter(char::is_ascii_digit).count() >= 13 && !card::luhn(value);
    EditRow {
        key: f.key.into(),
        label: entry::field_title(f).into(),
        icon: icon(f.icon),
        kind: kind.into(),
        placeholder: entry::placeholder(&e.kind, f).into(),
        value: value.into(),
        mono: f.secret || f.kind == Kind::Expiry,
        toggles: matches!(f.kind, Kind::Password | Kind::Code),
        shown: e.shown.contains(f.key),
        level: level.into(),
        level_text: if level.is_empty() { "".into() } else { t(&format!("strength.{level}")).into() },
        warn: if bad { t("card.badNumber").into() } else { "".into() },
        generator: e.generator.as_deref() == Some(f.key),
    }
}

pub fn show_rows(app: &App) {
    let rows = editing(|e| template::template(&e.kind).iter().map(|f| edit_row(e, f)).collect::<Vec<_>>());
    app.set_edit_rows(model(rows.unwrap_or_default()));
}

pub fn change_row(app: &App, n: i32, change: impl FnOnce(&mut Editor, &EditRow)) {
    use slint::Model;
    let rows = app.get_edit_rows();
    let Some(row) = rows.row_data(n as usize) else { return };
    let next = editing(|e| {
        change(e, &row);
        template::template(&e.kind).iter().find(|f| f.key == row.key.as_str()).map(|f| edit_row(e, f))
    });
    if let Some(next) = next.flatten().filter(|next| *next != row) {
        rows.set_row_data(n as usize, next);
    }
}

pub fn edited(app: &App, n: i32) {
    change_row(app, n, |e, row| {
        let value = row.value.as_str();
        let digits = |max: usize| value.chars().filter(char::is_ascii_digit).take(max).collect::<String>();
        let clean = match row.kind.as_str() {
            "cardNumber" => card::group_digits(&digits(19), card::detect_brand(value)),
            "expiry" => card::format_expiry(value, e.value("expiry")),
            "code" => digits(if row.key == "cvv" { 4 } else { 8 }),
            _ => value.into(),
        };
        e.put(row.key.as_str(), clean);
    });
    let key = app.get_edit_rows().row_data(n as usize).map(|r| r.key).unwrap_or_default();
    if app.get_draft().kind == "card" || matches!(key.as_str(), "url" | "domain" | "host") {
        show_draft(app);
    }
}

pub fn generate(app: &App, options: &Gen) {
    let sets = [options.lower, options.upper, options.digits, options.symbols];
    if let Some(value) = generator::password(options.length.clamp(8, 64) as usize, sets) {
        app.set_gen(Gen { value: value.as_str().into(), ..options.clone() });
    }
}

pub fn save(app: &App) {
    app.invoke_add_tag();
    let notes = app.get_edit_notes();
    let name = app.get_edit_name();
    let found = state(|s| {
        let (session, editor) = (s.session.clone()?, s.editor.as_mut()?);
        if editor.saving {
            return None;
        }
        editor.notes = notes.into();
        editor.name = name.into();
        let key = s.vault.folders.iter().find(|f| f.id == editor.folder)?.key.clone()?;
        let unnamed = entry::kind_label(&editor.kind);
        match editor.ready(&unnamed) {
            Ok(ready) => {
                editor.saving = true;
                editor.error.clear();
                Some((session, key, editor.folder.clone(), editor.is_new, ready))
            }
            Err(BadTotp) => {
                editor.error = t("item.badTotp");
                None
            }
        }
    });
    show_draft(app);
    let Some((session, key, folder, is_new, ready)) = found else { return };
    let (id, place) = (ready.id.clone(), folder.clone());
    background(
        app,
        move || {
            let pending = session.save(&folder, &key, &ready, is_new)?;
            Ok::<_, Failure>((pending, session.items(&folder, &key).ok()))
        },
        move |app, result| {
            let current = editing(|e| e.id == id).unwrap_or(false);
            match result {
                Ok((pending, items)) => {
                    refresh_folder(app, &place, items);
                    toast(app, &t(if pending { "chg.sent" } else { "set.saved" }));
                    if current {
                        close_editor(app);
                        app.set_item("".into());
                        if pending && is_new {
                            show_items(app);
                        } else {
                            open_item(app, &id);
                        }
                    }
                }
                Err(e) if matches!(e, Failure::Code(401, _)) => failed(app, &e),
                Err(e) if current => {
                    editing(|x| {
                        x.saving = false;
                        x.error = errors::text(&e);
                    });
                    show_draft(app);
                }
                Err(e) => toast(app, &errors::text(&e)),
            }
        },
    );
}
