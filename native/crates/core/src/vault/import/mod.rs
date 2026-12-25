mod csv;
mod json;
mod passtuck;
#[cfg(test)]
mod tests;
mod zip;

use super::card::detect_brand;
use super::draft::Ready;
use super::item::{Card, Meta, Secret};
use super::template::template;
use crate::security::{random, strength};
use serde_json::{json, Value};
use std::collections::HashMap;
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, PartialEq)]
pub enum ImportError {
    UnknownFormat,
    EncryptedExport,
    Empty,
    BadFile,
    PasswordRequired,
    BadPassword,
}

impl ImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownFormat => "unknown_format",
            Self::EncryptedExport => "encrypted_export",
            Self::Empty => "empty",
            Self::BadFile => "bad_file",
            Self::PasswordRequired => "password_required",
            Self::BadPassword => "bad_password",
        }
    }
}

type Result<T> = std::result::Result<T, ImportError>;

#[derive(Clone, Default)]
pub struct ImportedItem {
    pub kind: String,
    pub name: String,
    pub fields: HashMap<String, String>,
    pub notes: String,
    pub folder: Option<String>,
    pub tags: Vec<String>,
    pub passkeys: Vec<Value>,
    pub favorite: bool,
}

pub struct Imported {
    pub source: &'static str,
    pub items: Vec<ImportedItem>,
    pub skipped: usize,
}

impl Drop for Imported {
    fn drop(&mut self) {
        for item in &mut self.items {
            item.fields.values_mut().for_each(Zeroize::zeroize);
            item.notes.zeroize();
        }
    }
}

#[derive(Default)]
struct Raw {
    name: String,
    url: String,
    username: String,
    password: String,
    totp: String,
    notes: String,
    folder: Option<String>,
    kind: String,
    extra: Vec<String>,
}

fn joined(parts: impl IntoIterator<Item = String>, between: &str) -> String {
    parts.into_iter().filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join(between)
}

fn or(value: String, other: &str) -> String {
    if value.is_empty() {
        other.into()
    } else {
        value
    }
}

pub fn host_name(url: &str) -> String {
    let full = if url.split_once("://").is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    }) {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    let parsed = url::Url::parse(&full).ok();
    let host = parsed.as_ref().and_then(|u| u.host_str()).unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).into()
}

impl Raw {
    fn finish(self) -> Option<ImportedItem> {
        let (url, username, totp) = (self.url.trim(), self.username.trim(), self.totp.trim());
        let notes = joined([self.notes, joined(self.extra, "\n")], "\n\n");
        let kind = self.kind.to_lowercase();
        let bare = url.is_empty() && username.is_empty() && self.password.is_empty() && totp.is_empty();
        let is_note = matches!(kind.as_str(), "note" | "securenote" | "secure note") || url == "http://sn" || bare;
        let mut name = self.name.trim().to_string();
        if name.is_empty() {
            name = or(host_name(url), username);
        }
        if name.is_empty() && is_note {
            name = notes.split('\n').next().unwrap_or_default().chars().take(60).collect();
        }
        if name.is_empty() && notes.is_empty() {
            return None;
        }
        let folder = self.folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
        let mut item = ImportedItem { notes, folder, ..ImportedItem::default() };
        if is_note {
            item.kind = "note".into();
            item.name = or(name, "Note");
            return Some(item);
        }
        item.kind = "login".into();
        item.name = or(name, "Login");
        for (key, value) in [("url", url), ("username", username), ("password", &self.password), ("totp", totp)] {
            if !value.is_empty() {
                item.fields.insert(key.into(), value.into());
            }
        }
        Some(item)
    }
}

fn collect(source: &'static str, found: impl IntoIterator<Item = Option<ImportedItem>>) -> Imported {
    let (mut items, mut skipped) = (Vec::new(), 0);
    for item in found {
        match item {
            Some(item) => items.push(item),
            None => skipped += 1,
        }
    }
    Imported { source, items, skipped }
}

