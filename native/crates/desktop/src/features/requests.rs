use crate::app::bind::bind;
use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::items::clipboard::copy_quietly;
use crate::features::items::list::refresh_folder;
use crate::i18n::{plural, t, tf};
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, entry, errors};
use crate::{App, Choice, ReceivedRow, RequestRow, Requests, TypeRow};
use passtuck_api::{Failure, NewRequest, Request, Session};
use passtuck_core::crypto::Key;
use passtuck_core::vault::{template, Ready, Submission};
use slint::{ComponentHandle, ModelRc};
use std::collections::HashSet;
use std::sync::{Arc, Weak};
use zeroize::Zeroizing;

const DAYS: [i32; 4] = [1, 3, 7, 30];

const FIRST: [&str; 3] = ["hosting", "domain", "cms"];

const MAX_MESSAGE: usize = 2000;

const MAX_SHOWN: usize = 4000;

const MAX_INFO: usize = 300;

pub struct RequestsState {
    folder: String,
    key: Key,
    list: Vec<Request>,
    types: Vec<String>,
    link: Zeroizing<String>,
    open: Option<(String, Arc<Submission>)>,
    sent: HashSet<String>,
    job: u32,
}

fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.into(),
    }
}

fn type_name(kind: &str) -> String {
    if template::TYPES.iter().any(|(id, _)| *id == kind) {
        entry::kind_label(kind)
    } else {
        String::new()
    }
}

fn received(item: &Ready) -> ReceivedRow {
    let kind = item.meta.kind.as_str();
    let values: Vec<_> = template::template(kind).iter().filter_map(|f| item.meta.fields.get(f.key)).map(|v| cut(v, MAX_INFO)).collect();
    let mark = template::TYPES.iter().find(|(id, _)| *id == kind).map_or("key", |(_, mark)| *mark);
    ReceivedRow {
        icon: icon(mark),
        name: item.meta.name.as_str().into(),
        info: if values.is_empty() { type_name(kind) } else { values.join(" · ") }.into(),
    }
}

fn show_all(app: &App) {
    let page = app.global::<Requests>();
    state(|s| {
        let Some(x) = &s.requests else { return };
        let types = template::TYPES.iter().filter(|(id, _)| *id != "note").map(|(id, mark)| TypeRow {
            id: (*id).into(),
            label: entry::kind_label(id).into(),
            icon: icon(mark),
            on: x.types.iter().any(|ty| ty == id),
        });
        page.set_types(model(types.collect()));
        page.set_link(x.link.as_str().into());
        let row = |r: &Request| {
            let status = if r.expired { t("req.expired") } else { t(&format!("req.status.{}", r.status)) };
            let info = [status, dates::day(&r.created_at)].into_iter().chain(r.created_by.clone());
            RequestRow {
                id: r.id.as_str().into(),
                name: r.templates.iter().map(|ty| type_name(ty)).collect::<Vec<_>>().join(", ").into(),
                info: info.collect::<Vec<_>>().join(" · ").into(),
                submitted: r.status == "submitted",
                waiting: r.status == "open" && !r.expired,
            }
        };
        page.set_rows(model(x.list.iter().map(row).collect()));
        page.set_preview(x.open.is_some());
        if let Some((_, found)) = &x.open {
            page.set_received(tf("req.received", &[("count", &found.items.len().to_string())]).into());
            page.set_comment(cut(&found.comment, MAX_SHOWN).into());
            page.set_entries(model(found.items.iter().map(received).collect()));
        } else {
            page.set_comment("".into());
            page.set_entries(ModelRc::default());
        }
    });
}

