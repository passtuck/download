use crate::client::Session;
use crate::error::Result;
use crate::team::part;
use passtuck_core::crypto::{decrypt_json, Key};
use passtuck_core::vault::{Meta, Review, Vault};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Added {
    id: String,
    meta: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Payload {
    meta: Option<String>,
    secret: Option<String>,
    to_project_id: Option<String>,
    items: Vec<Added>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    kind: String,
    project_id: String,
    item_id: Option<String>,
    #[serde(default)]
    payload: Payload,
    status: String,
    comment: Option<String>,
    created_at: String,
    decided_at: Option<String>,
    base_updated_at: Option<String>,
    author: Option<String>,
    decided_by: Option<String>,
    current_meta: Option<String>,
    current_updated_at: Option<String>,
    current_project_id: Option<String>,
    mine: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    can_approve: bool,
    changes: Vec<Row>,
}

pub struct ReviewKeys {
    pub org: String,
    folders: HashMap<String, Key>,
}

impl ReviewKeys {
    pub fn of(vault: &Vault) -> Self {
        let folders = vault.folders.iter().filter_map(|f| Some((f.id.clone(), f.key.clone()?))).collect();
        Self { org: vault.org.id.clone(), folders }
    }

    fn meta(&self, folder: &str, item: &str, sealed: Option<&String>) -> Option<Meta> {
        decrypt_json(self.folders.get(folder)?, sealed?, &format!("item-meta|{item}")).ok()
    }

    fn open(&self, r: Row) -> Review {
        let here = r.current_project_id.clone().unwrap_or_else(|| r.project_id.clone());
        let target = r.payload.to_project_id.as_ref().filter(|_| r.kind == "item.move").unwrap_or(&r.project_id);
        let item = r.item_id.as_deref();
        let secret = item.filter(|_| r.kind != "item.move").and_then(|id| {
            let sealed = r.payload.secret.as_ref()?;
            decrypt_json(self.folders.get(target)?, sealed, &format!("item-secret|{id}")).ok()
        });
        let later = |a: &str, b: &str| matches!((time(a), time(b)), (Some(a), Some(b)) if a > b);
        Review {
            before: item.and_then(|id| self.meta(&here, id, r.current_meta.as_ref())),
            after: item.and_then(|id| self.meta(target, id, r.payload.meta.as_ref())),
            secret,
            names: r.payload.items.iter().filter_map(|i| Some(self.meta(&r.project_id, &i.id, Some(&i.meta))?.name)).collect(),
            count: r.payload.items.len(),
            stale: r.current_updated_at.as_deref().zip(r.base_updated_at.as_deref()).is_some_and(|(now, base)| later(now, base)),
            id: r.id,
            kind: r.kind,
            to: r.payload.to_project_id,
            folder: r.project_id,
            item: r.item_id,
            here: r.current_project_id,
            status: r.status,
            comment: r.comment,
            created_at: r.created_at,
            decided_at: r.decided_at,
            decided_by: r.decided_by,
            author: r.author,
            mine: r.mine,
        }
    }
}

fn time(value: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(value).ok()
}

impl Session {
    pub fn reviews(&self, keys: &ReviewKeys) -> Result<(bool, Vec<Review>)> {
        let reply: Reply = self.get(&format!("/api/orgs/{}/changes", part(&keys.org)))?;
        Ok((reply.can_approve, reply.changes.into_iter().map(|r| keys.open(r)).collect()))
    }

    pub fn approve(&self, id: &str) -> Result<()> {
        self.send("POST", &format!("/api/changes/{}/approve", part(id)), json!({})).map(drop)
    }

    pub fn reject(&self, id: &str, comment: &str) -> Result<()> {
        let body = if comment.is_empty() { json!({}) } else { json!({ "comment": comment }) };
        self.send("POST", &format!("/api/changes/{}/reject", part(id)), body).map(drop)
    }

    pub fn withdraw(&self, id: &str) -> Result<()> {
        self.send("DELETE", &format!("/api/changes/{}", part(id)), json!({})).map(drop)
    }
}
