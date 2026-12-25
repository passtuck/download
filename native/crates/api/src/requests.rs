use crate::client::{page, Session};
use crate::error::{Failure, Result};
use crate::team::part;
use passtuck_core::crypto::{self, Key};
use passtuck_core::security::random;
use passtuck_core::vault::{Ready, Submission};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use zeroize::Zeroizing;

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub id: String,
    pub templates: Vec<String>,
    pub status: String,
    pub created_at: String,
    pub created_by: Option<String>,
    pub submission: Option<String>,
    pub protected_private_key: String,
    pub expired: bool,
}

pub struct NewRequest {
    pub templates: Vec<String>,
    pub message: String,
    pub hours: i32,
}

impl Session {
    pub fn requests(&self, folder: &str) -> Result<Vec<Request>> {
        self.get(&format!("/api/projects/{}/requests", part(folder)))
    }

    pub fn create_request(&self, folder: &str, key: &Key, new: &NewRequest) -> Result<Zeroizing<String>> {
        let id = random::uuid();
        let (public, protected) = crypto::new_request_key(key, &id)?;
        let body = json!({
            "id": id,
            "message": new.message,
            "templates": new.templates,
            "publicKey": public,
            "protectedPrivateKey": protected,
            "expiresInHours": new.hours,
        });
        let reply = self.send("POST", &format!("/api/projects/{}/requests", part(folder)), body)?;
        let token = reply["token"].as_str().ok_or(Failure::Network)?;
        Ok(Zeroizing::new(page(&format!("/request/{id}#{token}"))))
    }

    pub fn import_request(&self, folder: &str, key: &Key, id: &str, items: &[Ready], sent: &mut HashSet<String>) -> Result<bool> {
        let there: HashSet<String> = self.items(folder, key)?.into_iter().map(|i| i.id).collect();
        let mut pending = false;
        for item in items {
            if !there.contains(&item.id) && !sent.contains(&item.id) {
                pending |= self.save(folder, key, item, true)?;
                sent.insert(item.id.clone());
            }
        }
        self.close_request(id, "imported")?;
        Ok(pending)
    }

    pub fn close_request(&self, id: &str, status: &str) -> Result<()> {
        self.send("POST", &format!("/api/requests/{}/close", part(id)), json!({ "status": status })).map(drop)
    }
}

impl Request {
    pub fn open(&self, key: &Key, label: impl Fn(&str) -> String) -> Result<Submission> {
        let sealed = self.submission.as_deref().ok_or(crypto::Error::Format)?;
        let filled = crypto::open_submission(key, &self.id, &self.protected_private_key, sealed)?;
        let mut found = Submission::read(&filled, label).ok_or(Failure::Crypto(crypto::Error::Format))?;
        found.items.iter_mut().enumerate().for_each(|(n, item)| item.id = random::stable_uuid(sealed, n));
        Ok(found)
    }
}
