use crate::app::bind::bind;
use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::items::clipboard::CLIPBOARD_CLEAR;
use crate::features::{gate, navigation, settings};
use crate::i18n::{current, t, tf, Lang};
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::palette;
use crate::presentation::{entry, errors};
use crate::{App, DemoPerson, DemoRow, Detail, FieldRow, FolderView, ItemRow, Settings, Tour as Page, TreeKind};
use passtuck_api::{Failure, Session};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode};
use std::collections::VecDeque;
use std::time::Duration;

const LETTER: u64 = 7;
const PASSWORD: &str = "Gr4ph!te-Sky-29";
const LINK: &str = "passtuck.com/r/7Hk2qXw";
const NAMES: [&str; 4] = ["Instagram", "Facebook", "TikTok", "YouTube"];

struct Demo {
    folders: [&'static str; 2],
    group: &'static str,
    login: &'static str,
    people: [(&'static str, &'static str); 3],
    link_note: &'static str,
}

const RU: Demo = Demo {
    folders: ["Соцсети", "Сервера"],
    group: "Клиент «Ромашка»",
    login: "smm@romashka.ru",
    people: [("Вы", "Владелец"), ("Мария", "Только просмотр"), ("Андрей", "До 15 декабря")],
    link_note: "Ссылка действует 24 часа",
};

const UK: Demo = Demo {
    folders: ["Соцмережі", "Сервери"],
    group: "Клієнт «Ромашка»",
    login: "smm@romashka.ua",
    people: [("Ви", "Власник"), ("Марія", "Лише перегляд"), ("Андрій", "До 15 грудня")],
    link_note: "Посилання діє 24 години",
};

const EN: Demo = Demo {
    folders: ["Social", "Servers"],
    group: "Client “Daisy”",
    login: "smm@daisy.co",
    people: [("You", "Owner"), ("Mariia", "View only"), ("Andrii", "Until 15 December")],
    link_note: "The link works for 24 hours",
};

fn demo() -> &'static Demo {
    match current() {
        Lang::Ru => &RU,
        Lang::Uk => &UK,
        Lang::En => &EN,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Home,
    Settings(&'static str, &'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Show {
    Nothing,
    Point,
    Scene,
}

struct Step {
    id: &'static str,
    title: &'static str,
    text: &'static str,
    target: &'static str,
    place: Place,
    show: Show,
}

const fn home(id: &'static str, title: &'static str, text: &'static str, target: &'static str, show: Show) -> Step {
    Step { id, title, text, target, place: Place::Home, show }
}

const fn page(id: &'static str, title: &'static str, text: &'static str, section: &'static str, tab: &'static str) -> Step {
    Step { id, title, text, target: "page", place: Place::Settings(section, tab), show: Show::Nothing }
}

const STEPS: [Step; 29] = [
    home("hello", "tour.helloTitle", "tour.helloText", "", Show::Nothing),
    home("space", "tour.spaceTitle", "tour.spaceText", "org", Show::Point),
    home("folder", "tour.folderTitle", "tour.folderText", "tree", Show::Scene),
    home("group", "tour.groupTitle", "tour.groupText", "tree", Show::Scene),
    home("entries", "tour.entriesTitle", "tour.entriesText", "list", Show::Scene),
    home("details", "tour.detailsTitle", "tour.detailsText", "detail", Show::Scene),
    home("access", "tour.accessTitle", "tour.accessText", "head", Show::Scene),
    home("request", "tour.requestTitle", "tour.requestText", "head", Show::Scene),
    home("move", "tour.moveTitle", "tour.moveText", "move", Show::Scene),
    home("multi", "tour.multiTitle", "tour.multiText", "move", Show::Scene),
    home("search", "tour.searchTitle", "tour.searchText", "search", Show::Scene),
    home("fav", "tour.favTitle", "tour.favText", "favorites", Show::Point),
    home("team", "tour.teamTitle", "tour.teamText", "nav", Show::Point),
    home("report", "tour.reportTitle", "tour.reportText", "nav", Show::Point),
    home("trash", "tour.trashTitle", "tour.trashText", "nav", Show::Point),
    home("log", "tour.logTitle", "tour.logText", "nav", Show::Point),
    home("account", "tour.accountTitle", "tour.accountText", "account", Show::Point),
    home("lock", "tour.lockTitle", "tour.lockText", "lock", Show::Point),
    page("profile", "tour.profileTitle", "tour.profileText", "profile", ""),
    page("look", "tour.lookTitle", "tour.lookText", "appearance", ""),
    page("password", "tour.passwordTitle", "tour.passwordText", "security", "password"),
    page("unlock", "tour.unlockTitle", "tour.unlockText", "security", "unlock"),
    Step {
        id: "tfa",
        title: "tour.tfaOffTitle",
        text: "tour.tfaOffText",
        target: "guard",
        place: Place::Settings("security", "login"),
        show: Show::Point,
    },
    page("recovery", "tour.recoveryTitle", "tour.recoveryText", "security", "recovery"),
    page("sessions", "tour.sessionsTitle", "tour.sessionsText", "security", "sessions"),
    page("desktop", "tour.desktopTitle", "tour.desktopText", "desktop", ""),
    page("import", "tour.importTitle", "tour.importText", "data", ""),
    home("apps", "tour.appsTitle", "tour.appsText", "", Show::Nothing),
    home("done", "tour.doneTitle", "tour.doneText", "", Show::Nothing),
];

type Act = Box<dyn FnOnce(&App)>;

enum Beat {
    Wait(u64),
    Do(Act),
}

#[derive(Default)]
pub struct TourState {
    at: usize,
    protected: bool,
    beats: VecDeque<Beat>,
    beat: Timer,
    typing: Timer,
}

#[derive(Default)]
struct Script(Vec<Beat>);

impl Script {
    fn wait(&mut self, ms: u64) {
        self.0.push(Beat::Wait(ms));
    }

    fn act(&mut self, act: impl FnOnce(&App) + 'static) {
        self.0.push(Beat::Do(Box::new(act)));
    }

    fn set(&mut self, act: impl FnOnce(&Page) + 'static) {
        self.act(move |app| act(&app.global::<Page>()));
    }

    fn go(&mut self, goal: &'static str, ms: u64) {
        self.act(move |app| {
            let page = app.global::<Page>();
            if reachable(app, &page, goal) {
                page.set_goal_time(ms as i64);
                page.set_goal(goal.into());
            }
        });
        self.wait(ms);
    }

    fn press(&mut self) {
        self.set(|p| p.set_down(true));
    }

    fn release(&mut self) {
        self.set(|p| {
            p.set_down(false);
            p.set_ring(p.get_ring() + 1);
        });
    }

    fn click(&mut self) {
        self.press();
        self.wait(150);
        self.release();
    }

    fn write(&mut self, text: &str, apply: impl Fn(&App, &str) + Clone + 'static) {
        for (n, c) in text.char_indices() {
            let (part, apply) = (text[..n + c.len_utf8()].to_string(), apply.clone());
            self.act(move |app| apply(app, &part));
            self.wait(75);
        }
    }
}

fn reachable(app: &App, page: &Page, goal: &str) -> bool {
    let in_list = matches!(goal, "access" | "request" | "new-item" | "e0" | "e1" | "e2");
    !(in_list && app.get_narrow() && !page.get_side().is_empty())
}

fn change<T: Clone + 'static>(rows: &ModelRc<T>, edit: impl Fn(usize, &mut T)) -> ModelRc<T> {
    model(rows.iter().enumerate().map(|(n, mut row)| (edit(n, &mut row), row).1).collect())
}

fn folders(active: bool) -> ModelRc<DemoRow> {
    let row = |(n, name): (usize, &&str)| DemoRow { name: (*name).into(), active: active && n == 0, ..DemoRow::default() };
    model(demo().folders.iter().enumerate().map(row).collect())
}

fn item(n: usize) -> ItemRow {
    let (tile, ink) = palette::tile(NAMES[n]);
    ItemRow {
        id: format!("e{n}").into(),
        name: NAMES[n].into(),
        sub: demo().login.into(),
        kind: entry::kind_label("login").into(),
        letter: palette::letter(NAMES[n]).into(),
        tile,
        ink,
        ..ItemRow::default()
    }
}

fn show_entry(page: &Page, n: usize, starred: bool, shown: bool) {
    let (tile, ink) = palette::tile(NAMES[n]);
    page.set_entry(Detail {
        id: format!("e{n}").into(),
        name: NAMES[n].into(),
        kind: entry::kind_label("login").into(),
        letter: palette::letter(NAMES[n]).into(),
        tile,
        ink,
        favorite: starred,
        can_edit: true,
        can_delete: true,
        can_move: true,
        ..Detail::default()
    });
    let row = |key: &str, i: &str, value: &str| FieldRow {
        key: key.into(),
        label: t(&format!("field.{key}")).into(),
        icon: icon(i),
        value: value.into(),
        ..FieldRow::default()
    };
    page.set_fields(model(vec![
        FieldRow { link: true, ..row("url", "globe", "instagram.com") },
        row("username", "user", demo().login),
        FieldRow {
            secret: true, mono: true, shown, ..row("password", "key", &if shown { PASSWORD.to_string() } else { "•".repeat(12) })
        },
        FieldRow { totp: true, left: 24, ..row("totp", "shield", "482 913") },
    ]));
    page.set_current(format!("e{n}").into());
    page.set_side("item".into());
}

fn drop_on(page: &Page, on: bool) {
    page.set_tree(change(&page.get_tree(), |n, row| row.drop = on && n == 1));
}

fn show_main(page: &Page, count: usize) {
    page.set_tree(folders(true));
    page.set_tree_shown(true);
    page.set_folder(FolderView {
        id: "tour".into(),
        name: demo().folders[0].into(),
        can_create: true,
        can_manage: true,
        filter: true,
        ..FolderView::default()
    });
    page.set_items(model((0..count).map(item).collect()));
    page.set_main_shown(true);
}

fn stage(app: &App, id: &str) {
    let page = app.global::<Page>();
    for clear in [Page::set_side, Page::set_pop, Page::set_group, Page::set_current, Page::set_chip, Page::set_key] {
        clear(&page, "".into());
    }
    page.set_down(false);
    page.set_tree_shown(false);
    page.set_main_shown(false);
    page.set_tree(ModelRc::default());
    page.set_items(ModelRc::default());
    page.set_link_note(demo().link_note.into());
    app.set_find("".into());
    app.set_toast("".into());
    match id {
        "folder" => page.set_tree_shown(true),
        "group" => {
            page.set_tree(folders(false));
            page.set_tree_shown(true);
        }
        "entries" => show_main(&page, 0),
        "multi" => show_main(&page, 4),
        "details" | "access" | "request" | "move" => {
            show_main(&page, 3);
            show_entry(&page, 0, false, false);
        }
        _ => {}
    }
    if id == "access" {
        let person = |(n, (name, role)): (usize, &(&str, &str))| DemoPerson {
            name: (*name).into(),
            letter: palette::letter(name).into(),
            role: (*role).into(),
            temporary: n == 2,
        };
        page.set_people(model(demo().people.iter().enumerate().map(person).collect()));
    }
}

fn scene(id: &str) -> Script {
    let mut s = Script::default();
    match id {
        "folder" => {
            for (at, name) in demo().folders.iter().enumerate() {
                s.go("new-folder", 800);
                s.click();
                s.set(|p| {
                    let row = DemoRow { typing: true, ..DemoRow::default() };
                    p.set_tree(model(p.get_tree().iter().chain([row]).collect()));
                });
                s.wait(250);
                s.write(name, move |app, part| {
                    let p = app.global::<Page>();
                    let mut row = p.get_tree().row_data(at).unwrap_or_default();
                    row.name = part.into();
                    p.get_tree().set_row_data(at, row);
                });
                s.wait(350);
                s.set(move |p| {
                    p.set_tree(change(&p.get_tree(), |n, row| {
                        row.typing = false;
                        row.fresh = n == at;
                    }));
                });
                s.wait(700);
            }
        }
        "group" => {
            s.go("f2", 900);
            s.press();
            s.wait(200);
            s.set(|p| {
                p.set_chip(demo().folders[1].into());
                p.set_tree(change(&p.get_tree(), |n, row| row.dragging = n == 1));
            });
            s.go("f1", 900);
            s.set(|p| p.set_tree(change(&p.get_tree(), |n, row| row.drop = n == 0)));
            s.wait(600);
            s.release();
            s.set(|p| {
                p.set_chip("".into());
                p.set_tree(change(&folders(false), |_, row| row.fresh = true));
                p.set_group(demo().group.into());
            });
            s.wait(500);
        }
        "entries" => {
            for n in 0..3 {
                s.go("new-item", if n == 0 { 900 } else { 450 });
                s.click();
                s.set(move |p| {
                    p.set_items(model((0..=n).map(item).collect()));
                    show_entry(p, n, false, false);
                });
                s.wait(800);
            }
        }
        "details" => {
            s.go("eye", 900);
            s.click();
            s.set(|p| show_entry(p, 0, false, true));
            s.wait(1200);
            s.go("copy", 450);
            s.click();
            s.act(|app| {
                let seconds = CLIPBOARD_CLEAR.as_secs().to_string();
                toast(app, &tf("ws.copied", &[("label", &t("field.password")), ("seconds", &seconds)]));
            });
            s.wait(1400);
            s.set(|p| show_entry(p, 0, false, false));
            s.go("star", 700);
            s.click();
            s.set(|p| show_entry(p, 0, true, false));
            s.wait(900);
        }
        "access" => {
            s.go("access", 900);
            s.click();
            s.set(|p| p.set_pop("access".into()));
            s.wait(600);
            s.go("pop-row", 700);
        }
        "request" => {
            s.go("request", 900);
            s.click();
            s.set(|p| p.set_pop("request".into()));
            s.wait(600);
            s.go("pop-copy", 700);
            s.click();
        }
        "move" => {
            s.go("e2", 900);
            s.press();
            s.wait(200);
            s.set(|p| {
                p.set_items(change(&p.get_items(), |n, row| row.faded = n == 2));
                p.set_chip(NAMES[2].into());
            });
            s.go("f2", 1000);
            s.set(|p| drop_on(p, true));
            s.wait(500);
            s.release();
            s.act(|app| {
                let p = app.global::<Page>();
                p.set_items(model((0..2).map(item).collect()));
                p.set_chip("".into());
                drop_on(&p, false);
                toast(app, &tf("ws.itemMoved", &[("name", NAMES[2]), ("folder", demo().folders[1])]));
            });
            s.wait(1200);
        }
        "multi" => {
            s.go("e0", 800);
            s.click();
            s.set(|p| show_entry(p, 0, false, false));
            s.wait(500);
            s.set(|p| p.set_key("Ctrl".into()));
            for (goal, last) in [("e1", 1), ("e2", 2)] {
                s.go(goal, 500);
                s.click();
                s.set(move |p| {
                    p.set_items(change(&p.get_items(), |n, row| row.picked = n <= last));
                    p.set_current("".into());
                    p.set_stack(model((0..=last).map(item).collect()));
                    p.set_picked(tf("sel.count", &[("count", &(last + 1).to_string())]).into());
                    p.set_side("multi".into());
                });
                s.wait(350);
            }
            s.set(|p| p.set_key("".into()));
            s.wait(500);
            s.go("e1", 400);
            s.press();
            s.wait(200);
            s.set(|p| {
                p.set_items(change(&p.get_items(), |_, row| row.faded = row.picked));
                p.set_chip(tf("sel.count", &[("count", "3")]).into());
            });
            s.go("f2", 1000);
            s.set(|p| drop_on(p, true));
            s.wait(500);
            s.release();
            s.act(|app| {
                let p = app.global::<Page>();
                p.set_items(model(vec![item(3)]));
                p.set_side("".into());
                p.set_chip("".into());
                drop_on(&p, false);
                toast(app, &tf("sel.moved", &[("count", "3"), ("folder", demo().folders[1])]));
            });
            s.wait(1200);
        }
        "search" => {
            s.go("search", 900);
            s.click();
            s.wait(200);
            s.write("#prod", |app, part| app.set_find(part.into()));
            s.wait(600);
        }
        _ => {}
    }
    s
}

fn run(app: &App) {
    loop {
        match state(|s| s.tour.beats.pop_front()) {
            Some(Beat::Do(act)) => act(app),
            Some(Beat::Wait(ms)) => {
                let weak = app.as_weak();
                return state(|s| {
                    s.tour.beat.start(TimerMode::SingleShot, Duration::from_millis(ms), move || {
                        if let Some(app) = weak.upgrade() {
                            run(&app);
                        }
                    });
                });
            }
            None => return,
        }
    }
}

fn play(app: &App, again: bool) {
    let step = &STEPS[state(|s| s.tour.at)];
    stage(app, step.id);
    let page = app.global::<Page>();
    page.set_played(step.show == Show::Nothing);
    page.set_cursor(again);
    let mut script = Script::default();
    if step.show != Show::Nothing {
        script.wait(if again { 200 } else { 650 });
        script.set(|p| p.set_cursor(true));
        if step.show == Show::Point {
            script.go(step.target, 900);
        } else {
            script.0.extend(scene(step.id).0);
        }
        script.set(|p| p.set_played(true));
    }
    state(|s| {
        s.tour.beat.stop();
        s.tour.beats = script.0.into();
    });
    run(app);
}

fn place(app: &App, place: Place) {
    match place {
        Place::Home if app.get_section() != "home" => navigation::home(app),
        Place::Home => {}
        Place::Settings(section, tab) => {
            if app.get_section() != "settings" {
                settings::show(app);
            }
            let page = app.global::<Settings>();
            if page.get_section() != section {
                settings::open(app, section);
            }
            if !tab.is_empty() && page.get_tab() != tab {
                settings::open_tab(app, tab);
            }
        }
    }
}

fn nav_row(app: &App, id: &str) -> Option<usize> {
    app.get_nav().iter().position(|row| row.id == id)
}

fn tree_end(app: &App) -> f32 {
    let rows: Vec<_> = app.get_tree().iter().collect();
    let shown = rows.len() - usize::from(rows.last().is_some_and(|r| r.kind == TreeKind::Empty && r.indent < 0.0));
    rows[..shown].iter().map(|r| r.height).sum()
}

fn open(app: &App, at: usize) {
    let step = &STEPS[at];
    let protected = state(|s| {
        s.tour.at = at;
        s.tour.protected
    });
    place(app, step.place);
    let page = app.global::<Page>();
    let warn = step.id == "tfa" && !protected;
    let (title, text) = if step.id == "tfa" && protected { ("tour.tfaOnTitle", "tour.tfaOnText") } else { (step.title, step.text) };
    let text = t(text);
    let time = text.chars().count() as u64 * LETTER;
    let (total, last) = (STEPS.len() - 2, STEPS.len() - 1);
    let counted = at > 0 && at < last;
    page.set_first(at == 0);
    page.set_last(at == last);
    page.set_warn(warn);
    page.set_scene(step.show == Show::Scene);
    page.set_title(t(title).into());
    page.set_text(text.into());
    page.set_text_time(time as i64);
    page.set_typed(false);
    page.set_count(if counted { tf("tour.step", &[("n", &at.to_string()), ("total", &total.to_string())]) } else { String::new() }.into());
    page.set_progress(at as f32 / total as f32);
    page.set_nav(nav_row(app, step.id).unwrap_or(0) as i32);
    page.set_tree_end(tree_end(app));
    page.set_target(step.target.into());
    play(app, false);
    page.set_flip(!page.get_flip());
    page.set_shown(true);
    let weak = app.as_weak();
    state(|s| {
        s.tour.typing.start(TimerMode::SingleShot, Duration::from_millis(time), move || {
            if let Some(app) = weak.upgrade() {
                app.global::<Page>().set_typed(true);
            }
        });
    });
}

fn neighbour(at: usize, forward: bool, exists: impl Fn(&Step) -> bool) -> Option<usize> {
    let mut at = at;
    loop {
        at = if forward { at + 1 } else { at.checked_sub(1)? };
        if exists(STEPS.get(at)?) {
            return Some(at);
        }
    }
}

fn turn(app: &App, forward: bool) {
    let next = neighbour(state(|s| s.tour.at), forward, |step| step.target != "nav" || nav_row(app, step.id).is_some());
    match next {
        Some(at) => open(app, at),
        None if forward => finish(app),
        None => {}
    }
}

pub fn clear(app: &App) {
    let page = app.global::<Page>();
    let shown = page.get_shown();
    page.set_shown(false);
    page.set_cursor(false);
    page.set_goal("".into());
    page.set_target("".into());
    state(|s| s.tour = TourState::default());
    if shown {
        stage(app, "");
    }
}

fn finish(app: &App) {
    clear(app);
    navigation::home(app);
}

pub fn start(app: &App) {
    if gate::closed() {
        return navigation::home(app);
    }
    let Some(session) = state(|s| s.session.clone()) else { return };
    background(
        app,
        move || Session::protection(&session),
        |app, result| match result {
            _ if app.get_compact() || app.global::<Page>().get_shown() => {}
            Ok(now) => {
                state(|s| s.tour.protected = now.two_factor_enabled);
                open(app, 0);
            }
            Err(e @ Failure::Code(401, _)) => failed(app, &e),
            Err(e) => toast(app, &errors::text(&e)),
        },
    );
}

pub fn wire(app: &App) {
    let page = app.global::<Page>();
    page.set_link(LINK.into());
    bind!(app, page.on_start, || start(app));
    bind!(app, page.on_next, || turn(app, true));
    bind!(app, page.on_back, || turn(app, false));
    bind!(app, page.on_finish, || finish(app));
    bind!(app, page.on_hurry, || app.global::<Page>().set_typed(true));
    bind!(app, page.on_replay, || play(app, true));
    bind!(app, page.on_protect, || {
        clear(app);
        settings::begin(app, "setup");
    });
}

#[cfg(test)]
mod tests {
    use super::{neighbour, scene, Beat, Show, STEPS};

    #[test]
    fn every_scene_has_a_script() {
        for step in STEPS.iter().filter(|s| s.show == Show::Scene) {
            let beats = scene(step.id).0;
            assert!(beats.iter().any(|b| matches!(b, Beat::Do(_))), "{}", step.id);
        }
    }

    #[test]
    fn missing_sections_are_skipped_both_ways() {
        let at = |id: &str| STEPS.iter().position(|s| s.id == id).unwrap();
        let present = |step: &super::Step| step.id != "team" && step.id != "log";
        assert_eq!(neighbour(at("fav"), true, present), Some(at("report")));
        assert_eq!(neighbour(at("report"), false, present), Some(at("fav")));
        assert_eq!(neighbour(at("trash"), true, present), Some(at("account")));
        assert_eq!(neighbour(0, false, present), None);
        assert_eq!(neighbour(STEPS.len() - 1, true, present), None);
    }
}
