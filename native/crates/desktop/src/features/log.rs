use crate::app::bind::bind;
use crate::app::feedback::failed;
use crate::app::state::{state, State};
use crate::app::tasks::background;
use crate::features::items::list::load as load_folder;
use crate::features::navigation::home;
use crate::features::settings as account;
use crate::features::team::role_name;
use crate::i18n::{self, t, tf};
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{dates, errors};
use crate::{App, Choice, DayCell, Log, LogKind, LogRow};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, SecondsFormat, TimeZone, Utc};
use passtuck_api::{Failure, LogEntry, LogQuery, Member, Role, LOG_PAGE};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc};
use std::collections::HashMap;
use std::sync::Arc;

pub const LOG: &str = "log";

const REVEAL: [(&str, &str); 7] = [
    ("show", "eye"),
    ("copy", "copy"),
    ("totp", "clock"),
    ("notes", "note"),
    ("edit", "edit"),
    ("move", "folderMove"),
    ("passkey", "fingerprint"),
];

const FIELDS: [&str; 9] = ["url", "username", "password", "totp", "host", "port", "privateKey", "database", "domain"];

const FILTERS: [(&str, &str); 10] = [
    ("logf.reveal", "item.reveal"),
    ("logf.copy", "item.copy,item.open"),
    ("logf.items", "item.create,item.update,item.delete,item.move"),
    ("logf.folders", "project.*,client.*"),
    ("logf.access", "access.*"),
    ("logf.members", "member.*,invite.*"),
    ("logf.roles", "role.*"),
    ("logf.requests", "request.*"),
    ("logf.changes", "change.*"),
    ("logf.settings", "org.*"),
];

const PERIODS: [&str; 5] = ["logf.allTime", "logf.today", "logf.days7", "logf.days30", "logf.custom"];

const CUSTOM: usize = 4;

const CELLS: u64 = 42;

#[derive(Default)]
pub struct LogState {
    entries: Vec<LogEntry>,
    labels: HashMap<String, String>,
    members: Vec<Member>,
    roles: Vec<Role>,
    more: bool,
    job: u32,
    person: usize,
    action: usize,
    period: usize,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    ending: bool,
    month: NaiveDate,
}

fn action_icon(action: &str) -> Option<&'static str> {
    Some(match action {
        "item.reveal" => "eye",
        "item.create" => "plus",
        "item.update" => "edit",
        "item.import" => "upload",
        "item.restored" | "project.restored" => "restore",
        "item.checked" | "member.activated" | "request.imported" => "check",
        "change.requested" => "clock",
        "change.rejected" | "change.cancelled" | "request.cancelled" => "close",
        "item.delete" | "item.purged" | "project.purged" | "project.deleted" | "client.deleted" | "role.deleted" => "trash",
        "item.move" => "folderMove",
        "item.copy" => "copy",
        "item.open" => "external",
        "project.created" => "folder",
        "project.grant" | "access.grant" => "key",
        "project.revoke" | "access.revoke" | "access.restrict" => "lock",
        "client.created" => "group",
        "member.joined" | "member.added" | "member.role" | "role.created" | "role.updated" | "org.created" => "users",
        "member.removed" => "logout",
        "invite.created" => "link",
        "request.created" | "request.submitted" => "send",
        "org.updated" => "settings",
        "org.export" => "download",
        "org.audit" => "shield",
        "org.offline" => "offline",
        _ => return None,
    })
}

