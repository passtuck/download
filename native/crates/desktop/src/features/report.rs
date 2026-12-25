use crate::app::bind::bind;
use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::items::list::show_items;
use crate::i18n::{self, plural, t, tf, Lang};
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, errors};
use crate::{App, Ask, Indent, Notice, Report as Page};
use passtuck_api::{Failure, Session};
use passtuck_core::crypto::Key;
use passtuck_core::security::audit::{self, Issues};
use slint::{ComponentHandle, ModelRc};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const REPORT: &str = "report";

const WORKERS: usize = 4;

#[derive(Default)]
pub struct Report {
    pub rows: Option<Vec<(String, Issues)>>,
    pub filter: usize,
    checked: i32,
    done: usize,
    total: usize,
    _alive: Alive,
}

#[derive(Default)]
struct Alive(Arc<AtomicBool>);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

impl Report {
    fn scanning(&self) -> bool {
        self.done < self.total
    }

    pub fn shown(&self) -> Vec<(String, Issues)> {
        let wanted = |i: &Issues| if self.filter == 0 { i.any() } else { i.all()[self.filter - 1] };
        let mut rows: Vec<_> = self.rows.iter().flatten().filter(|(_, i)| wanted(i)).cloned().collect();
        rows.sort_by_key(|(_, i)| i.rank());
        rows
    }

    pub fn issues(&self, id: &str) -> Option<Issues> {
        self.rows.iter().flatten().find(|(x, _)| x == id).map(|(_, i)| *i)
    }
}

enum Step {
    Found(Vec<(String, Issues)>, i32, usize),
    Progress(usize),
    Finished(Vec<Issues>, bool),
}

pub fn wire(app: &App) {
    app.global::<Indent>().on_of(|spaces| ("\u{a0}".repeat(spaces.round().clamp(0., 200.) as usize) + " ").into());
    let page = app.global::<Page>();
    bind!(app, page.on_rerun, || rerun(app));
    bind!(app, page.on_pick, |filter| pick(app, filter));
}

pub fn start(app: &App) {
    let found = state(|s| {
        let session = s.session.clone()?;
        let filter = s.report.as_ref().map_or(0, |r| r.filter);
        let alive = Arc::new(AtomicBool::new(true));
        s.report = Some(Report { filter, _alive: Alive(alive.clone()), ..Report::default() });
        let keys: HashMap<String, Key> = s.vault.folders.iter().filter_map(|f| Some((f.id.clone(), f.key.clone()?))).collect();
        Some((session, s.vault.org.id.clone(), keys, alive))
    });
    let Some((session, team, keys, alive)) = found else { return };
    let page = app.global::<Page>();
    page.set_error("".into());
    page.set_incomplete(false);
    show_state(app);
    let weak = app.as_weak();
    let mine = alive.clone();
    let tell = move |step: Step| {
        let alive = mine.clone();
        let _ = weak.upgrade_in_event_loop(move |app| {
            if alive.load(Ordering::Relaxed) {
                arrived(&app, step);
            }
        });
    };
    let checking = alive.clone();
    background(
        app,
        move || scan(&session, &team, &keys, &checking, &tell),
        move |app, result| {
            if let (Err(e), true) = (result, alive.load(Ordering::Relaxed)) {
                if matches!(&e, Failure::Code(401, code) if code == "unauthorized") {
                    return failed(app, &e);
                }
                app.global::<Page>().set_error(errors::text(&e).into());
            }
        },
    );
}

fn scan(
    session: &Session,
    team: &str,
    keys: &HashMap<String, Key>,
    alive: &AtomicBool,
    tell: &(impl Fn(Step) + Sync),
) -> Result<(), Failure> {
    let (ids, entries): (Vec<_>, Vec<_>) = session.passwords(team, keys, dates::age_days)?.into_iter().map(|d| (d.id, d.entry)).unzip();
    let audit = audit::check(&entries);
    drop(entries);
    let prefixes = audit.prefixes();
    tell(Step::Found(ids.into_iter().zip(audit.issues.iter().copied()).collect(), audit.checked as i32, prefixes.len()));
    if prefixes.is_empty() {
        return Ok(());
    }
    let shared = Mutex::new((prefixes, audit, 0, false));
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| loop {
                let next = shared.lock().ok().and_then(|mut x| x.0.pop());
                let Some(prefix) = next.filter(|_| alive.load(Ordering::Relaxed)) else { return };
                let reply = session.breaches(&prefix);
                let Ok(mut x) = shared.lock() else { return };
                match reply {
                    Ok(text) => x.1.note(&prefix, &text),
                    Err(_) => x.3 = true,
                }
                x.2 += 1;
                tell(Step::Progress(x.2));
            });
        }
    });
    if let Ok((_, audit, _, incomplete)) = shared.into_inner() {
        tell(Step::Finished(audit.issues, incomplete));
    }
    Ok(())
}

fn arrived(app: &App, step: Step) {
    let redraw = !matches!(step, Step::Progress(_));
    state(|s| {
        let Some(report) = &mut s.report else { return };
        match step {
            Step::Found(rows, checked, total) => {
                report.rows = Some(rows);
                report.checked = checked;
                report.total = total;
            }
            Step::Progress(done) => report.done = done.min(report.total.saturating_sub(1)),
            Step::Finished(issues, incomplete) => {
                report.done = report.total;
                for ((_, known), now) in report.rows.iter_mut().flatten().zip(issues) {
                    known.breached = now.breached;
                }
                app.global::<Page>().set_incomplete(incomplete);
            }
        }
    });
    show_state(app);
    if redraw {
        show_items(app);
        show_notices(app);
    }
}

