use crate::app::bind::bind;
use crate::app::feedback::{failed, toast};
use crate::app::state::{state, State};
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::items::list::{refresh_folder, show_items};
use crate::features::sidebar::show_tree;
use crate::i18n::{t, tf};
use crate::presentation::errors;
use crate::presentation::models::model;
use crate::{App, Choice, Drag, Form, Pick, Span, TreeKind};
use passtuck_api::folders as change;
use passtuck_api::{Failure, Session};
use passtuck_core::crypto::Key;
use passtuck_core::vault::{Item, Meta};
use slint::{ComponentHandle, Model, ModelRc};
use std::collections::HashSet;
use std::sync::Arc;

const ROOT: &str = "root";

#[derive(Default)]
pub struct MoveState {
    view: String,
    picked: HashSet<String>,
    anchor: Option<String>,
    dragged: Vec<String>,
    from: String,
    asked: Option<(String, Vec<String>)>,
    pair: Option<(String, String)>,
}

impl MoveState {
    pub fn fades(&self, id: &str) -> bool {
        self.dragged.len() > 1 && self.dragged.iter().any(|x| x == id)
    }
}

struct Job {
    session: Arc<Session>,
    from: (String, Key),
    to: (String, Key),
    folder: String,
    items: Vec<(String, Meta)>,
}

struct Moved {
    done: Vec<String>,
    pending: usize,
    error: Option<Failure>,
    left: Option<Vec<Item>>,
    right: Option<Vec<Item>>,
}

fn complain(app: &App, e: &Failure) {
    if matches!(e, Failure::Code(401, _)) {
        failed(app, e);
    } else {
        toast(app, &errors::text(e));
    }
}

fn in_folder(s: &State) -> bool {
    s.vault.folders.iter().any(|f| f.id == s.view)
}

fn listed(app: &App) -> Vec<String> {
    app.get_items().iter().map(|r| r.id.to_string()).collect()
}

fn chosen(app: &App) -> Vec<String> {
    let rows = listed(app);
    state(|s| rows.into_iter().filter(|id| s.moves.picked.contains(id)).collect())
}

pub fn sync(app: &App) {
    let folder = state(|s| {
        let (view, open) = (s.view.clone(), in_folder(s));
        if s.moves.view != view || !open {
            s.moves.picked.clear();
            s.moves.anchor = None;
            s.moves.view = view.clone();
        }
        if let Some(items) = s.items.get(&view) {
            s.moves.picked.retain(|id| items.iter().any(|i| i.id == *id));
        }
        open
    });
    let picked = chosen(app);
    let many = folder && picked.len() > 1;
    let rows = app.get_items();
    for n in 0..rows.row_count() {
        let Some(mut row) = rows.row_data(n) else { continue };
        let on = many && picked.iter().any(|id| *id == row.id.as_str());
        if row.picked != on {
            row.picked = on;
            rows.set_row_data(n, row);
        }
    }
    let page = app.global::<Pick>();
    if !many {
        page.set_count(0);
        page.set_stack(ModelRc::default());
        return;
    }
    let (can, targets) = state(|s| {
        let can = s.vault.folders.iter().any(|f| f.id == s.view && f.can("delete"));
        (can, !targets(s, &s.view).is_empty())
    });
    page.set_title(tf("sel.count", &[("count", &picked.len().to_string())]).into());
    page.set_hint(t(if can { "sel.hint" } else { "sel.hintRead" }).into());
    page.set_can_move(can && targets);
    page.set_stack(model(rows.iter().filter(|r| r.picked).take(3).collect()));
    page.set_count(picked.len() as i32);
}

pub fn clear(app: &App) {
    state(|s| s.moves = MoveState::default());
    let drag = app.global::<Drag>();
    drag.set_on(false);
    drag.set_label("".into());
    let page = app.global::<Pick>();
    page.set_count(0);
    page.set_title("".into());
    page.set_stack(ModelRc::default());
}

