use super::card::detect_brand;
use super::item::{passkey_label, Card, Meta, Secret};
use super::search::natural;
use super::template::{template, Kind};
use crate::security::totp::Totp;
use crate::security::{random, strength};
use std::collections::{BTreeMap, HashMap, HashSet};
use zeroize::Zeroize;

#[derive(Debug, PartialEq)]
pub struct BadTotp;

pub struct Editor {
    pub id: String,
    pub folder: String,
    pub is_new: bool,
    pub kind: String,
    pub name: String,
    pub notes: String,
    pub values: HashMap<String, String>,
    pub tags: Vec<String>,
    pub shown: HashSet<String>,
    pub generator: Option<String>,
    pub saving: bool,
    pub error: String,
    pub dropped: HashSet<String>,
    meta: Meta,
    secret: Secret,
}

impl Drop for Editor {
    fn drop(&mut self) {
        self.values.values_mut().for_each(Zeroize::zeroize);
        self.notes.zeroize();
    }
}

pub struct Ready {
    pub id: String,
    pub meta: Meta,
    pub secret: Secret,
    pub rotated: bool,
    pub base: Option<String>,
}

pub fn clean_tag(raw: &str) -> String {
    let words: Vec<&str> = raw.trim_start_matches('#').split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().take(30).collect::<String>().trim().into()
}

fn passkey_id(value: &serde_json::Value) -> &str {
    value["id"].as_str().unwrap_or_default()
}

impl Editor {
    pub fn create(folder: &str) -> Self {
        let mut editor = Self::open(folder, random::uuid(), Meta { kind: "login".into(), ..Meta::default() }, Secret::default());
        editor.is_new = true;
        editor.shown.insert("password".into());
        editor
    }

    pub fn open(folder: &str, id: String, meta: Meta, secret: Secret) -> Self {
        let mut values = meta.fields.clone();
        values.extend(secret.fields.clone());
        Self {
            id,
            folder: folder.into(),
            is_new: false,
            kind: meta.kind.clone(),
            name: meta.name.clone(),
            notes: secret.notes.clone(),
            values,
            tags: meta.tags.clone(),
            shown: HashSet::new(),
            generator: None,
            saving: false,
            error: String::new(),
            dropped: HashSet::new(),
            meta,
            secret,
        }
    }

    pub fn value(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }

    pub fn put(&mut self, key: &str, value: String) {
        if let Some(mut old) = self.values.insert(key.into(), value) {
            old.zeroize();
        }
    }

