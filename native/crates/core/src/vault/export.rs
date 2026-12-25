use super::item::{Meta, Secret};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use zeroize::{Zeroize, Zeroizing};

const HEAD: &str = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp";

const LOGIN: [&str; 4] = ["url", "username", "password", "totp"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub folder: String,
    pub fields: BTreeMap<String, String>,
    pub notes: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passkeys: Vec<Value>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub format: &'static str,
    pub version: u32,
    pub exported_at: String,
    pub team: String,
    pub items: Vec<ExportItem>,
}

impl Drop for ExportItem {
    fn drop(&mut self) {
        self.fields.values_mut().for_each(Zeroize::zeroize);
        self.notes.zeroize();
    }
}

fn passkeys(meta: &Meta, secret: &Secret) -> Vec<Value> {
    let join = |info: &Value| {
        let found = secret.passkeys.iter().find(|s| s["id"] == info["id"])?;
        let mut all: Map<String, Value> = info.as_object()?.clone();
        all.extend(found.as_object()?.clone());
        Some(Value::Object(all))
    };
    meta.passkeys.iter().filter_map(join).collect()
}

impl ExportItem {
    pub fn new(meta: &Meta, secret: &Secret, folder: &str, favorite: bool, created_at: String, updated_at: String) -> Self {
        Self {
            kind: meta.kind.clone(),
            name: meta.name.clone(),
            folder: folder.into(),
            fields: meta.fields.iter().chain(&secret.fields).map(|(k, v)| (k.clone(), v.clone())).collect(),
            notes: secret.notes.clone(),
            tags: meta.tags.clone(),
            passkeys: passkeys(meta, secret),
            favorite,
            created_at,
            updated_at,
        }
    }
}

fn cell(out: &mut String, value: &str) {
    if !value.contains(['"', ',', '\n', '\r']) {
        return out.push_str(value);
    }
    out.push('"');
    for c in value.chars() {
        if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
}

pub fn to_csv(items: &[ExportItem]) -> Zeroizing<String> {
    let mut out = Zeroizing::new(format!("\u{feff}{HEAD}\r\n"));
    for item in items {
        let field = |key: &str| item.fields.get(key).map_or("", String::as_str);
        let login = LOGIN.iter().any(|k| !field(k).is_empty());
        let rest = item.fields.iter().filter(|(k, v)| !LOGIN.contains(&k.as_str()) && !v.is_empty());
        let mut extra: Vec<String> = rest.map(|(k, v)| format!("{k}: {v}")).collect();
        if !item.tags.is_empty() {
            extra.push(format!("tags: {}", item.tags.join(", ")));
        }
        let extra = Zeroizing::new(extra.join("\n"));
        let row = [
            item.folder.as_str(),
            if item.favorite { "1" } else { "" },
            if login { "login" } else { "note" },
            &item.name,
            &item.notes,
            &extra,
            "0",
            field(LOGIN[0]),
            field(LOGIN[1]),
            field(LOGIN[2]),
            field(LOGIN[3]),
        ];
        for (n, value) in row.iter().enumerate() {
            if n > 0 {
                out.push(',');
            }
            cell(&mut out, value);
        }
        out.push_str("\r\n");
    }
    out
}

pub fn file_slug(team: &str) -> String {
    let mut out = String::new();
    for c in team.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let short: String = out.trim_matches('-').chars().take(40).collect();
    if short.is_empty() {
        "team".into()
    } else {
        short
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(fields: &[(&str, &str)], notes: &str) -> ExportItem {
        let mut secret = Secret::default();
        secret.notes = notes.into();
        let mut meta = Meta { name: "A, \"b\"".into(), tags: vec!["x".into(), "y".into()], ..Meta::default() };
        meta.fields = fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        ExportItem::new(&meta, &secret, "G / F", true, String::new(), String::new())
    }

    #[test]
    fn writes_the_same_table_as_the_web() {
        let text = to_csv(&[item(&[("url", "https://a.b"), ("password", "p,1"), ("pin", "42")], "one\ntwo"), item(&[], "")]);
        let rows = text.strip_prefix('\u{feff}').unwrap().strip_prefix(HEAD).unwrap();
        assert_eq!(
            rows,
            "\r\nG / F,1,login,\"A, \"\"b\"\"\",\"one\ntwo\",\"pin: 42\ntags: x, y\",0,https://a.b,,\"p,1\",\r\nG / F,1,note,\"A, \"\"b\"\"\",,\"tags: x, y\",0,,,,\r\n"
        );
    }

    #[test]
    fn names_the_file_after_the_team() {
        assert_eq!(file_slug("  Команда №1 / Dev "), "команда-1-dev");
        assert_eq!(file_slug("!!!"), "team");
    }
}