pub fn open(app: &App) {
    let found = state(|s| {
        let folder = s.vault.folders.iter().find(|f| f.id == s.view && f.can("create"))?;
        s.requests = Some(RequestsState {
            folder: folder.id.clone(),
            key: folder.key.clone()?,
            list: Vec::new(),
            types: FIRST.map(String::from).to_vec(),
            link: Zeroizing::default(),
            open: None,
            sent: HashSet::new(),
            job: 0,
        });
        Some(())
    });
    if found.is_none() {
        return;
    }
    let page = app.global::<Requests>();
    page.set_error("".into());
    page.set_message("".into());
    page.set_duration(1);
    let choice = |d: &i32| Choice { name: plural("dur.days", *d).into(), ..Choice::default() };
    page.set_durations(model(DAYS.iter().map(choice).collect()));
    show_all(app);
    page.set_shown(true);
    run(app, |_, _, _| Ok(()), |_, ()| {});
}

pub fn close(app: &App) {
    state(|s| s.requests = None);
    let page = app.global::<Requests>();
    page.set_shown(false);
    page.set_menu("".into());
    page.set_received("".into());
    page.set_busy(false);
    page.set_preview(false);
    page.set_link("".into());
    page.set_message("".into());
    page.set_comment("".into());
    page.set_error("".into());
    page.set_rows(ModelRc::default());
    page.set_entries(ModelRc::default());
}

pub fn refresh(app: &App) {
    let gone = state(|s| {
        let x = s.requests.as_ref()?;
        Some(!s.vault.folders.iter().any(|f| f.id == x.folder && f.can("create")))
    });
    if gone == Some(true) {
        close(app);
    }
}

fn same_team(session: &Weak<Session>, team: &str) -> bool {
    state(|s| s.vault.org.id == team && s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), session.as_ptr())))
}

fn refused(app: &App, e: &Failure) {
    if matches!(e, Failure::Code(401, code) if code == "unauthorized") {
        return failed(app, e);
    }
    app.global::<Requests>().set_error(errors::text(e).into());
}

fn begin(app: &App) -> Option<(Arc<Session>, String, String, Key, u32)> {
    let found = state(|s| {
        let session = s.session.clone()?;
        let team = s.vault.org.id.clone();
        let x = s.requests.as_mut()?;
        x.job = passtuck_core::security::random::below(u32::MAX as usize) as u32;
        Some((session, team, x.folder.clone(), x.key.clone(), x.job))
    })?;
    let page = app.global::<Requests>();
    page.set_busy(true);
    page.set_error("".into());
    Some(found)
}

fn run<T: Send + 'static>(
    app: &App,
    work: impl FnOnce(&Session, &str, &Key) -> Result<T, Failure> + Send + 'static,
    done: impl FnOnce(&App, T) + 'static + Send,
) {
    let Some((session, team, folder, key, job)) = begin(app) else { return };
    let owner = Arc::downgrade(&session);
    background(
        app,
        move || {
            let value = work(&session, &folder, &key)?;
            Ok((value, session.requests(&folder)))
        },
        move |app, result: Result<_, Failure>| {
            if !same_team(&owner, &team) || state(|s| s.requests.as_ref().is_none_or(|x| x.job != job)) {
                return;
            }
            app.global::<Requests>().set_busy(false);
            match result {
                Ok((value, list)) => {
                    done(app, value);
                    match list {
                        Ok(list) => state(|s| {
                            if let Some(x) = s.requests.as_mut() {
                                x.list = list;
                            }
                        }),
                        Err(e) => refused(app, &e),
                    }
                    show_all(app);
                }
                Err(e) => refused(app, &e),
            }
        },
    );
}

fn pick_type(app: &App, kind: &str) {
    state(|s| {
        let Some(x) = s.requests.as_mut() else { return };
        match x.types.iter().position(|ty| ty == kind) {
            Some(at) => {
                x.types.remove(at);
            }
            None => x.types.push(kind.into()),
        }
    });
    show_all(app);
}

fn typed(app: &App) {
    let page = app.global::<Requests>();
    let text = page.get_message();
    if let Some((at, _)) = text.char_indices().nth(MAX_MESSAGE) {
        page.set_message(text[..at].into());
    }
}