fn describe(e: &LogEntry) -> (String, &'static str) {
    let d = &e.details;
    if e.action == "org.updated" {
        if let Some(on) = d["avatar"].as_bool() {
            return (t(if on { "log.org.logoSet" } else { "log.org.logoRemoved" }), "settings");
        }
        if let Some(name) = d["name"].as_str().filter(|n| !n.is_empty()) {
            return (tf("log.org.renamed", &[("name", name)]), "settings");
        }
        if let Some(on) = d["require2fa"].as_bool() {
            return (t(if on { "log.org.2faOn" } else { "log.org.2faOff" }), "shield");
        }
    }
    let field = || match d["field"].as_str().filter(|f| FIELDS.contains(f)) {
        Some(field) => t(&format!("log.f.{field}")),
        None => t("log.f.data"),
    };
    if e.action == "item.reveal" {
        if let Some((name, icon)) = REVEAL.iter().find(|(name, _)| d["action"] == *name) {
            return (tf(&format!("log.reveal.{name}"), &[("field", &field())]), icon);
        }
    }
    if e.action == "item.copy" {
        return (tf("log.item.copy", &[("field", &field())]), "copy");
    }
    match action_icon(&e.action) {
        Some(icon) => (t(&format!("log.{}", e.action)), icon),
        None => (e.action.clone(), "list"),
    }
}

struct Names<'a> {
    s: &'a State,
    log: &'a LogState,
}

