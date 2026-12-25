use crate::app::bind::bind;
use crate::app::feedback::{failed, toast};
use crate::app::state::{state, State};
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::items::detail::{open_item, show_detail};
use crate::features::items::list::refresh_folder;
use crate::features::navigation::open_view;
use crate::features::pictures::icon_key;
use crate::i18n::{plural, t, tf};
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, entry, errors, palette};
use crate::{App, Approvals, Ask, ChangeView, DiffRow, ItemRow};
use passtuck_api::{Failure, ReviewKeys, Session};
use passtuck_core::vault::review::{Label, Review};
use passtuck_core::vault::{item, Secret};
use slint::{Color, ComponentHandle, ModelRc, SharedString};
use std::sync::{Arc, Weak};

pub const APPROVALS: &str = "approvals";

const MAX_COMMENT: usize = 500;

const MASK: &str = "••••••••••";

#[derive(Default)]
pub struct ApprovalsState {
    list: Option<Vec<Review>>,
    decides: bool,
    history: bool,
    old: Option<Secret>,
    revealed: bool,
    busy: bool,
}

impl ApprovalsState {
    fn shown(&self) -> impl Iterator<Item = &Review> {
        self.list.iter().flatten().filter(|r| r.pending() != self.history)
    }

    fn find(&self, id: &str) -> Option<&Review> {
        self.shown().find(|r| r.id == id)
    }

    fn hide(&mut self) {
        self.old = None;
        self.revealed = false;
    }
}

fn mark(kind: &str) -> &'static str {
    match kind {
        "item.create" => "plus",
        "item.import" => "upload",
        "item.update" => "edit",
        "item.move" => "folderMove",
        _ => "trash",
    }
}

fn folder(s: &State, id: &str) -> Option<String> {
    s.vault.folders.iter().find(|f| f.id == id).map(|f| s.vault.path(f))
}

fn name(s: &State, r: &Review) -> String {
    match r.kind.as_str() {
        "project.delete" => s.vault.folders.iter().find(|f| f.id == r.folder).map(|f| f.name.clone()),
        "item.import" => Some(plural("chg.importName", r.count as i32)),
        _ => r.meta().map(|m| m.name.clone()),
    }
    .unwrap_or_else(|| "—".into())
}

struct Look {
    letter: SharedString,
    tile: Color,
    ink: Color,
    brand: SharedString,
    picture: SharedString,
}

fn look(r: &Review, name: &str) -> Look {
    let (tile, ink) = palette::tile(name);
    let brand = match r.kind.as_str() {
        "project.delete" => "folder".into(),
        "item.import" => "upload".into(),
        _ => r.meta().map(entry::brand).unwrap_or_default(),
    };
    let picture = icon_key(r.meta().and_then(item::icon_domain));
    Look { letter: palette::letter(name).into(), tile, ink, brand: brand.into(), picture: picture.into() }
}

fn author(r: &Review) -> String {
    let email = r.author.clone().unwrap_or_else(|| "—".into());
    if r.mine {
        format!("{email} ({})", t("chg.you"))
    } else {
        email
    }
}

fn decided(r: &Review) -> String {
    if r.pending() {
        return String::new();
    }
    let by = r.decided_by.as_deref().unwrap_or("—");
    let at = r.decided_at.as_deref().map(dates::date).unwrap_or_default();
    let text = tf(&format!("chg.decided.{}", r.status), &[("date", &at), ("by", by)]);
    match r.comment.as_deref().filter(|c| !c.is_empty()) {
        Some(comment) => format!("{text}\n«{comment}»"),
        None => text,
    }
}

