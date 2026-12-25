use crate::client::Session;
use crate::error::{Failure, Result};
use crate::offline::{Contents, ItemCopy};
use passtuck_core::crypto::{self, Key};
use passtuck_core::vault::{Item, Meta, Ready, Secret, Waiting};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemReply {
    id: String,
    meta: String,
    created_at: String,
    updated_at: String,
    rotate_after: Option<String>,
    pending: Option<Waiting>,
}

pub(crate) fn sealed(key: &Key, r: &Ready) -> Result<Value> {
    let mut body = json!({
        "meta": crypto::encrypt_json(key, &r.meta, &format!("item-meta|{}", r.id))?,
        "secret": crypto::encrypt_json(key, &r.secret, &format!("item-secret|{}", r.id))?,
        "hasTotp": r.secret.fields.contains_key("totp"),
    });
    if let Some(tag) = &r.meta.passkey_tag {
        body["passkeyTag"] = json!(tag);
    }
    Ok(body)
}

impl Session {
    pub fn items(&self, folder: &str, key: &Key) -> Result<Vec<Item>> {
        let saved = |c: &Contents| {
            let reply = |(id, i): (&String, &ItemCopy)| ItemReply {
                id: id.clone(),
                meta: i.meta.clone(),
                created_at: i.created_at.clone(),
                updated_at: i.updated_at.clone(),
                rotate_after: i.rotate_after.clone(),
                pending: None,
            };
            Some(c.list(folder)?.into_iter().map(reply).collect())
        };
        let (rows, _): (Vec<ItemReply>, _) = self.kept(|| self.get(&format!("/api/projects/{folder}/items")), saved)?;
        rows.into_iter()
            .map(|r| {
                let meta = crypto::decrypt_json(key, &r.meta, &format!("item-meta|{}", r.id))?;
                Ok(Item {
                    id: r.id,
                    meta,
                    created_at: r.created_at,
                    updated_at: r.updated_at,
                    rotate: r.rotate_after.is_some(),
                    pending: r.pending,
                })
            })
            .collect()
    }

    pub fn secret(&self, item: &str, key: &Key, action: &str, field: Option<&str>) -> Result<Secret> {
        #[derive(Deserialize)]
        struct Reply {
            secret: String,
        }
        let part = field.map(|f| format!("&field={f}")).unwrap_or_default();
        let (reply, saved) = self.kept(
            || self.get(&format!("/api/items/{item}/secret?action={action}{part}")),
            |c| Some(Reply { secret: c.items.get(item)?.secret.clone() }),
        )?;
        if saved {
            self.note(item, "reveal", Some(action), field);
        }
        Ok(crypto::decrypt_json(key, &reply.secret, &format!("item-secret|{item}"))?)
    }

    pub fn save(&self, folder: &str, key: &Key, r: &Ready, is_new: bool) -> Result<bool> {
        let mut body = sealed(key, r)?;
        let reply = if is_new {
            body["id"] = json!(r.id);
            self.send("POST", &format!("/api/projects/{folder}/items"), body)?
        } else {
            body["rotated"] = json!(r.rotated);
            if let Some(base) = &r.base {
                body["passkeyBase"] = json!(base);
            }
            self.send("PUT", &format!("/api/items/{}", r.id), body)?
        };
        Ok(reply["pending"].as_bool().unwrap_or(false))
    }

    pub fn move_item(&self, item: &str, meta: &Meta, from: &Key, folder: &str, to: &Key) -> Result<bool> {
        let secret = self.secret(item, from, "move", None)?;
        let body = json!({
            "projectId": folder,
            "meta": crypto::encrypt_json(to, meta, &format!("item-meta|{item}"))?,
            "secret": crypto::encrypt_json(to, &secret, &format!("item-secret|{item}"))?,
        });
        let reply = self.send("PUT", &format!("/api/items/{item}/move"), body)?;
        Ok(reply["pending"].as_bool().unwrap_or(false))
    }

    pub fn favorite(&self, item: &str, on: bool) -> Result<()> {
        self.send("PUT", &format!("/api/items/{item}/favorite"), json!({ "on": on })).map(drop)
    }

    pub fn delete(&self, item: &str, label: &str) -> Result<bool> {
        let reply = self.send("DELETE", &format!("/api/items/{item}"), json!({ "label": label }))?;
        Ok(reply["pending"].as_bool().unwrap_or(false))
    }

    pub fn event(&self, item: &str, action: &str, field: &str) {
        let sent = match self.offline() {
            true => Err(Failure::Network),
            false => self.send("POST", &format!("/api/items/{item}/events"), json!({ "action": action, "field": field })),
        };
        if sent.is_err_and(|e| e.unreachable()) {
            self.note(item, action, None, Some(field));
        }
    }
}