impl Names<'_> {
    fn label(&self, kind: char, id: &str) -> Option<String> {
        self.log.labels.get(&format!("{kind}:{id}")).cloned()
    }

    fn folder(&self, id: Option<&str>) -> Option<String> {
        let id = id?;
        self.s.vault.folders.iter().find(|f| f.id == id).map(|f| f.name.clone()).or_else(|| self.label('p', id))
    }

    fn group(&self, id: Option<&str>) -> Option<String> {
        let id = id?;
        self.s.vault.groups.iter().find(|g| g.id == id).map(|g| g.name.clone()).or_else(|| self.label('c', id))
    }

    fn item(&self, id: &str) -> Option<String> {
        self.s.locate(id).map(|(_, i)| i.meta.name.clone()).or_else(|| self.label('i', id))
    }

    fn email(&self, id: &Value) -> String {
        self.log.members.iter().find(|m| *id == m.user_id.as_str()).map_or_else(|| t("log.member"), |m| m.email.clone())
    }

    fn role(&self, id: &Value) -> Option<String> {
        self.log.roles.iter().find(|r| *id == r.id.as_str()).map(|r| role_name(Some(r)))
    }

    fn object(&self, e: &LogEntry) -> String {
        let d = &e.details;
        let quoted = |name: Option<String>| name.filter(|n| !n.is_empty()).map(|n| format!(" «{n}»")).unwrap_or_default();
        let gone = || t("log.deletedFolder");
        let role = || {
            if d["role"] == "owner" {
                Some(t("role.owner"))
            } else if d["roleId"].is_string() {
                self.role(&d["roleId"])
            } else {
                d["role"].as_str().map(|r| t(&format!("role.{r}")))
            }
        };
        let (kind, _) = e.action.split_once('.').unwrap_or_default();
        match kind {
            "role" => quoted(d["name"].as_str().map(String::from).or_else(|| self.role(&d["roleId"]))),
            "access" => {
                let id = d["targetId"].as_str();
                let target = match d["targetKind"].as_str() {
                    Some("org") => t("access.viaOrg"),
                    Some("client") => format!("«{}»", self.group(id).unwrap_or_default()),
                    _ => format!("«{}»", self.folder(id).unwrap_or_else(gone)),
                };
                if e.action == "access.restrict" && d["subjectId"].is_null() {
                    return format!(" {target}");
                }
                let who = if d["subjectKind"] == "role" { self.role(&d["subjectId"]) } else { Some(self.email(&d["subjectId"])) };
                let perms: Vec<_> = d["perms"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let perms: Vec<_> = perms.iter().map(|p| t(&format!("res.{p}")).to_lowercase()).collect();
                let perms = if perms.is_empty() { String::new() } else { format!(" ({})", perms.join(", ")) };
                format!(" {target} · {}{perms}", who.unwrap_or_default())
            }
            "change" => {
                let target = match &e.item_id {
                    Some(id) => self.item(id),
                    None => self.folder(e.project_id.as_deref()),
                };
                let kind = d["kind"].as_str().map(|k| format!(" ({})", t(&format!("chg.kind.{k}")).to_lowercase())).unwrap_or_default();
                let author = Some(&d["author"]).filter(|a| e.action == "change.rejected" && a.is_string());
                let author = author.map(|a| format!(" {}", tf("log.for", &[("email", &self.email(a))]))).unwrap_or_default();
                format!("{}{kind}{author}", quoted(target))
            }
            "item" if e.item_id.is_some() => {
                let name = self.item(e.item_id.as_deref().unwrap_or_default()).unwrap_or_else(|| t("log.deletedItem"));
                let mut text = format!(" «{name}»");
                if e.action == "item.move" {
                    let from = self.folder(d["from"].as_str()).unwrap_or_else(gone);
                    let to = self.folder(e.project_id.as_deref()).unwrap_or_else(gone);
                    text += &format!(" {}", tf("log.fromTo", &[("from", &from), ("to", &to)]));
                }
                if e.action == "item.update" && d["rotated"] == true {
                    text += &format!(" · {}", t("log.rotated"));
                }
                text
            }
            "project" => {
                let mut text = quoted(Some(self.folder(e.project_id.as_deref()).unwrap_or_else(gone)));
                if d["userId"].is_string() {
                    text += &format!(" {}", tf("log.for", &[("email", &self.email(&d["userId"]))]));
                }
                if let Some(until) = d["expiresAt"].as_str().filter(|_| e.action == "project.grant") {
                    text += &format!(" {}", tf("log.until", &[("date", &dates::day(until))]));
                }
                text
            }
            "client" => quoted(self.group(d["clientId"].as_str())),
            "member" if e.action == "member.joined" => {
                role().map(|role| format!(" {}", tf("log.asRole", &[("role", &role)]))).unwrap_or_default()
            }
            "member" if d["userId"].is_string() => {
                let own = d["userId"].as_str() == e.user_id.as_deref();
                let who = if own { String::new() } else { format!(" {}", self.email(&d["userId"])) };
                let to = role().filter(|_| e.action == "member.role").map(|role| format!(" {}", tf("log.toRole", &[("role", &role)])));
                who + &to.unwrap_or_default()
            }
            "invite" => {
                let email = d["email"].as_str().map_or_else(|| t("team.anyEmail"), Into::into);
                format!(" ({})", role().into_iter().chain([email]).collect::<Vec<_>>().join(", "))
            }
            _ => String::new(),
        }
    }

    fn row(&self, n: usize, e: &LogEntry) -> LogRow {
        let (label, image) = describe(e);
        let who = e.email.clone().unwrap_or_else(|| t(if e.action == "request.submitted" { "log.guest" } else { "log.system" }));
        let approved = Some(&e.details["approvedBy"]).filter(|a| a.is_string());
        let mut info = vec![dates::date(&e.at)];
        if let Some(at) = e.details["offlineAt"].as_str() {
            info.push(tf("log.offlineAt", &[("time", &dates::date(at))]));
        }
        if let Some(name) = self.folder(e.project_id.as_deref()).filter(|_| !e.action.starts_with("project.")) {
            info.push(tf("log.folder", &[("name", &name)]));
        }
        info.extend(e.ip.clone().filter(|ip| !ip.is_empty()));
        LogRow {
            kind: LogKind::Entry,
            first: n == 0,
            icon: icon(image),
            bright: matches!(e.action.as_str(), "item.reveal" | "item.copy"),
            who: who.into(),
            text: format!("{label}{}", self.object(e)).into(),
            approved: approved.map(|a| format!(" · {}", tf("log.approvedBy", &[("email", &self.email(a))]))).unwrap_or_default().into(),
            info: info.join(" · ").into(),
        }
    }
}