pub fn rows(app: &App) {
    let found = state(|s| {
        let x = s.approvals.as_ref()?;
        let row = |r: &Review| {
            let name = name(s, r);
            let Look { letter, tile, ink, brand, picture } = look(r, &name);
            let who = if r.mine { t("chg.you") } else { r.author.clone().unwrap_or_default() };
            ItemRow {
                id: r.id.as_str().into(),
                sub: format!("{} · {who}", t(&format!("chg.kind.{}", r.kind))).into(),
                name: name.into(),
                days: if r.pending() { String::new() } else { t(&format!("chg.status.{}", r.status)) }.into(),
                tone: if r.pending() && r.kind.ends_with(".delete") { "delete" } else { &r.status }.into(),
                badge: icon(mark(&r.kind)),
                letter,
                tile,
                ink,
                brand,
                picture,
                ..ItemRow::default()
            }
        };
        let waiting = x.list.iter().flatten().filter(|r| r.pending()).count();
        let all = x.list.as_ref().map_or(0, Vec::len);
        Some((x.shown().map(row).collect::<Vec<_>>(), vec![waiting as i32, (all - waiting) as i32], x.decides, x.history, x.list.is_none()))
    });
    let Some((rows, counts, decides, history, loading)) = found else { return };
    let page = app.global::<Approvals>();
    page.set_ready(!loading);
    page.set_filter(history.into());
    page.set_counts(model(counts));
    page.set_hint(t(if decides { "chg.hintApprover" } else { "chg.hintMine" }).into());
    let mut folder = app.get_folder();
    folder.group = t(if decides { "chg.subtitleApprover" } else { "chg.subtitleMine" }).into();
    folder.empty_title = t(if history { "chg.emptyHistory" } else { "chg.emptyPending" }).into();
    folder.empty_text = page.get_hint();
    app.set_folder(folder);
    app.set_loading(loading);
    app.set_items(model(rows));
}

fn title(label: &Label) -> String {
    match label {
        Label::Name => t("item.name"),
        Label::Type => t("chg.type"),
        Label::Field(f) => entry::field_title(f),
        Label::Notes => t("item.notes"),
        Label::Passkeys => "Passkey".into(),
        Label::Tags => t("tags.title"),
    }
}

fn differences(r: &Review, x: &ApprovalsState) -> Vec<DiffRow> {
    let kind = |label: &Label, value: &str| if matches!(label, Label::Type) { entry::kind_label(value) } else { value.to_string() };
    let row = |line: passtuck_core::vault::review::Line| {
        let hidden = line.secret && !x.revealed;
        let value = |text: &str| if hidden { MASK.to_string() } else { kind(&line.label, text) };
        let single = if line.after.is_empty() && r.kind == "item.delete" { &line.before } else { &line.after };
        DiffRow {
            label: title(&line.label).into(),
            before: model(value(&line.before).split('\n').map(SharedString::from).collect()),
            after: value(single).into(),
            no_before: !hidden && line.before.is_empty(),
            no_after: !hidden && single.is_empty(),
            mono: line.secret,
        }
    };
    r.lines(x.old.as_ref()).into_iter().map(row).collect()
}

pub fn detail(app: &App) {
    let id = app.get_item();
    let page = app.global::<Approvals>();
    let found = state(|s| {
        let x = s.approvals.as_ref()?;
        let r = x.find(&id)?;
        let name = name(s, r);
        let Look { letter, tile, ink, brand, picture } = look(r, &name);
        let importing = r.kind == "item.import";
        let view = ChangeView {
            id: id.clone(),
            name: name.into(),
            kind: t(&format!("chg.kind.{}", r.kind)).into(),
            letter,
            tile,
            ink,
            brand,
            picture,
            can_open: r.item.is_some() && r.kind != "item.create" && r.here.is_some(),
            can_decide: r.pending() && x.decides,
            can_cancel: r.pending() && r.mine && !x.decides,
            tone: r.status.as_str().into(),
            decided: decided(r).into(),
            stale: r.pending() && r.stale,
            author: author(r).into(),
            at: dates::date(&r.created_at).into(),
            folder: folder(s, &r.folder).unwrap_or_else(|| "—".into()).into(),
            to: r.to.as_deref().and_then(|to| folder(s, to)).unwrap_or_else(|| "—".into()).into(),
            moving: r.kind == "item.move",
            imported: if importing { plural("chg.importName", r.names.len() as i32) } else { String::new() }.into(),
            names: r.names.join("\n").into(),
            drops_folder: r.kind == "project.delete",
            update: r.update(),
            heading: match r.kind.as_str() {
                "item.delete" if r.meta().is_some() => t("chg.willDelete"),
                "item.create" | "item.update" if r.meta().is_some() => t("chg.willCreate"),
                _ => String::new(),
            }
            .into(),
            secrets: r.has_secrets(),
        };
        Some((view, differences(r, x), x.revealed, x.busy))
    });
    let Some((view, rows, revealed, busy)) = found else {
        app.set_item("".into());
        page.set_view(ChangeView::default());
        page.set_rows(ModelRc::default());
        page.set_revealed(false);
        page.set_busy(false);
        return;
    };
    page.set_view(view);
    page.set_rows(model(rows));
    page.set_revealed(revealed);
    page.set_busy(busy);
}

