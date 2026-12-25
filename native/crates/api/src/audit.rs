use crate::client::Session;
use crate::error::{Failure, Result};
use crate::export::{Dump, Row};
use passtuck_core::crypto::{self, Key};
use passtuck_core::security::audit::{Entry, PREFIX};
use passtuck_core::vault::{template, Kind, Meta, Secret};
use serde_json::json;
use std::collections::HashMap;
use zeroize::Zeroizing;

const MAX_RANGE: u64 = 4 * 1024 * 1024;

pub struct Dumped {
    pub id: String,
    pub entry: Entry,
}

impl Session {
    pub(crate) fn dump(&self, team: &str, purpose: &str) -> Result<Vec<Row>> {
        let reply = self.send("POST", &format!("/api/orgs/{team}/vault-dump"), json!({ "purpose": purpose }))?;
        serde_json::from_value::<Dump>(reply).map(|d| d.items).map_err(|_| Failure::Network)
    }

    pub fn passwords(&self, team: &str, keys: &HashMap<String, Key>, age: impl Fn(&str) -> i64) -> Result<Vec<Dumped>> {
        let open = |row: Row| {
            let key = keys.get(&row.project_id)?;
            let meta: Meta = crypto::decrypt_json(key, &row.meta, &format!("item-meta|{}", row.id)).ok()?;
            let secret: Secret = crypto::decrypt_json(key, &row.secret, &format!("item-secret|{}", row.id)).ok()?;
            let fields = template::template(&meta.kind);
            let passwords = fields.iter().filter(|f| f.kind == Kind::Password).filter_map(|f| secret.fields.get(f.key));
            let entry = Entry {
                passwords: passwords.filter(|p| !p.is_empty()).map(|p| Zeroizing::new(p.clone())).collect(),
                rotate: row.rotate_after.is_some(),
                age_days: age(&row.updated_at),
            };
            Some(Dumped { id: row.id, entry })
        };
        Ok(self.dump(team, "audit")?.into_iter().filter_map(open).collect())
    }

    pub fn rotation_ok(&self, item: &str) -> Result<()> {
        self.send("POST", &format!("/api/items/{item}/rotation-ok"), json!({})).map(|_| ())
    }
}

impl Session {
    pub fn breaches(&self, prefix: &str) -> Result<String> {
        if prefix.len() != PREFIX || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Failure::Network);
        }
        let url = format!("{}/api/breach/{prefix}", self.base);
        let mut reply =
            self.agent.get(url).header("authorization", format!("Bearer {}", *self.token)).call().map_err(|_| Failure::Network)?;
        match reply.status().as_u16() {
            200 => reply.body_mut().with_config().limit(MAX_RANGE).read_to_string().map_err(|_| Failure::Network),
            status => Err(Failure::Code(status, "breach_unavailable".into())),
        }
    }
}