fn midnight(day: NaiveDate) -> Option<String> {
    let at: DateTime<Local> = Local.from_local_datetime(&day.and_hms_opt(0, 0, 0)?).earliest()?;
    Some(at.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn range(log: &LogState, today: NaiveDate) -> (Option<NaiveDate>, Option<NaiveDate>) {
    match log.period {
        1 => (Some(today), None),
        2 => (today.checked_sub_days(Days::new(6)), None),
        3 => (today.checked_sub_days(Days::new(29)), None),
        CUSTOM => (log.from, log.to.and_then(|d| d.checked_add_days(Days::new(1)))),
        _ => (None, None),
    }
}

fn put_rows(app: &App, rows: Vec<LogRow>) {
    let page = app.global::<Log>();
    let shown = page.get_rows();
    let Some(list) = shown.as_any().downcast_ref::<slint::VecModel<LogRow>>().filter(|l| l.row_count() > 0) else {
        return page.set_rows(model(rows));
    };
    while list.row_count() > rows.len() {
        list.remove(list.row_count() - 1);
    }
    for (n, row) in rows.into_iter().enumerate() {
        match list.row_data(n) {
            Some(old) if old == row => {}
            Some(_) => list.set_row_data(n, row),
            None => list.push(row),
        }
    }
}

pub fn show_log(app: &App) {
    if app.get_section() != LOG {
        return;
    }
    let choice = |name: String| Choice { name: name.into(), ..Choice::default() };
    let found = state(|s| {
        let log = s.log.as_ref()?;
        let names = Names { s, log };
        let rows = log.entries.iter().enumerate().map(|(n, e)| names.row(n, e));
        let edge = |kind, first| LogRow { kind, first, ..LogRow::default() };
        let rows = [edge(LogKind::Head, true)].into_iter().chain(rows).chain([edge(LogKind::End, log.entries.is_empty())]).collect();
        let people = [t("log.allMembers")].into_iter().chain(log.members.iter().map(|m| m.email.clone())).map(choice).collect();
        let days = s.vault.org.plan.as_ref().map_or(0, |p| p.limits.log_days);
        let note = if days > 0 { tf("plan.logNote", &[("days", &days.to_string())]) } else { String::new() };
        let date = |d: Option<NaiveDate>| d.map(|d| d.format("%d.%m.%Y").to_string()).unwrap_or_default();
        Some((rows, people, note, log.more, [log.person, log.action, log.period], date(log.from), date(log.to)))
    });
    let Some((rows, people, note, more, [person, action, period], from, to)) = found else { return };
    let page = app.global::<Log>();
    page.set_people(model(people));
    page.set_actions(model([t("logf.allActions")].into_iter().chain(FILTERS.iter().map(|(label, _)| t(label))).map(choice).collect()));
    page.set_periods(model(PERIODS.iter().map(|label| choice(t(label))).collect()));
    page.set_plan_note(note.into());
    page.set_more(more);
    page.set_person(person as i32);
    page.set_action(action as i32);
    page.set_period(period as i32);
    page.set_custom(period == CUSTOM);
    page.set_from(from.into());
    page.set_to(to.into());
    put_rows(app, rows);
}

pub fn clear(app: &App) {
    state(|s| s.log = None);
    let page = app.global::<Log>();
    page.set_rows(ModelRc::default());
    page.set_people(ModelRc::default());
    page.set_error("".into());
    page.set_loaded(false);
    page.set_menu("".into());
    page.set_busy(false);
}

pub fn leave(app: &App) {
    if app.get_section() == LOG {
        clear(app);
    }
}

pub fn show(app: &App) {
    home(app);
    account::clear(app);
    clear(app);
    state(|s| s.log = Some(LogState::default()));
    app.set_section(LOG.into());
    show_log(app);
    load(app, false);
    load_people(app);
    state(|s| s.vault.folders.iter().filter(|f| f.key.is_some()).map(|f| f.id.clone()).collect::<Vec<_>>())
        .iter()
        .for_each(|f| load_folder(app, f));
}

fn load_people(app: &App) {
    let Some((session, team)) = state(|s| Some((s.session.clone()?, s.vault.org.id.clone()))) else { return };
    let wanted = team.clone();
    background(
        app,
        move || session.people(&team),
        move |app, result| {
            let Ok((members, roles)) = result else { return };
            state(|s| {
                if let Some(log) = s.log.as_mut().filter(|_| s.vault.org.id == wanted) {
                    (log.members, log.roles) = (members, roles);
                }
            });
            show_log(app);
        },
    );
}

fn load(app: &App, further: bool) {
    let found = state(|s| {
        let (session, team) = (s.session.clone()?, s.vault.org.id.clone());
        let log = s.log.as_mut()?;
        log.job += 1;
        let (from, to) = range(log, Local::now().date_naive());
        let query = LogQuery {
            before: further.then(|| log.entries.last().map(|e| e.id)).flatten(),
            user: log.person.checked_sub(1).and_then(|n| log.members.get(n)).map(|m| m.user_id.clone()),
            actions: log.action.checked_sub(1).and_then(|n| FILTERS.get(n)).map(|(_, actions)| *actions),
            from: from.and_then(midnight),
            to: to.and_then(midnight),
        };
        Some((session, team, query, log.job))
    });
    let Some((session, team, query, job)) = found else { return };
    let owner = Arc::downgrade(&session);
    let page = app.global::<Log>();
    page.set_busy(true);
    page.set_error("".into());
    let wanted = team.clone();
    background(
        app,
        move || session.log(&team, &query),
        move |app, result| {
            let same = state(|s| {
                let same = s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())) && s.vault.org.id == wanted;
                same && s.log.as_ref().is_some_and(|l| l.job == job)
            });
            if same {
                app.global::<Log>().set_busy(false);
                match result {
                    Ok(entries) => arrived(app, entries, further),
                    Err(e) => refused(app, &e),
                }
            }
        },
    );
}

