use crate::app::bind::bind;
use crate::app::feedback::failed;
use crate::app::state::{state, State, ALL};
use crate::app::tasks::background;
use crate::features::editor::{close_editor, editing, start_editor};
use crate::features::folders;
use crate::features::gate::{self, GATE};
use crate::features::items::detail::{open_item, show_detail};
use crate::features::items::list::{refresh, show_items};
use crate::features::navigation::{go, home, leave, open_view};
use crate::features::pictures::icon_key;
use crate::features::sidebar::show_tree;
use crate::features::tour;
use crate::i18n::t;
use crate::platform::window;
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, entry, palette};
use crate::{App, Choice, ItemRow, Mini, Requests, Settings, Sharing, Team, TypeRow};
use passtuck_core::vault::{item, search, template, Editor, Folder, Item};
use slint::{ComponentHandle, ModelRc};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SORTS: [&str; 4] = ["mini.recent", "mini.byName", "mini.newest", "mini.oldest"];
const FRESH: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct MiniState {
    folder: String,
    kind: String,
    sort: usize,
    loaded: Option<Instant>,
}

pub fn wire(app: &App) {
    let page = app.global::<Mini>();
    bind!(app, page.on_expand, || expand(app));
    bind!(app, page.on_settings, || {
        expand(app);
        go(app, "settings");
    });
    bind!(app, page.on_searched, || changed(app));
    bind!(app, page.on_pick_folder, |n| {
        state(|s| s.mini.folder = picked(app.global::<Mini>().get_folders(), n));
        changed(app);
    });
    bind!(app, page.on_pick_kind, |n| {
        state(|s| s.mini.kind = picked(app.global::<Mini>().get_kinds(), n));
        changed(app);
    });
    bind!(app, page.on_pick_sort, |n| {
        state(|s| s.mini.sort = (n as usize).min(SORTS.len() - 1));
        changed(app);
    });
    bind!(app, page.on_pick_place, |n| place(app, n));
    bind!(app, page.on_create, |kind| create(app, &kind));
}

fn picked(options: ModelRc<Choice>, n: i32) -> String {
    use slint::Model;
    options.row_data(n as usize).map(|o| o.id.into()).unwrap_or_default()
}

pub fn search_for(app: &App, text: &str) {
    app.global::<Mini>().set_query(text.into());
    changed(app);
}

fn changed(app: &App) {
    show_items(app);
    app.invoke_reset_list();
}

fn occupied(app: &App) -> bool {
    let page = app.global::<Settings>();
    page.get_step() > 0
        || page.get_asking() >= 0
        || page.get_cropping()
        || app.global::<Sharing>().get_shown()
        || app.global::<Requests>().get_shown()
        || app.global::<Team>().get_leaving()
}

pub fn open(app: &App, toggle: bool) {
    if state(|s| s.tray.is_none()) || (!app.get_compact() && (window::visible(app) || occupied(app))) {
        return window::show(app);
    }
    if toggle && app.get_compact() && window::visible(app) {
        return close(app);
    }
    if toggle && window::just_hidden() {
        return;
    }
    if !app.get_compact() {
        shrink(app);
    }
    window::show_small(app);
    look(app);
}

pub fn shrink(app: &App) {
    tour::clear(app);
    window::shrink(app);
    app.set_menu("".into());
    if !app.get_signed_in() || gate::closed() {
        return;
    }
    let (item, editing) = state(|s| (s.item.clone(), s.editor.is_some()));
    if editing {
        return settle(app);
    }
    begin(app);
    if let Some(id) = item.filter(|id| state(|s| s.locate(id).is_some())) {
        open_item(app, &id);
    }
}

fn settle(app: &App) {
    leave(app);
    state(|s| {
        s.view = ALL.into();
        s.trash = None;
        s.report = None;
    });
    app.set_section("list".into());
    folders::show_view(app);
    show_tree(app);
}

pub fn begin(app: &App) {
    state(|s| s.mini.loaded = Some(Instant::now()));
    open_view(app, ALL);
}

