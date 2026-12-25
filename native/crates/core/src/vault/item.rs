use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use zeroize::Zeroize;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Card {
    pub brand: String,
    pub last4: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Meta {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub fields: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_keys: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_notes: Option<bool>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub strength: HashMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passkeys: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passkey_tag: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Secret {
    #[serde(default)]
    pub fields: HashMap<String, String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passkeys: Vec<Value>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.fields.values_mut().for_each(Zeroize::zeroize);
        self.notes.zeroize();
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Waiting {
    pub id: String,
    pub kind: String,
    pub by: Option<String>,
    pub mine: bool,
}

pub fn passkey_label(passkey: &Value) -> String {
    let text = |k: &str| passkey[k].as_str().filter(|v| !v.is_empty());
    let label: Vec<_> = [text("rpId"), text("userName").or_else(|| text("displayName"))].into_iter().flatten().collect();
    label.join(" · ")
}

pub struct Item {
    pub id: String,
    pub meta: Meta,
    pub created_at: String,
    pub updated_at: String,
    pub rotate: bool,
    pub pending: Option<Waiting>,
}

pub fn site(meta: &Meta) -> Option<String> {
    let raw = ["url", "domain", "host"].iter().find_map(|k| meta.fields.get(*k).filter(|v| !v.is_empty()))?;
    let full = if raw.contains("://") { raw.clone() } else { format!("https://{raw}") };
    url::Url::parse(&full).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(Into::into)
}

pub fn icon_domain(meta: &Meta) -> Option<String> {
    if meta.kind == "card" {
        return None;
    }
    let url = url::Url::parse(&site(meta)?).ok()?;
    let host = url.host_str()?.trim_end_matches('.').to_lowercase();
    let named = host.contains('.') && !host.starts_with('[') && !host.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    named.then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_web_links() {
        let meta = |url: &str| Meta { fields: HashMap::from([("url".into(), url.into())]), ..Meta::default() };
        assert_eq!(site(&meta("example.com")).unwrap(), "https://example.com/");
        assert!(site(&meta("file:///c:/windows")).is_none());
        assert!(site(&meta("javascript://x")).is_none());
        assert_eq!(icon_domain(&meta("https://user:secret@Mail.Example.com.:8443/path?q=1")).unwrap(), "mail.example.com");
        for local in ["localhost", "192.168.0.1", "http://[::1]/", "nas", ""] {
            assert!(icon_domain(&meta(local)).is_none(), "{local}");
        }
        assert!(icon_domain(&Meta { kind: "card".into(), ..meta("bank.com") }).is_none());
    }
}