fn refused(app: &App, e: &Failure) {
    if matches!(e, Failure::Code(401, code) if code == "unauthorized") {
        return failed(app, e);
    }
    app.global::<Log>().set_error(errors::text(e).into());
}

fn arrived(app: &App, entries: Vec<LogEntry>, further: bool) {
    state(|s| {
        let Some(log) = s.log.as_mut() else { return };
        for e in &entries {
            let id = match e.action.as_str() {
                "item.delete" => e.item_id.as_ref().map(|id| format!("i:{id}")),
                "project.deleted" => e.project_id.as_ref().map(|id| format!("p:{id}")),
                "client.deleted" => e.details["clientId"].as_str().map(|id| format!("c:{id}")),
                _ => None,
            };
            let name = e.details["label"].as_str().and_then(|label| s.vault.open_label(label));
            if let (Some(id), Some(name)) = (id, name) {
                log.labels.insert(id, name);
            }
        }
        log.more = entries.len() == LOG_PAGE;
        if !further {
            log.entries.clear();
        }
        log.entries.extend(entries);
    });
    app.global::<Log>().set_loaded(true);
    show_log(app);
}

fn change(app: &App, f: impl FnOnce(&mut LogState) -> bool) {
    if state(|s| s.log.as_mut().is_some_and(f)) {
        show_log(app);
        load(app, false);
    }
}

fn pick(app: &App, what: &str, n: i32) {
    let n = n as usize;
    change(app, |log| {
        let old = match what {
            "person" => &mut log.person,
            "action" => &mut log.action,
            _ => &mut log.period,
        };
        std::mem::replace(old, n) != n
    });
}

fn reset(app: &App) {
    change(app, |log| {
        (log.person, log.action, log.period, log.from, log.to) = (0, 0, 0, None, None);
        true
    });
}

fn calendar(app: &App, side: &str) {
    state(|s| {
        let Some(log) = s.log.as_mut() else { return };
        log.ending = side == "to";
        let near = if log.ending { log.to.or(log.from) } else { log.from.or(log.to) };
        log.month = near.unwrap_or_else(|| Local::now().date_naive());
    });
    show_month(app);
}

fn first_cell(month: NaiveDate) -> NaiveDate {
    let first = month.with_day(1).unwrap_or(month);
    first.checked_sub_days(Days::new(first.weekday().num_days_from_monday().into())).unwrap_or(first)
}