pub fn expand(app: &App) {
    app.global::<Mini>().set_menu("".into());
    if !app.get_compact() {
        return window::show(app);
    }
    window::grow(app);
    if !app.get_signed_in() || app.get_section() == GATE || state(|s| s.view != ALL) {
        return;
    }
    if state(|s| s.editor.is_some()) {
        return folders::show_view(app);
    }
    match state(|s| s.current().map(|(f, i)| (f.id.clone(), i.id.clone()))) {
        Some((folder, item)) => {
            open_view(app, &folder);
            open_item(app, &item);
        }
        None => home(app),
    }
}

pub fn away(app: &App) {
    app.global::<Mini>().set_menu("".into());
    state(|s| {
        s.shown.clear();
        s.notes_shown = false;
        s.secret = None;
    });
    show_detail(app);
}

fn look(app: &App) {
    let page = app.global::<Mini>();
    page.set_focus(page.get_focus().wrapping_add(1));
    if !app.get_signed_in() || !state(|s| s.mini.loaded.is_none_or(|at| at.elapsed() > FRESH)) {
        return;
    }
    let Some((session, org)) = state(|s| {
        s.mini.loaded = Some(Instant::now());
        Some((s.session.clone()?, s.vault.org.id.clone()))
    }) else {
        return;
    };
    let (owner, wanted) = (Arc::downgrade(&session), org.clone());
    background(
        app,
        move || session.vault(Some(&org)),
        move |app, result| {
            let same =
                state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())) && s.vault.org.id == wanted);
            match result {
                Ok(vault) if same => {
                    folders::arrived(app, vault, None);
                    if state(|s| s.view == ALL) {
                        state(|s| s.wanted()).iter().for_each(|f| refresh(app, f));
                    }
                }
                Err(e) if same => failed(app, &e),
                _ => {}
            }
        },
    );
}

pub fn clear(app: &App) {
    state(|s| s.mini = MiniState { sort: s.mini.sort, ..MiniState::default() });
    let page = app.global::<Mini>();
    page.set_query("".into());
    page.set_menu("".into());
    page.set_placing(false);
    page.set_folders(ModelRc::default());
    page.set_kinds(ModelRc::default());
    page.set_places(ModelRc::default());
}

fn option(id: &str, name: String) -> Choice {
    Choice { id: id.into(), name: name.into(), ..Choice::default() }
}

fn at(options: &[Choice], id: &str) -> i32 {
    options.iter().position(|o| o.id == id).unwrap_or(0) as i32
}

fn usable(s: &State) -> impl Iterator<Item = &Folder> {
    s.vault.folders.iter().filter(|f| f.key.is_some())
}

fn scope(s: &State) -> Vec<(&Folder, &Item)> {
    let folder = &s.mini.folder;
    let wanted = usable(s).filter(|f| folder.is_empty() || f.id == *folder);
    wanted.flat_map(|f| s.items.get(&f.id).into_iter().flatten().map(move |i| (f, i))).collect()
}

fn arrange(found: &mut [(&Folder, &Item)], sort: usize) {
    found.sort_by(|(_, a), (_, b)| {
        let first = match sort {
            0 => b.updated_at.cmp(&a.updated_at),
            2 => b.created_at.cmp(&a.created_at),
            3 => a.created_at.cmp(&b.created_at),
            _ => std::cmp::Ordering::Equal,
        };
        first.then_with(|| search::natural(&a.meta.name, &b.meta.name))
    });
}