    pub fn add_tag(&mut self, raw: &str) -> bool {
        let tag = clean_tag(raw);
        let known = self.tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase());
        let fits = !tag.is_empty() && !known && self.tags.len() < 20;
        if fits {
            self.tags.push(tag);
        }
        fits
    }

    pub fn suggest<'a>(&self, known: impl Iterator<Item = &'a String>, typed: &str) -> Vec<String> {
        let typed = clean_tag(typed).to_lowercase();
        let used = |tag: &str| self.tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase());
        let mut found: Vec<String> = known.filter(|t| t.to_lowercase().contains(&typed) && !used(t)).cloned().collect();
        found.sort_by(|a, b| natural(a, b));
        found.dedup();
        found.truncate(6);
        found
    }

    pub fn passkeys(&self) -> Vec<(String, String)> {
        let kept = self.meta.passkeys.iter().filter(|p| !self.dropped.contains(passkey_id(p)));
        kept.map(|p| (passkey_id(p).to_string(), passkey_label(p))).collect()
    }

    pub fn ready(&self, unnamed: &str) -> Result<Ready, BadTotp> {
        let totp = self.value("totp");
        if !totp.is_empty() && Totp::parse(totp).is_none() {
            return Err(BadTotp);
        }
        let mut meta = Meta { kind: self.kind.clone(), tags: self.tags.clone(), extra: self.meta.extra.clone(), ..Meta::default() };
        let mut secret = Secret::default();
        secret.notes = self.notes.clone();
        secret.extra = self.secret.extra.clone();
        let mut keys = Vec::new();
        for f in template(&self.kind) {
            let value = self.value(f.key);
            if value.trim().is_empty() {
                continue;
            }
            if f.secret {
                keys.push(f.key.to_string());
                secret.fields.insert(f.key.into(), value.into());
            } else {
                meta.fields.insert(f.key.into(), value.into());
            }
            if f.kind == Kind::Password {
                meta.strength.insert(f.key.into(), strength::rate(value).into());
            }
        }
        meta.secret_keys = Some(keys);
        meta.has_notes = Some(!self.notes.trim().is_empty());
        let first = ["url", "domain", "host"].iter().find_map(|k| meta.fields.get(*k).cloned());
        meta.name = Some(self.name.trim().to_string()).filter(|n| !n.is_empty()).or(first).unwrap_or_else(|| unnamed.into());
        if self.kind == "card" {
            let digits: String = self.value("cardNumber").chars().filter(char::is_ascii_digit).collect();
            if digits.len() >= 4 {
                meta.card = Some(Card { brand: detect_brand(&digits).into(), last4: digits[digits.len() - 4..].into() });
            }
        }
        secret.passkeys = self.secret.passkeys.iter().filter(|p| !self.dropped.contains(passkey_id(p))).cloned().collect();
        if !secret.passkeys.is_empty() {
            meta.passkeys = self.meta.passkeys.iter().filter(|p| !self.dropped.contains(passkey_id(p))).cloned().collect();
            meta.passkey_tag = if self.dropped.is_empty() { self.meta.passkey_tag.clone() } else { Some(random::hex(8)) };
        }
        let sorted = |m: &HashMap<String, String>| {
            m.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect::<BTreeMap<_, _>>()
        };
        let rotated = !self.is_new && sorted(&secret.fields) != sorted(&self.secret.fields);
        Ok(Ready { id: self.id.clone(), meta, secret, rotated, base: self.meta.passkey_tag.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn existing() -> Editor {
        let meta = json!({ "type": "login", "name": "GitHub", "fields": { "url": "https://github.com", "username": "octo" }, "secretKeys": ["password"], "hasNotes": true, "strength": { "password": "good" },
            "passkeys": [{ "id": "a", "rpId": "github.com", "userName": "octo", "createdAt": 5 }, { "id": "b", "rpId": "x.com" }], "passkeyTag": "00ff", "future": { "x": 1 } });
        let secret = json!({ "fields": { "password": "k9#Vq!27xLmZpR4t" }, "notes": "hello", "passkeys": [{ "id": "a", "privateKey": "A" }, { "id": "b", "privateKey": "B" }], "later": 7 });
        Editor::open("p1", "i1".into(), serde_json::from_value(meta).unwrap(), serde_json::from_value(secret).unwrap())
    }

    #[test]
    fn suggests_known_tags_that_are_not_used_yet() {
        let mut editor = existing();
        editor.add_tag("Work");
        let known: Vec<String> = ["work", "network", "Home", "home2", "Home"].map(String::from).into();
        assert_eq!(editor.suggest(known.iter(), "#WO"), ["network"]);
        assert_eq!(editor.suggest(known.iter(), ""), ["Home", "home2", "network"]);
        assert!(editor.suggest(known.iter(), "zzz").is_empty());
    }

    #[test]
    fn saving_without_changes_keeps_everything() {
        let e = existing();
        let r = e.ready("Login").unwrap();
        assert!(!r.rotated);
        assert_eq!(r.base.as_deref(), Some("00ff"));
        let meta: Value = serde_json::to_value(&r.meta).unwrap();
        assert_eq!(meta["future"]["x"], 1);
        assert_eq!(meta["passkeyTag"], "00ff");
        assert_eq!(meta["passkeys"][0]["createdAt"], 5);
        assert_eq!(meta["secretKeys"], json!(["password"]));
        assert_eq!(meta["type"], "login");
        assert!(meta.get("card").is_none() && meta.get("tags").is_none());
        let secret: Value = serde_json::to_value(&r.secret).unwrap();
        assert_eq!(
            secret,
            json!({ "fields": { "password": "k9#Vq!27xLmZpR4t" }, "notes": "hello", "passkeys": [{ "id": "a", "privateKey": "A" }, { "id": "b", "privateKey": "B" }], "later": 7 })
        );
    }

    #[test]
    fn dropping_a_passkey_changes_the_tag() {
        let mut e = existing();
        e.dropped.insert("a".into());
        let r = e.ready("Login").unwrap();
        assert_eq!((r.meta.passkeys.len(), r.secret.passkeys.len()), (1, 1));
        assert_eq!(r.meta.passkey_tag.as_ref().map(String::len), Some(16));
        e.dropped.insert("b".into());
        let r = e.ready("Login").unwrap();
        assert!(r.meta.passkey_tag.is_none() && r.meta.passkeys.is_empty());
    }

    #[test]
    fn notices_changed_secrets_and_bad_codes() {
        let mut e = existing();
        e.put("username", "other".into());
        assert!(!e.ready("Login").unwrap().rotated);
        e.put("password", "123".into());
        let r = e.ready("Login").unwrap();
        assert!(r.rotated);
        assert_eq!(r.meta.strength["password"], "weak");
        e.put("totp", "nope".into());
        assert!(e.ready("Login").is_err());
    }

    #[test]
    fn names_new_entries_and_cards() {
        let mut e = Editor::create("p1");
        assert_eq!(e.ready("Login").unwrap().meta.name, "Login");
        e.put("url", "https://a.b".into());
        assert_eq!(e.ready("Login").unwrap().meta.name, "https://a.b");
        e.kind = "card".into();
        e.put("cardNumber", "4111 1111 1111 1111".into());
        let r = e.ready("Login").unwrap();
        let card = r.meta.card.as_ref().unwrap();
        assert_eq!((card.brand.as_str(), card.last4.as_str()), ("visa", "1111"));
        assert!(!r.meta.fields.contains_key("url"));
    }

    #[test]
    fn cleans_tags_without_eating_letters() {
        assert_eq!(clean_tag("##sites, passwords "), "sites passwords");
        let mut e = existing();
        assert!(e.add_tag("Work") && !e.add_tag("work") && !e.add_tag(" , "));
    }
}
