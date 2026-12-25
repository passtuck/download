use crate::client::Session;
use crate::error::Result;
use crate::vault::Named;
use passtuck_core::crypto::{self, Key};
use passtuck_core::vault::{Meta, Trash, Trashed, Vault};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashedFolder {
    id: String,
    data: String,
    deleted_at: String,
    deleted_by: Option<String>,
    #[serde(default)]
    item_count: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashedItem {
    id: String,
    project_id: String,
    meta: String,
    deleted_at: String,
    deleted_by: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashReply {
    retention_days: i32,
    folders: Vec<TrashedFolder>,
    items: Vec<TrashedItem>,
}

pub struct TrashKeys {
    pub org: String,
    org_key: Key,
    folders: HashMap<String, (String, Key)>,
}

impl TrashKeys {
    pub fn of(vault: &Vault) -> Self {
        let folders = vault.folders.iter().filter_map(|f| Some((f.id.clone(), (f.name.clone(), f.key.clone()?)))).collect();
        Self { org: vault.org.id.clone(), org_key: vault.org_key.clone(), folders }
    }
}

impl Session {
    pub fn trash(&self, vault: &TrashKeys) -> Result<Trash> {
        let reply: TrashReply = self.get(&format!("/api/orgs/{}/trash", vault.org))?;
        let folders = reply.folders.into_iter().map(|f| {
            let name = crypto::decrypt_json::<Named>(&vault.org_key, &f.data, &format!("project|{}", f.id))
                .map_or_else(|_| "—".into(), |n| n.name);
            Trashed { id: f.id, name, meta: None, place: String::new(), count: f.item_count, at: f.deleted_at, by: f.deleted_by }
        });
        let items = reply.items.into_iter().filter_map(|i| {
            let (place, key) = vault.folders.get(&i.project_id)?;
            let meta: Meta = crypto::decrypt_json(key, &i.meta, &format!("item-meta|{}", i.id)).ok()?;
            Some(Trashed {
                id: i.id,
                name: meta.name.clone(),
                meta: Some(meta),
                place: place.clone(),
                count: 0,
                at: i.deleted_at,
                by: i.deleted_by,
            })
        });
        let mut entries: Vec<_> = folders.chain(items).collect();
        entries.sort_by(|a, b| b.at.cmp(&a.at));
        Ok(Trash { days: reply.retention_days, entries })
    }
}