fn show_month(app: &App) {
    let today = Local::now().date_naive();
    let Some((title, cells)) = state(|s| {
        let log = s.log.as_ref()?;
        let (start, chosen) = (first_cell(log.month), if log.ending { log.to } else { log.from });
        let allowed = |d: NaiveDate| if log.ending { log.from.is_none_or(|f| d >= f) } else { log.to.is_none_or(|to| d <= to) };
        let cell = |d: NaiveDate| DayCell {
            text: d.day().to_string().into(),
            enabled: allowed(d),
            outside: d.month() != log.month.month(),
            on: chosen == Some(d),
            today: d == today,
        };
        let cells = (0..CELLS).filter_map(|n| start.checked_add_days(Days::new(n))).map(cell).collect();
        Some((format!("{} {}", i18n::month_title(log.month.month0() as usize), log.month.year()), cells))
    }) else {
        return;
    };
    let page = app.global::<Log>();
    page.set_weekdays(model(i18n::weekdays().iter().map(|d| (*d).into()).collect()));
    page.set_month(title.into());
    page.set_days(model(cells));
}

fn turn(app: &App, by: i32) {
    state(|s| {
        let Some(log) = s.log.as_mut() else { return };
        let step = Months::new(1);
        let next = if by < 0 { log.month.checked_sub_months(step) } else { log.month.checked_add_months(step) };
        log.month = next.filter(|d| (1970..=2100).contains(&d.year())).unwrap_or(log.month);
    });
    show_month(app);
}

fn put_day(app: &App, day: Option<NaiveDate>) {
    change(app, |log| {
        let side = if log.ending { &mut log.to } else { &mut log.from };
        std::mem::replace(side, day) != day
    });
}

fn pick_day(app: &App, n: i32) {
    let day = state(|s| first_cell(s.log.as_ref()?.month).checked_add_days(Days::new(n as u64)));
    if day.is_some() {
        put_day(app, day);
    }
}

pub fn wire(app: &App) {
    let page = app.global::<Log>();
    bind!(app, page.on_pick, |what, n| pick(app, &what, n));
    bind!(app, page.on_reset, || reset(app));
    bind!(app, page.on_show_more, || load(app, true));
    bind!(app, page.on_calendar, |side| calendar(app, &side));
    bind!(app, page.on_turn, |by| turn(app, by));
    bind!(app, page.on_pick_day, |n| pick_day(app, n));
    bind!(app, page.on_clear_day, || put_day(app, None));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::find;
    use serde_json::json;

    fn entry(action: &str, details: Value) -> LogEntry {
        LogEntry { action: action.into(), details, ..LogEntry::default() }
    }

    #[test]
    fn periods_cover_whole_days() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 3, d);
        let mut log = LogState { period: 2, ..LogState::default() };
        assert_eq!(range(&log, day(10).unwrap()), (day(4), None));
        (log.period, log.to) = (CUSTOM, day(5));
        assert_eq!(range(&log, day(10).unwrap()), (None, day(6)));
        assert_eq!(first_cell(day(15).unwrap()), NaiveDate::from_ymd_opt(2026, 2, 23).unwrap());
    }

    #[test]
    fn every_known_action_has_words() {
        for (action, _) in [("item.open", 0), ("org.offline", 0), ("project.grant", 0), ("access.restrict", 0), ("change.requested", 0)] {
            assert!(find(&format!("log.{action}")).is_some(), "{action}");
        }
        assert_eq!(describe(&entry("future.thing", json!({}))), ("future.thing".into(), "list"));
        assert_eq!(describe(&entry("item.reveal", json!({"action": "copy", "field": "<b>"}))).1, "copy");
        assert_eq!(describe(&entry("org.updated", json!({"require2fa": true}))).1, "shield");
    }

    #[test]
    fn survives_odd_details() {
        let (s, log) = (State::default(), LogState::default());
        let names = Names { s: &s, log: &log };
        for details in [json!(null), json!([]), json!({"perms": 5, "userId": 7, "role": {}, "targetKind": "x"})] {
            for action in ["access.grant", "change.rejected", "project.grant", "member.role", "invite.created", "role.updated", "x"] {
                names.row(0, &entry(action, details.clone()));
            }
        }
    }
}
