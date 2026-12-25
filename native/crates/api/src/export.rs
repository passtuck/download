use crate::client::Session;
use crate::error::{Failure, Result};
use passtuck_core::crypto::{self, Key};
use passtuck_core::vault::{to_csv, Export, ExportItem, Meta, Secret};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use zeroize::Zeroizing;

pub enum Format {
    Sealed(Zeroizing<String>),
    Json,
    Csv,
}

pub struct ExportFolder {
    pub path: String,
    pub key: Key,
}

pub struct ExportRequest {
    pub team_id: String,
    pub team: String,
    pub folders: HashMap<String, ExportFolder>,
    pub favorites: HashSet<String>,
    pub format: Format,
    pub now: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    pub id: String,
    pub project_id: String,
    pub meta: String,
    pub secret: String,
    pub rotate_after: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Deserialize)]
pub(crate) struct Dump {
    pub items: Vec<Row>,
}

impl Session {
    pub fn export(&self, password: &str, r: ExportRequest) -> Result<(usize, Zeroizing<String>)> {
        self.verify(password)?;
        let rows = self.dump(&r.team_id, "export")?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(folder) = r.folders.get(&row.project_id) else { continue };
            let meta: Meta = crypto::decrypt_json(&folder.key, &row.meta, &format!("item-meta|{}", row.id))?;
            let secret: Secret = crypto::decrypt_json(&folder.key, &row.secret, &format!("item-secret|{}", row.id))?;
            let favorite = r.favorites.contains(&row.id);
            items.push(ExportItem::new(&meta, &secret, &folder.path, favorite, row.created_at, row.updated_at));
        }
        let count = items.len();
        if let Format::Csv = r.format {
            return Ok((count, to_csv(&items)));
        }
        let data = Export { format: "passtuck", version: 1, exported_at: r.now, team: r.team, items };
        let text = match r.format {
            Format::Sealed(password) => {
                let plain = Zeroizing::new(serde_json::to_vec(&data).map_err(|_| Failure::Network)?);
                serde_json::to_string_pretty(&crypto::seal_export(&plain, &password)?)
            }
            _ => serde_json::to_string_pretty(&data),
        };
        Ok((count, Zeroizing::new(text.map_err(|_| Failure::Network)?)))
    }
}