pub fn import_file(name: &str, bytes: &[u8], password: Option<&str>, now: &str) -> Result<Imported> {
    let read = |name: &str, bytes: &[u8]| {
        let text = Zeroizing::new(String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).into_owned());
        let looks = text.trim_start().starts_with(['{', '[']);
        if !name.to_lowercase().ends_with(".json") && !name.ends_with("export.data") && !looks {
            return csv::import(&text);
        }
        let data: Value = serde_json::from_str(&text).map_err(|_| ImportError::BadFile)?;
        if data["format"] == "passtuck" {
            return passtuck::import(data, password, now);
        }
        json::import(&data)
    };
    let found = if bytes.starts_with(b"PK\x03\x04") {
        let (name, bytes) = zip::entry(bytes)?;
        read(&name, &bytes)?
    } else {
        read(name, bytes)?
    };
    if found.items.is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(found)
}

impl ImportedItem {
    pub fn ready(&self) -> Ready {
        let mut meta = Meta { kind: self.kind.clone(), name: self.name.chars().take(200).collect(), ..Meta::default() };
        let mut secret = Secret::default();
        for f in template(&self.kind) {
            let Some(value) = self.fields.get(f.key).filter(|v| !v.trim().is_empty()) else { continue };
            let side = if f.secret { &mut secret.fields } else { &mut meta.fields };
            side.insert(f.key.into(), value.clone());
        }
        let keys = template(&self.kind).into_iter().filter(|f| secret.fields.contains_key(f.key)).map(|f| f.key.to_string());
        meta.secret_keys = Some(keys.collect());
        meta.has_notes = Some(!self.notes.trim().is_empty());
        meta.tags = self.tags.iter().take(20).cloned().collect();
        if let Some(password) = secret.fields.get("password") {
            meta.strength.insert("password".into(), strength::rate(password).into());
        }
        if let Some(number) = secret.fields.get("cardNumber").filter(|_| self.kind == "card") {
            let digits: String = number.chars().filter(char::is_ascii_digit).collect();
            if digits.len() >= 4 {
                meta.card = Some(Card { brand: detect_brand(&digits).into(), last4: digits[digits.len() - 4..].into() });
            }
        }
        if !self.passkeys.is_empty() {
            let pick =
                |keys: &[&str]| self.passkeys.iter().map(|p| keys.iter().map(|k| (k.to_string(), p[*k].clone())).collect()).collect();
            meta.passkeys = pick(&["id", "rpId", "userName", "displayName", "createdAt"]);
            secret.passkeys = pick(&["id", "userHandle", "privateKey"]);
            meta.passkey_tag = Some(random::hex(8));
        }
        secret.notes = self.notes.clone();
        Ready { id: random::uuid(), meta, secret, rotated: false, base: None }
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn passkeys(value: &Value, now: &str) -> Vec<Value> {
    let ok = |v: &Value, max: usize| v.as_str().filter(|t| t.encode_utf16().count() <= max).map(String::from);
    let read = |p: &Value| {
        let id = ok(&p["id"], 1400).filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))?;
        let created = ok(&p["createdAt"], 40).filter(|t| t.len() >= 10 && t.is_ascii() && t[..4].bytes().all(|b| b.is_ascii_digit()));
        Some(json!({
            "id": id,
            "rpId": ok(&p["rpId"], 253).filter(|t| !t.is_empty())?,
            "userName": ok(&p["userName"], 200).unwrap_or_default(),
            "displayName": ok(&p["displayName"], 200).unwrap_or_default(),
            "createdAt": created.unwrap_or_else(|| now.into()),
            "userHandle": ok(&p["userHandle"], 100)?,
            "privateKey": ok(&p["privateKey"], 1000).filter(|t| !t.is_empty())?,
        }))
    };
    list(value).iter().take(20).filter_map(read).collect()
}