pub fn select(app: &App, id: &str) {
    if app.get_item() != id {
        state(|s| s.approvals.iter_mut().for_each(ApprovalsState::hide));
        reset(app);
    }
    app.set_error("".into());
    app.set_item(id.into());
    detail(app);
}

pub fn select_first(app: &App) {
    let id = app.get_item();
    let first = state(|s| {
        let x = s.approvals.as_ref()?;
        if x.find(&id).is_some() {
            return None;
        }
        Some(x.shown().next().map(|r| r.id.clone()).unwrap_or_default())
    });
    match first {
        Some(first) => {
            app.set_reading(false);
            select(app, &first);
        }
        None => detail(app),
    }
}

fn reset(app: &App) {
    let page = app.global::<Approvals>();
    page.set_rejecting(false);
    page.set_comment("".into());
    page.set_error("".into());
}

pub fn clear(app: &App) {
    state(|s| s.approvals = None);
    reset(app);
    let page = app.global::<Approvals>();
    page.set_ready(false);
    page.set_view(ChangeView::default());
    page.set_rows(ModelRc::default());
    page.set_counts(ModelRc::default());
    page.set_revealed(false);
    page.set_busy(false);
}

fn same(owner: &Weak<Session>, team: &str) -> bool {
    state(|s| {
        s.view == APPROVALS
            && s.approvals.is_some()
            && s.vault.org.id == team
            && s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))
    })
}

pub fn start(app: &App) {
    clear(app);
    state(|s| s.approvals = Some(ApprovalsState::default()));
    load(app);
}

fn load(app: &App) {
    let Some((session, keys)) = state(|s| Some((s.session.clone()?, ReviewKeys::of(&s.vault)))) else { return };
    let (owner, team) = (Arc::downgrade(&session), keys.org.clone());
    background(
        app,
        move || session.reviews(&keys),
        move |app, result| {
            if !same(&owner, &team) {
                return;
            }
            match result {
                Ok((decides, list)) => {
                    state(|s| {
                        if let Some(x) = &mut s.approvals {
                            (x.decides, x.list) = (decides, Some(list));
                        }
                    });
                    rows(app);
                    select_first(app);
                }
                Err(e) => {
                    app.set_loading(false);
                    failed(app, &e);
                }
            }
        },
    );
}

fn pick(app: &App, tab: i32) {
    state(|s| {
        if let Some(x) = &mut s.approvals {
            x.history = tab == 1;
            x.hide();
        }
    });
    app.set_item("".into());
    app.set_error("".into());
    reset(app);
    rows(app);
    select_first(app);
    app.invoke_reset_list();
}

fn act(app: &App, message: &'static str, run: impl FnOnce(&Session, &str) -> Result<(), Failure> + Send + 'static) {
    let id = app.get_item().to_string();
    let job = state(|s| {
        let session = s.session.clone()?;
        let x = s.approvals.as_mut()?;
        if x.busy || !x.find(&id)?.pending() {
            return None;
        }
        x.busy = true;
        Some((session, s.vault.org.id.clone()))
    });
    let Some((session, team)) = job else { return };
    let owner = Arc::downgrade(&session);
    app.set_error("".into());
    detail(app);
    background(
        app,
        move || run(&session, &id),
        move |app, result| {
            let alive = state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())));
            if !alive {
                return;
            }
            let here = same(&owner, &team);
            if here {
                state(|s| s.approvals.iter_mut().for_each(|x| x.busy = false));
            }
            match result {
                Ok(()) => {
                    state(|s| s.items.clear());
                    if here {
                        app.set_item("".into());
                        app.set_reading(false);
                        reset(app);
                    }
                    if state(|s| s.vault.org.id == team) {
                        folders::reload(app, None);
                    }
                    toast(app, &t(message));
                }
                Err(e) if here => {
                    detail(app);
                    failed(app, &e);
                }
                Err(e) => return failed(app, &e),
            }
            if same(&owner, &team) {
                load(app);
            }
        },
    );
}

fn reject(app: &App) {
    let comment = app.global::<Approvals>().get_comment().trim().to_string();
    act(app, "chg.rejected", move |session, id| session.reject(id, &comment));
}

