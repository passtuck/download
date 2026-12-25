use super::{changed, rename, TEAM};
use crate::app::feedback::{failed, toast};
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::teams::show_teams;
use crate::i18n::t;
use crate::presentation::{dates, errors};
use crate::{App, Team};
use passtuck_api::{Failure, TeamPatch};
use passtuck_core::vault::Org;
use slint::{ComponentHandle, SharedString};
use std::sync::Arc;

const FIELDS: [&str; 4] = ["name", "description", "website", "contact"];

pub fn fill(app: &App) {
    let page = app.global::<Team>();
    let org = state(|s| s.vault.org.clone());
    page.set_name(org.name.into());
    page.set_description(org.description.into());
    page.set_website(org.website.into());
    page.set_contact(org.contact_email.into());
}

pub fn show_facts(app: &App, org: &Org) {
    let page = app.global::<Team>();
    let or_dash = |text: String| SharedString::from(if text.is_empty() { "—".into() } else { text });
    page.set_owner_email(or_dash(org.owner_email.clone().unwrap_or_default()));
    page.set_created(or_dash(dates::day(&org.created_at)));
    page.set_total(or_dash(org.member_count.map(|n| n.to_string()).unwrap_or_default()));
    page.set_require2fa(org.require2fa);
    page.set_approval(org.require_approval);
}

fn get(page: &Team, key: &str) -> String {
    match key {
        "name" => page.get_name(),
        "description" => page.get_description(),
        "website" => page.get_website(),
        "contact" => page.get_contact(),
        _ => page.get_new_role(),
    }
    .into()
}

fn put(page: &Team, key: &str, value: &str) {
    match key {
        "name" => page.set_name(value.into()),
        "description" => page.set_description(value.into()),
        "website" => page.set_website(value.into()),
        "contact" => page.set_contact(value.into()),
        _ => page.set_new_role(value.into()),
    }
}

pub fn edited(app: &App, key: &str) {
    let most = match key {
        "name" => 100,
        "description" => 300,
        "website" => 200,
        "contact" => 254,
        _ => 60,
    };
    let page = app.global::<Team>();
    let value = get(&page, key);
    if value.chars().count() > most {
        put(&page, key, &value.chars().take(most).collect::<String>());
    }
}

fn website(value: &str) -> Option<String> {
    let lower = value.to_lowercase();
    if value.is_empty() || ["http://", "https://"].iter().any(|p| lower.strip_prefix(p).is_some_and(|r: &str| !r.is_empty())) {
        return Some(String::from(value)).filter(|v| !v.contains(char::is_whitespace));
    }
    let host = value.split('/').next().unwrap_or_default();
    let label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let fine = host.contains('.') && host.split('.').all(label) && !value.contains(char::is_whitespace);
    fine.then(|| format!("https://{value}"))
}

fn save(app: &App, patch: TeamPatch, applied: impl FnOnce(&mut Org) + Send + 'static, undo: Option<fn(&Team)>) {
    let Some((session, id)) = state(|s| Some((s.session.clone()?, s.vault.org.id.clone()))) else { return };
    let page = app.global::<Team>();
    page.set_message("".into());
    page.set_problem("".into());
    if undo.is_some() {
        page.set_busy(true);
    }
    let (owner, team) = (Arc::downgrade(&session), id.clone());
    background(
        app,
        move || session.update_team(&team, &patch),
        move |app, result| {
            if !state(|s| s.vault.org.id == id && s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr()))) {
                return;
            }
            let page = app.global::<Team>();
            let here = app.get_section() == TEAM;
            if undo.is_some() {
                page.set_busy(false);
            }
            match result {
                Ok(()) => {
                    state(|s| applied(&mut s.vault.org));
                    show_teams(app);
                    changed(app);
                    if here {
                        page.set_team_name(state(|s| s.vault.org.name.as_str().into()));
                        page.set_message(t("set.saved").into());
                    }
                }
                Err(Failure::Code(401, code)) if code == "unauthorized" => failed(app, &Failure::Code(401, code)),
                Err(e) => {
                    if let Some(undo) = undo {
                        undo(&page);
                    }
                    let text = errors::text(&e);
                    if here {
                        page.set_problem(text.into());
                    } else {
                        toast(app, &text);
                    }
                }
            }
        },
    );
}

pub fn commit(app: &App, key: &str) {
    let page = app.global::<Team>();
    let org = state(|s| s.vault.org.clone());
    if !org.can("team.settings") {
        return;
    }
    let value = get(&page, key).trim().to_string();
    let saved = match key {
        "name" => &org.name,
        "description" => &org.description,
        "website" => &org.website,
        _ => &org.contact_email,
    };
    if value == *saved {
        return;
    }
    let value = match key {
        "name" if value.is_empty() => return page.set_name(org.name.into()),
        "website" => match website(&value) {
            Some(fixed) => {
                page.set_website(fixed.as_str().into());
                fixed
            }
            None => {
                page.set_message("".into());
                return page.set_problem(t("team.badWebsite").into());
            }
        },
        _ => value,
    };
    let mut patch = TeamPatch::default();
    let next = Some(value.clone());
    match key {
        "name" => patch.name = next,
        "description" => patch.description = next,
        "website" => patch.website = next,
        _ => patch.contact_email = next,
    }
    let key = key.to_string();
    let applied = move |org: &mut Org| match key.as_str() {
        "name" => org.name = value,
        "description" => org.description = value,
        "website" => org.website = value,
        _ => org.contact_email = value,
    };
    save(app, patch, applied, None);
}

pub fn commit_all(app: &App) {
    if app.global::<Team>().get_tab() == "settings" {
        FIELDS.iter().for_each(|key| commit(app, key));
    }
    rename(app);
}

pub fn switch(app: &App, what: &str) {
    let page = app.global::<Team>();
    if page.get_busy() {
        return;
    }
    let approval = what == "approval";
    let on = !if approval { page.get_approval() } else { page.get_require2fa() };
    let flip: fn(&Team) = if approval { |p| p.set_approval(!p.get_approval()) } else { |p| p.set_require2fa(!p.get_require2fa()) };
    flip(&page);
    let mut patch = TeamPatch::default();
    *(if approval { &mut patch.require_approval } else { &mut patch.require2fa }) = Some(on);
    let applied = move |org: &mut Org| *(if approval { &mut org.require_approval } else { &mut org.require2fa }) = on;
    save(app, patch, applied, Some(flip));
}

#[cfg(test)]
mod tests {
    use super::website;

    #[test]
    fn completes_a_website_address() {
        assert_eq!(website("studio.com/team").as_deref(), Some("https://studio.com/team"));
        assert_eq!(website("http://a.b").as_deref(), Some("http://a.b"));
        assert_eq!(website("").as_deref(), Some(""));
        for bad in ["studio", "a b.com", "javascript:alert(1)", "https://", ".com", "ftp://a.b"] {
            assert_eq!(website(bad), None, "{bad}");
        }
    }
}