pub fn rows(app: &App) {
    let page = app.global::<Mini>();
    let query = page.get_query().trim().to_lowercase();
    let (folders, kinds, rows, waiting) = state(|s| {
        if !usable(s).any(|f| f.id == s.mini.folder) {
            s.mini.folder.clear();
        }
        let s = &*s;
        let mut folders = vec![option("", t("mini.all"))];
        folders.extend(usable(s).map(|f| option(&f.id, f.name.clone())));
        let all = scope(s);
        let mut counts: HashMap<&str, usize> = HashMap::new();
        all.iter().for_each(|(_, i)| *counts.entry(i.meta.kind.as_str()).or_default() += 1);
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let mut kinds = vec![option("", format!("{} ({})", t("mini.types"), all.len()))];
        kinds.extend(counts.iter().map(|(kind, n)| option(kind, format!("{} ({n})", entry::kind_label(kind)))));
        let kind = if kinds.iter().any(|k| k.id == s.mini.kind.as_str()) { s.mini.kind.as_str() } else { "" };
        let mut found: Vec<_> = all
            .into_iter()
            .filter(|(_, i)| kind.is_empty() || i.meta.kind == kind)
            .filter(|(f, i)| search::everywhere(i, &s.vault.path(f), &entry::kind_label(&i.meta.kind), &query))
            .collect();
        arrange(&mut found, s.mini.sort);
        let mut last = "";
        let rows: Vec<_> = found
            .into_iter()
            .map(|(_, i)| {
                let group = if s.mini.sort == 0 { dates::span(&i.updated_at) } else { "mini.everything" };
                let head = if group == last { String::new() } else { t(group) };
                last = group;
                let (tile, ink) = palette::tile(&i.meta.name);
                let flag = match () {
                    () if i.pending.is_some() => "pending",
                    () if i.rotate => "rotate",
                    () if s.vault.favorites.contains(&i.id) => "favorite",
                    () => "",
                };
                ItemRow {
                    id: i.id.as_str().into(),
                    name: i.meta.name.as_str().into(),
                    sub: entry::subtitle(&i.meta).into(),
                    letter: palette::letter(&i.meta.name).into(),
                    brand: entry::brand(&i.meta).into(),
                    tile,
                    ink,
                    picture: icon_key(item::icon_domain(&i.meta)).into(),
                    flag: flag.into(),
                    head: head.into(),
                    ..ItemRow::default()
                }
            })
            .collect();
        ((at(&folders, &s.mini.folder), folders), (at(&kinds, kind), kinds), rows, s.waiting())
    });
    let sorts: Vec<_> = SORTS.iter().map(|key| option(key, t(key))).collect();
    page.set_folders(model(folders.1));
    page.set_folder(folders.0);
    page.set_kinds(model(kinds.1));
    page.set_kind(kinds.0);
    page.set_sorts(model(sorts));
    page.set_sort(state(|s| s.mini.sort) as i32);
    page.set_can_create(state(|s| usable(s).any(|f| f.can("create"))));
    page.set_types(model(types()));
    app.set_loading(waiting);
    app.set_items(model(rows));
}

fn types() -> Vec<TypeRow> {
    let row = |(id, i): &(&str, &str)| TypeRow { id: (*id).into(), label: entry::kind_label(id).into(), icon: icon(i), on: false };
    template::TYPES.iter().map(row).collect()
}

fn create(app: &App, kind: &str) {
    let places: Vec<_> = state(|s| usable(s).filter(|f| f.can("create")).map(|f| option(&f.id, f.name.clone())).collect());
    let wanted = state(|s| s.mini.folder.clone());
    let n = at(&places, &wanted);
    let Some(folder) = places.get(n as usize).map(|p| p.id.to_string()) else { return };
    close_editor(app);
    state(State::forget_item);
    app.set_error("".into());
    app.set_item("".into());
    let page = app.global::<Mini>();
    page.set_placing(places.len() > 1);
    page.set_places(model(places));
    page.set_place(n);
    let mut editor = Editor::create(&folder);
    editor.kind = kind.into();
    start_editor(app, editor);
}

fn place(app: &App, n: i32) {
    let page = app.global::<Mini>();
    let folder = picked(page.get_places(), n);
    if folder.is_empty() {
        return;
    }
    let free = editing(|e| {
        if e.saving {
            return false;
        }
        e.folder = folder;
        true
    });
    if free == Some(true) {
        page.set_place(n);
    }
}

pub fn close(app: &App) {
    if state(|s| s.tray.is_some()) {
        away(app);
        window::hide(app);
    }
}

pub fn lost_focus(app: &App) {
    if app.get_compact() && window::visible(app) && !window::just_opened() {
        close(app);
    }
}