pub fn show_state(app: &App) {
    let page = app.global::<Page>();
    let Some((ready, scanning, subtitle, counts, filter, progress)) = state(|s| {
        let r = s.report.as_ref()?;
        let mut counts = vec![0; 6];
        for (_, i) in r.rows.iter().flatten() {
            counts[0] += i32::from(i.any());
            i.all().iter().enumerate().for_each(|(n, on)| counts[n + 1] += i32::from(*on));
        }
        let subtitle = if r.rows.is_none() {
            t("rep.loading")
        } else if r.scanning() {
            tf("rep.scanning", &[("done", &r.done.to_string()), ("total", &r.total.to_string())])
        } else {
            plural("rep.checked", r.checked)
        };
        Some((r.rows.is_some(), r.scanning(), subtitle, counts, r.filter, r.done as f32 / r.total.max(1) as f32))
    }) else {
        return;
    };
    page.set_ready(ready);
    page.set_scanning(scanning);
    page.set_counts(model(counts));
    page.set_filter(filter as i32);
    page.set_progress(progress);
    let mut folder = app.get_folder();
    let done = ready && !scanning;
    folder.group = subtitle.into();
    folder.empty_title = t(if done { "rep.clean" } else { "rep.loading" }).into();
    folder.empty_text = if done { t("rep.cleanText") } else { String::new() }.into();
    app.set_folder(folder);
}

pub fn pick(app: &App, filter: i32) {
    state(|s| {
        if let Some(r) = &mut s.report {
            r.filter = filter.clamp(0, 5) as usize;
        }
    });
    show_state(app);
    show_items(app);
    app.invoke_reset_list();
}

pub fn rerun(app: &App) {
    start(app);
    show_items(app);
}

fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let gap = if i18n::current() == Lang::En { ',' } else { '\u{a0}' };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(gap);
        }
        out.push(c);
    }
    out
}

pub fn show_notices(app: &App) {
    let issues = state(|s| s.report.as_ref()?.issues(s.item.as_deref()?));
    let Some(i) = issues else { return app.set_notices(ModelRc::default()) };
    let count = i.breached.min(i64::from(i32::MAX)) as i32;
    let leaks = plural("rep.breachedText", count).replacen(&count.to_string(), &grouped(count.into()), 1);
    let reused = plural("rep.reusedText", i.reused as i32);
    let rows = [
        (i.breached > 0, "alert", t("rep.breached"), leaks, true),
        (i.weak, "key", t("rep.weak"), t("rep.weakText"), false),
        (i.reused > 0, "copy", t("rep.reused"), reused, false),
        (i.old, "clock", t("rep.old"), t("rep.oldText"), false),
    ];
    let shown = rows.into_iter().filter(|r| r.0);
    app.set_notices(model(
        shown.map(|(_, i, title, text, danger)| Notice { icon: icon(i), title: title.into(), text: text.into(), danger }).collect(),
    ));
}

pub fn ask_checked(app: &App) {
    let Some((id, name)) = state(|s| s.current().map(|(_, i)| (i.id.clone(), i.meta.name.clone()))) else { return };
    app.set_ask(Ask {
        shown: true,
        title: t("item.rotateOkTitle").into(),
        text: tf("item.rotateOkText", &[("name", &name)]).into(),
        action: t("item.rotateOk").into(),
        kind: "checked".into(),
        id: id.into(),
        ..Ask::default()
    });
}

pub fn checked(app: &App, id: &str) {
    let Some(session) = state(|s| s.session.clone()) else { return };
    let (owner, id, wanted) = (Arc::downgrade(&session), id.to_string(), id.to_string());
    background(
        app,
        move || session.rotation_ok(&id),
        move |app, result| {
            if state(|s| s.session.as_ref().is_none_or(|x| !std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            if let Err(e) = result {
                return failed(app, &e);
            }
            state(|s| {
                s.items.values_mut().flatten().filter(|i| i.id == wanted).for_each(|i| i.rotate = false);
                let rows = s.report.iter_mut().flat_map(|r| r.rows.iter_mut().flatten());
                rows.filter(|(x, _)| *x == wanted).for_each(|(_, i)| i.rotate = false);
            });
            show_state(app);
            show_items(app);
            folders::reload(app, None);
            toast(app, &t("item.rotateOkDone"));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_and_filters_problems() {
        let row = |id: &str, issues| (id.to_string(), issues);
        let mut r = Report {
            rows: Some(vec![
                row("old", Issues { old: true, ..Issues::default() }),
                row("fine", Issues::default()),
                row("leaked", Issues { breached: 3, old: true, ..Issues::default() }),
            ]),
            ..Report::default()
        };
        let ids = |r: &Report| r.shown().into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(ids(&r), ["leaked", "old"]);
        r.filter = 1;
        assert_eq!(ids(&r), ["leaked"]);
        assert_eq!(grouped(1_234_567), "1,234,567");
    }
}