fn ask_cancel(app: &App) {
    app.set_ask(Ask {
        shown: true,
        title: t("chg.cancelTitle").into(),
        text: t("chg.cancelText").into(),
        action: t("chg.cancel").into(),
        kind: "withdraw".into(),
        id: app.get_item(),
        ..Ask::default()
    });
}

pub fn withdraw(app: &App, id: &str) {
    if app.get_item() == id {
        act(app, "chg.cancelled", |session, id| session.withdraw(id));
    }
}

fn reveal(app: &App) {
    let id = app.get_item();
    let job = state(|s| {
        let x = s.approvals.as_ref()?;
        let r = x.find(&id)?;
        if x.revealed || !r.update() || x.old.is_some() {
            return Some(None);
        }
        let here = r.here.as_ref().unwrap_or(&r.folder);
        let key = s.vault.folders.iter().find(|f| f.id == *here).and_then(|f| f.key.clone());
        Some(key.zip(r.item.clone()).zip(s.session.clone()))
    });
    let page = app.global::<Approvals>();
    page.set_error("".into());
    let Some(job) = job else { return };
    let Some(((key, item), session)) = job else {
        state(|s| s.approvals.iter_mut().for_each(|x| x.revealed = !x.revealed));
        return detail(app);
    };
    let (owner, team) = (Arc::downgrade(&session), state(|s| s.vault.org.id.clone()));
    background(
        app,
        move || session.secret(&item, &key, "show", Some("data")),
        move |app, result| {
            if !same(&owner, &team) || app.get_item() != id {
                return;
            }
            match result {
                Ok(secret) => {
                    state(|s| {
                        if let Some(x) = &mut s.approvals {
                            (x.old, x.revealed) = (Some(secret), true);
                        }
                    });
                    detail(app);
                }
                Err(e @ Failure::Code(401, _)) => failed(app, &e),
                Err(e) => app.global::<Approvals>().set_error(errors::text(&e).into()),
            }
        },
    );
}

fn open(app: &App) {
    let id = app.get_item();
    let Some((folder, item)) = state(|s| {
        let r = s.approvals.as_ref()?.find(&id)?;
        Some((r.here.clone()?, r.item.clone()?))
    }) else {
        return;
    };
    open_view(app, &folder);
    if state(|s| s.view == folder) {
        app.set_reading(true);
        open_item(app, &item);
    }
}

fn typed(app: &App) {
    let page = app.global::<Approvals>();
    let text = page.get_comment();
    if let Some((at, _)) = text.char_indices().nth(MAX_COMMENT) {
        page.set_comment(text[..at].into());
    }
}

pub fn notice(meta: &passtuck_core::vault::Waiting) -> String {
    let by = if meta.mine { t("chg.you") } else { meta.by.clone().unwrap_or_else(|| "—".into()) };
    tf(&format!("chg.pendingItem.{}", meta.kind), &[("by", &by)])
}

pub fn cancel_pending(app: &App) {
    let found = state(|s| {
        let (folder, item) = s.current()?;
        let waiting = item.pending.as_ref().filter(|p| p.mine)?;
        Some((s.session.clone()?, waiting.id.clone(), folder.id.clone(), folder.key.clone()?))
    });
    let Some((session, id, folder, key)) = found else { return };
    let from = folder.clone();
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || {
            session.withdraw(&id)?;
            Ok::<_, Failure>(session.items(&from, &key).ok())
        },
        move |app, result| {
            if state(|s| s.session.as_ref().is_none_or(|x| !std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            match result {
                Ok(items) => {
                    refresh_folder(app, &folder, items);
                    show_detail(app);
                    folders::reload(app, None);
                    toast(app, &t("chg.cancelled"));
                }
                Err(e) => failed(app, &e),
            }
        },
    );
}

pub fn wire(app: &App) {
    let page = app.global::<Approvals>();
    bind!(app, page.on_pick, |tab| pick(app, tab));
    bind!(app, page.on_approve, || act(app, "chg.approved", |session, id| session.approve(id)));
    bind!(app, page.on_reject, || reject(app));
    bind!(app, page.on_cancel, || ask_cancel(app));
    bind!(app, page.on_reveal, || reveal(app));
    bind!(app, page.on_open, || open(app));
    bind!(app, page.on_typed, || typed(app));
}