fn click(app: &App, id: &str, control: bool, shift: bool) -> bool {
    if !state(|s| in_folder(s)) {
        return false;
    }
    let rows = listed(app);
    let handled = state(|s| {
        let at = |id: &str| rows.iter().position(|r| r == id);
        if shift {
            if let Some((a, b)) = s.moves.anchor.as_deref().and_then(at).zip(at(id)) {
                s.moves.picked = rows[a.min(b)..=a.max(b)].iter().cloned().collect();
                return true;
            }
        }
        s.moves.anchor = Some(id.into());
        if !control {
            s.moves.picked = HashSet::from([id.to_string()]);
            return false;
        }
        if s.moves.picked.is_empty() {
            s.moves.picked.extend(s.item.clone());
        }
        if !s.moves.picked.remove(id) {
            s.moves.picked.insert(id.into());
        }
        true
    });
    sync(app);
    handled
}

fn all(app: &App) {
    let rows = listed(app);
    state(|s| {
        s.moves.anchor = rows.first().cloned();
        s.moves.picked = rows.into_iter().collect();
    });
    sync(app);
}

fn unpick(app: &App) {
    state(|s| s.moves.picked.clear());
    sync(app);
}

fn targets(s: &State, from: &str) -> Vec<Choice> {
    let open = s.vault.folders.iter().filter(|f| f.id != from && f.key.is_some() && f.can("create"));
    open.map(|f| Choice { id: f.id.as_str().into(), name: f.name.as_str().into(), ..Choice::default() }).collect()
}

fn offer(app: &App, title: String, from: String, ids: Vec<String>) {
    let choices = state(|s| targets(s, &from));
    if choices.is_empty() || ids.is_empty() {
        return;
    }
    state(|s| s.moves.asked = Some((from, ids)));
    app.set_move_title(title.into());
    app.set_targets(model(choices));
    app.set_target(0);
    app.set_moving(true);
}

pub fn ask(app: &App) {
    let found = state(|s| {
        let (from, item) = s.current()?;
        Some((tf("item.moveTitle", &[("name", &item.meta.name)]), from.id.clone(), item.id.clone()))
    });
    if let Some((title, from, id)) = found {
        offer(app, title, from, vec![id]);
    }
}

fn ask_many(app: &App) {
    let ids = chosen(app);
    let title = tf("sel.moveTitle", &[("count", &ids.len().to_string())]);
    offer(app, title, state(|s| s.view.clone()), ids);
}

pub fn to(app: &App, target: &str) {
    if let Some((from, ids)) = state(|s| s.moves.asked.take()) {
        send(app, &from, target, &ids);
    }
}

fn job(s: &State, from: &str, to: &str, ids: &[String]) -> Option<Job> {
    let folder = |id: &str| s.vault.folders.iter().find(|f| f.id == id);
    let (source, target) = (folder(from)?, folder(to)?);
    let items = s.items.get(from)?;
    let items: Vec<_> = ids.iter().filter_map(|id| items.iter().find(|i| i.id == *id)).map(|i| (i.id.clone(), i.meta.clone())).collect();
    (from != to && !items.is_empty()).then_some(Job {
        session: s.session.clone()?,
        from: (source.id.clone(), source.key.clone()?),
        to: (target.id.clone(), target.key.clone()?),
        folder: target.name.clone(),
        items,
    })
}

fn carry(job: &Job) -> Moved {
    let mut moved = Moved { done: Vec::new(), pending: 0, error: None, left: None, right: None };
    for (id, meta) in &job.items {
        match job.session.move_item(id, meta, &job.from.1, &job.to.0, &job.to.1) {
            Ok(true) => moved.pending += 1,
            Ok(false) => moved.done.push(id.clone()),
            Err(e) => {
                moved.error = Some(e);
                break;
            }
        }
    }
    if !moved.done.is_empty() || moved.pending > 0 {
        moved.left = job.session.items(&job.from.0, &job.from.1).ok();
        moved.right = job.session.items(&job.to.0, &job.to.1).ok();
    }
    moved
}