fn create(app: &App) {
    let page = app.global::<Requests>();
    let templates = state(|s| s.requests.as_ref().map(|x| x.types.clone())).unwrap_or_default();
    if page.get_busy() {
        return;
    }
    if templates.is_empty() {
        return page.set_error(t("req.pickType").into());
    }
    let hours = DAYS.get(page.get_duration() as usize).copied().unwrap_or(DAYS[1]) * 24;
    let new = NewRequest { templates, message: page.get_message().trim().into(), hours };
    run(
        app,
        move |session, folder, key| session.create_request(folder, key, &new),
        |_, link| {
            state(|s| {
                if let Some(x) = s.requests.as_mut() {
                    x.link = link;
                }
            });
        },
    );
}

fn copy_link(app: &App) {
    if let Some(link) = state(|s| s.requests.as_ref().map(|x| x.link.to_string())) {
        copy_quietly(app, link);
    }
}

fn view(app: &App, id: &str) {
    let opened = state(|s| {
        let x = s.requests.as_mut()?;
        let request = x.list.iter().find(|r| r.id == id)?;
        let found = request.open(&x.key, entry::kind_label);
        Some(found.map(|found| {
            x.open = Some((id.into(), Arc::new(found)));
            x.sent.clear();
        }))
    });
    app.global::<Requests>().set_error("".into());
    match opened {
        Some(Ok(())) => show_all(app),
        Some(Err(e)) => refused(app, &e),
        None => {}
    }
}

fn back(app: &App) {
    state(|s| {
        if let Some(x) = s.requests.as_mut() {
            x.open = None;
        }
    });
    app.global::<Requests>().set_error("".into());
    show_all(app);
}

fn cancel(app: &App, id: &str) {
    let id = id.to_string();
    run(app, move |session, _, _| session.close_request(&id, "cancelled"), |app, ()| folders::reload(app, None));
}

fn import(app: &App) {
    if app.global::<Requests>().get_busy() {
        return;
    }
    let Some((id, found, mut sent)) = state(|s| {
        let x = s.requests.as_ref()?;
        let (id, found) = x.open.clone()?;
        Some((id, found, x.sent.clone()))
    }) else {
        return;
    };
    let Some((session, team, folder, key, job)) = begin(app) else { return };
    let (owner, place) = (Arc::downgrade(&session), folder.clone());
    background(
        app,
        move || {
            let result = session.import_request(&folder, &key, &id, &found.items, &mut sent);
            let list = if result.is_ok() { session.requests(&folder).ok() } else { None };
            (result, sent, list)
        },
        move |app, (result, sent, list)| {
            if !same_team(&owner, &team) {
                return;
            }
            let here = state(|s| {
                let x = s.requests.as_mut().filter(|x| x.job == job)?;
                x.sent = sent;
                if result.is_ok() {
                    x.open = None;
                    x.list = list.unwrap_or_default();
                }
                Some(())
            });
            refresh_folder(app, &place, None);
            if here.is_some() {
                app.global::<Requests>().set_busy(false);
                show_all(app);
            }
            match result {
                Ok(pending) => {
                    folders::reload(app, None);
                    toast(app, &t(if pending { "chg.importSent" } else { "project.imported" }));
                }
                Err(e) if here.is_some() => refused(app, &e),
                Err(e) => toast(app, &errors::text(&e)),
            }
        },
    );
}

pub fn wire(app: &App) {
    let page = app.global::<Requests>();
    bind!(app, page.on_open, || open(app));
    bind!(app, page.on_close, || close(app));
    bind!(app, page.on_pick_type, |kind| pick_type(app, &kind));
    bind!(app, page.on_typed, || typed(app));
    bind!(app, page.on_create, || create(app));
    bind!(app, page.on_copy, || copy_link(app));
    bind!(app, page.on_view, |id| view(app, &id));
    bind!(app, page.on_back, || back(app));
    bind!(app, page.on_cancel, |id| cancel(app, &id));
    bind!(app, page.on_import, || import(app));
}
