use super::{collect, ImportError, Imported, Raw, Result};
use std::collections::HashMap;

const SYNONYMS: [(&str, &[&str]); 9] = [
    ("name", &["name", "title", "item name", "account", "entry"]),
    ("url", &["url", "login_uri", "website", "web site", "uri", "urls", "login url", "address"]),
    ("username", &["username", "login_username", "login", "user", "user name", "email", "login name", "username1"]),
    ("password", &["password", "login_password", "pass"]),
    ("totp", &["totp", "login_totp", "otpauth", "otp", "otpsecret", "one-time password", "2fa", "otp secret", "totp secret"]),
    ("notes", &["notes", "note", "extra", "comments", "comment", "description"]),
    ("folder", &["folder", "grouping", "group", "vault", "collection", "collections"]),
    ("type", &["type", "item type", "kind"]),
    ("fields", &["fields", "custom fields"]),
];

fn delimiter(text: &str) -> char {
    let (mut commas, mut semicolons, mut quoted) = (0, 0, false);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\n' | '\r' => break,
            ',' => commas += 1,
            ';' => semicolons += 1,
            _ => {}
        }
    }
    if semicolons > commas {
        ';'
    } else {
        ','
    }
}

pub fn parse(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let delimiter = delimiter(text);
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                cell.push(c);
            } else if chars.next_if_eq(&'"').is_some() {
                cell.push('"');
            } else {
                quoted = false;
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' {
                chars.next_if_eq(&'\n');
            }
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    rows
}

fn source(head: &[String]) -> &'static str {
    let has = |all: &[&str]| all.iter().all(|c| head.iter().any(|h| h == c));
    match () {
        _ if has(&["login_uri", "login_username", "login_password"]) => "bitwarden",
        _ if has(&["grouping", "extra"]) => "lastpass",
        _ if has(&["httprealm", "formactionorigin"]) => "firefox",
        _ if has(&["vault", "createtime"]) || has(&["vault", "modifytime"]) => "proton",
        _ if has(&["otpsecret", "category"]) || has(&["username2", "title"]) => "dashlane",
        _ if has(&["group", "title", "username", "password"]) => "keepass",
        _ if has(&["otpauth"]) => "1password",
        _ if has(&["name", "url", "username", "password"]) && head.len() <= 5 => "chrome",
        _ => "csv",
    }
}

pub fn import(text: &str) -> Result<Imported> {
    let rows = parse(text);
    let Some((titles, rows)) = rows.split_first().filter(|(_, rest)| !rest.is_empty()) else { return Err(ImportError::Empty) };
    let head: Vec<String> = titles.iter().map(|h| h.trim().to_lowercase()).collect();
    let find = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let columns: HashMap<&str, usize> = SYNONYMS.iter().filter_map(|(key, names)| Some((*key, find(names)?))).collect();
    if !["password", "url", "notes"].iter().any(|k| columns.contains_key(k)) {
        return Err(ImportError::UnknownFormat);
    }
    let source = source(&head);
    let read = |r: &Vec<String>| {
        let at = |n: Option<usize>| n.and_then(|n| r.get(n)).cloned().unwrap_or_default();
        let get = |key: &str| at(columns.get(key).copied());
        let labelled = |n: usize, title: &str| {
            let value = r.get(n).map(|v| v.trim()).filter(|v| !v.is_empty())?;
            Some(format!("{}: {value}", title.trim()))
        };
        let mut extra = vec![get("fields").trim().to_string()];
        if source == "dashlane" {
            extra.extend(["username2", "username3"].iter().filter_map(|c| labelled(find(&[c])?, c)));
        }
        if source == "csv" {
            let unknown = (0..titles.len()).filter(|n| !columns.values().any(|c| c == n));
            extra.extend(unknown.filter_map(|n| labelled(n, &titles[n])));
        }
        let mut username = get("username");
        if username.is_empty() && source == "proton" {
            username = at(find(&["email"]));
        }
        let folder = get("folder");
        Raw {
            name: get("name"),
            url: get("url"),
            username,
            password: get("password"),
            totp: get("totp"),
            notes: get("notes"),
            folder: Some(if source == "lastpass" { folder.replace('\\', "/") } else { folder }),
            kind: get("type"),
            extra,
        }
        .finish()
    };
    Ok(collect(source, rows.iter().map(read)))
}
