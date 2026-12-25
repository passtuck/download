use crate::client::Session;
use crate::error::Result;
use passtuck_core::crypto::{self, Key};
use passtuck_core::vault::Vault;
use serde_json::{json, Value};

pub struct Change {
    pub method: &'static str,
    pub path: String,
    pub body: Value,
}

fn change(vault: &Vault, path: String, method: &'static str, aad: &str, name: &str) -> Result<Change> {
    Ok(Change { method, path, body: json!({ "data": vault.seal_name(aad, name)? }) })
}

pub fn new_group(vault: &Vault, id: &str, name: &str) -> Result<Change> {
    let mut change = change(vault, format!("/api/orgs/{}/clients", vault.org.id), "POST", &format!("client|{id}"), name)?;
    change.body["id"] = json!(id);
    Ok(change)
}

pub fn rename_group(vault: &Vault, id: &str, name: &str) -> Result<Change> {
    change(vault, format!("/api/clients/{id}"), "PUT", &format!("client|{id}"), name)
}

pub fn new_folder(vault: &Vault, session: &Session, id: &str, name: &str, group: Option<&str>) -> Result<(Change, Key)> {
    let mut change = change(vault, format!("/api/orgs/{}/projects", vault.org.id), "POST", &format!("project|{id}"), name)?;
    let key = crypto::new_key();
    let wrapped = crypto::wrap_shared_key(&session.private, &key, &format!("project-key|{id}|{}", session.user_id))?;
    change.body["id"] = json!(id);
    change.body["clientId"] = json!(group);
    change.body["keys"] = json!([{ "userId": session.user_id, "wrappedKey": wrapped }]);
    Ok((change, key))
}

pub fn edit_folder(vault: &Vault, id: &str, name: &str, group: Option<&str>) -> Result<Change> {
    let mut change = change(vault, format!("/api/projects/{id}"), "PUT", &format!("project|{id}"), name)?;
    change.body["clientId"] = json!(group);
    Ok(change)
}

pub fn labelled(vault: &Vault, path: String, name: &str) -> Result<Change> {
    Ok(Change { method: "DELETE", path, body: json!({ "label": vault.seal_label(name)? }) })
}

impl Session {
    pub fn apply(&self, change: Change) -> Result<bool> {
        let reply = self.send(change.method, &change.path, change.body)?;
        Ok(reply["pending"].as_bool().unwrap_or(false))
    }
}