fn send(app: &App, from: &str, to: &str, ids: &[String]) {
    let Some(job) = state(|s| job(s, from, to, ids)) else { return };
    let owner = Arc::downgrade(&job.session);
    background(
        app,
        move || Ok::<_, Failure>((carry(&job), job.from.0, job.to.0, job.folder, job.items)),
        move |app, result| {
            let Ok((moved, from, to, folder, items)) = result else { return };
            if !state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            if state(|s| s.item.as_ref().is_some_and(|id| moved.done.contains(id))) {
                state(State::forget_item);
                app.set_item("".into());
            }
            if !moved.done.is_empty() || moved.pending > 0 {
                refresh_folder(app, &from, moved.left);
                refresh_folder(app, &to, moved.right);
                show_items(app);
            }
            if let Some(e) = moved.error {
                return complain(app, &e);
            }
            let (count, pending) = (moved.done.len().to_string(), moved.pending.to_string());
            let text = match (&items[..], moved.pending) {
                (_, n) if n > 0 && moved.done.is_empty() => t("chg.sent"),
                ([(_, meta)], _) => tf("ws.itemMoved", &[("name", &meta.name), ("folder", &folder)]),
                (_, 0) => tf("sel.moved", &[("count", &count), ("folder", &folder)]),
                _ => tf("sel.movedPartly", &[("count", &count), ("pending", &pending), ("folder", &folder)]),
            };
            toast(app, &text);
        },
    );
}

fn start(app: &App, kind: &str, id: &str, from: &str) {
    let picked = if kind == "row" { chosen(app) } else { Vec::new() };
    let ids = if picked.len() > 1 && picked.iter().any(|x| x == id) { picked } else { vec![id.to_string()] };
    let many = ids.len();
    let folder = kind == "folder";
    let name = state(|s| {
        let name = if folder {
            s.vault.folders.iter().find(|f| f.id == id).map(|f| f.name.clone())
        } else {
            s.locate(id).map(|(_, i)| i.meta.name.clone())
        };
        s.moves.dragged = ids;
        s.moves.from = from.into();
        name.unwrap_or_default()
    });
    let page = app.global::<Drag>();
    page.set_kind(kind.into());
    page.set_id(id.into());
    page.set_many(many as i32);
    page.set_label(if many > 1 { tf("sel.count", &[("count", &many.to_string())]) } else { name }.into());
    page.set_target("".into());
    page.set_span_height(0.);
    page.set_groups(if folder { model(blocks(app).into_iter().map(|(_, span)| span).collect()) } else { ModelRc::default() });
    if many > 1 {
        show_tree(app);
    }
    page.set_on(true);
}

fn blocks(app: &App) -> Vec<(String, Span)> {
    let (mut found, mut top): (Vec<(String, Span)>, f32) = (Vec::new(), 0.);
    for row in app.get_tree().iter() {
        if row.kind == TreeKind::Group {
            found.push((row.id.to_string(), Span { y: top + 5.25, height: row.height - 6.25 }));
        } else if let Some((_, span)) = found.last_mut() {
            span.height = top + row.height - 1. - span.y;
        }
        top += row.height;
    }
    found
}

fn over(app: &App, inside: bool, at: f32) {
    let page = app.global::<Drag>();
    let folder = page.get_kind() == "folder";
    let (mut target, mut span) = (String::new(), Span::default());
    if inside {
        let mut top = 0.;
        for row in app.get_tree().iter() {
            let hit = row.kind == TreeKind::Folder && at >= top && at < top + row.height.min(32.);
            let fits = if folder { row.id != page.get_id() } else { !row.locked && state(|s| s.moves.from != row.id.as_str()) };
            if hit && fits {
                target = row.id.to_string();
            }
            top += row.height;
        }
        if folder && target.is_empty() {
            let block = blocks(app).into_iter().find(|(_, b)| at >= b.y && at < b.y + b.height);
            (target, span) = block.unwrap_or((ROOT.into(), Span::default()));
        }
    }
    page.set_target(target.into());
    page.set_span_y(span.y);
    page.set_span_height(span.height);
}

fn cancel(app: &App) {
    let many = state(|s| {
        s.moves.from.clear();
        std::mem::take(&mut s.moves.dragged).len() > 1
    });
    app.global::<Drag>().set_on(false);
    if many {
        show_tree(app);
    }
}

fn drop_here(app: &App) {
    let page = app.global::<Drag>();
    let (kind, id, target) = (page.get_kind(), page.get_id(), page.get_target());
    let (ids, from) = state(|s| (s.moves.dragged.clone(), s.moves.from.clone()));
    cancel(app);
    if target.is_empty() {
        return;
    }
    if kind != "folder" {
        return send(app, &from, &target, &ids);
    }
    if target == ROOT {
        return regroup(app, &id, None);
    }
    let group = state(|s| s.vault.folders.iter().find(|f| f.id == target.as_str()).map(|f| f.group.clone()));
    match group {
        None => regroup(app, &id, Some(&target)),
        Some(Some(group)) => regroup(app, &id, Some(&group)),
        Some(None) => offer_group(app, &target, &id),
    }
}

fn regroup(app: &App, id: &str, group: Option<&str>) {
    let found = state(|s| {
        let folder = s.vault.folders.iter().find(|f| f.id == id && f.group.as_deref() != group)?;
        let name = s.vault.groups.iter().find(|g| Some(g.id.as_str()) == group).map(|g| g.name.clone());
        let done = match name {
            Some(name) => tf("ws.movedTo", &[("name", &folder.name), ("group", &name)]),
            None => tf("ws.movedOut", &[("name", &folder.name)]),
        };
        Some((s.session.clone()?, change::edit_folder(&s.vault, id, &folder.name, group), done))
    });
    let Some((session, change, done)) = found else { return };
    folders::send(app, session, change, move |app, _| {
        folders::reload(app, None);
        toast(app, &done);
    });
}

fn offer_group(app: &App, target: &str, id: &str) {
    let names = state(|s| {
        let name = |id: &str| s.vault.folders.iter().find(|f| f.id == id).map(|f| f.name.clone());
        let names = Some((name(target)?, name(id)?));
        s.moves.pair = Some((target.into(), id.into()));
        names
    });
    let Some((a, b)) = names else { return };
    folders::open_form(app, "pair", "", "ws.groupFromTitle", "", None);
    let mut form = app.get_form();
    form.note = tf("ws.groupFromText", &[("a", &a), ("b", &b)]).into();
    form.action = t("ws.createGroup").into();
    app.set_form(form);
}

pub fn combine(app: &App, name: String) {
    let found = state(|s| {
        let (a, b) = s.moves.pair.clone()?;
        let id = passtuck_core::security::random::uuid();
        let mut steps = vec![change::new_group(&s.vault, &id, &name)];
        for folder in s.vault.folders.iter().filter(|f| f.id == a || f.id == b) {
            steps.push(change::edit_folder(&s.vault, &folder.id, &folder.name, Some(&id)));
        }
        Some((s.session.clone()?, steps))
    });
    let Some((session, steps)) = found else { return app.set_form(Form::default()) };
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || {
            let mut steps = steps.into_iter();
            if let Some(first) = steps.next() {
                session.apply(first?)?;
            }
            Ok::<_, Failure>(steps.try_for_each(|step| session.apply(step?).map(drop)))
        },
        move |app, result| {
            if !state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            let rest = match result {
                Ok(rest) => rest,
                Err(e) => {
                    let mut form = app.get_form();
                    form.busy = false;
                    app.set_form(form);
                    return complain(app, &e);
                }
            };
            app.set_form(Form::default());
            folders::reload(app, None);
            match rest {
                Ok(()) => toast(app, &tf("ws.groupCreated", &[("name", &name)])),
                Err(e) => complain(app, &e),
            }
        },
    );
}

pub fn wire(app: &App) {
    let page = app.global::<Pick>();
    let weak = app.as_weak();
    page.on_click(move |id, control, shift| weak.upgrade().is_some_and(|app| click(&app, &id, control, shift)));
    bind!(app, page.on_all, || all(app));
    bind!(app, page.on_clear, || unpick(app));
    bind!(app, page.on_move, || ask_many(app));
    let drag = app.global::<Drag>();
    bind!(app, drag.on_start, |kind, id, from| start(app, &kind, &id, &from));
    bind!(app, drag.on_over, |inside, at| over(app, inside, at));
    bind!(app, drag.on_drop, || drop_here(app));
    bind!(app, drag.on_cancel, || cancel(app));
}
