use crate::client::{agent, read, server, Link, Session};
use crate::error::{Failure, Result};
use crate::keys::{KeyStore, Keys, Slot};
use passtuck_core::crypto;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnlockMethod {
    None,
    Pin,
    Totp,
    #[default]
    Password,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    user_id: String,
    method: UnlockMethod,
    device_id: String,
    sealed: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    secret: Option<Zeroizing<String>>,
}

#[derive(Deserialize)]
struct Device {
    id: String,
    secret: Zeroizing<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    secret: Zeroizing<String>,
    token: Zeroizing<String>,
    user_id: String,
    protected_private_key: String,
    locale: Option<String>,
}

fn is_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn load(store: &dyn KeyStore, email: &str) -> Option<Record> {
    let text = store.read(Slot::Unlock, email)?;
    serde_json::from_str::<Record>(&text).ok().filter(|r| is_id(&r.device_id) && r.method != UnlockMethod::Password)
}

pub fn is_pin(text: &str) -> bool {
    (4..=8).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

pub fn unlock_method(store: &dyn KeyStore, email: &str) -> UnlockMethod {
    load(store, email).map(|r| r.method).unwrap_or_default()
}

pub fn forget(store: &dyn KeyStore, email: &str) -> bool {
    [Slot::Unlock, Slot::Pending, Slot::Current, Slot::Copy].into_iter().all(|slot| store.write(slot, email, None))
}

pub fn unlock(email: &str, entered: &str, store: Arc<dyn KeyStore>) -> Result<Session> {
    let gone = || Failure::Code(404, "unlock_revoked".into());
    let record = load(&*store, email).ok_or_else(gone)?;
    let body = match record.method {
        UnlockMethod::None => json!({ "secret": record.secret.as_ref().map(|s| s.as_str()) }),
        UnlockMethod::Pin => json!({ "pin": entered }),
        UnlockMethod::Totp => json!({ "code": entered }),
        UnlockMethod::Password => return Err(gone()),
    };
    let (agent, base) = (agent(), server());
    let reply = read::<Reply>(agent.post(format!("{base}/api/unlock-devices/{}/unlock", record.device_id)).send_json(body));
    if matches!(&reply, Err(Failure::Code(_, code)) if code == "unlock_revoked") {
        store.write(Slot::Unlock, email, None);
    }
    let reply = reply?;
    let opened = crypto::unseal_user_key(&reply.secret, &record.user_id, &record.sealed)
        .and_then(|key| Ok((crypto::unlock_private_key(&key, &reply.protected_private_key)?, key)));
    let mut session = match opened {
        Ok((private, user_key)) if reply.user_id == record.user_id => Session {
            agent,
            base,
            token: reply.token,
            user_id: reply.user_id,
            private,
            user_key,
            keys: Keys::stored(email.into(), store),
            protected_private: reply.protected_private_key,
            link: Link::default(),
            locale: reply.locale,
            theme: None,
            photo: None,
        },
        _ => {
            store.write(Slot::Unlock, email, None);
            return Err(crypto::Error::Decrypt.into());
        }
    };
    session.load_profile();
    Ok(session)
}

impl Session {
    pub fn unlock_method(&self) -> UnlockMethod {
        self.unlock_record().map(|r| r.method).unwrap_or_default()
    }

    fn unlock_record(&self) -> Option<Record> {
        load(self.keys.store(), self.keys.email()).filter(|r| r.user_id == self.user_id)
    }

    pub(crate) fn unlock_device(&self) -> Option<String> {
        self.unlock_record().map(|r| r.device_id)
    }

    pub(crate) fn forget_unlock(&self) -> bool {
        self.keys.store().write(Slot::Unlock, self.keys.email(), None)
    }

    fn drop_device(&self, id: &str) {
        let _ = self.send("DELETE", &format!("/api/unlock-devices/{id}"), json!({}));
    }

    pub fn require_password(&self) -> Result<()> {
        let old = self.unlock_device();
        if !self.forget_unlock() {
            return Err(Failure::Storage);
        }
        if let Some(id) = old {
            self.drop_device(&id);
        }
        Ok(())
    }

    pub fn set_unlock(&self, method: UnlockMethod, pin: &str, password: &str) -> Result<()> {
        let mut body = json!({ "method": method });
        match method {
            UnlockMethod::Password => return self.require_password(),
            UnlockMethod::Pin if !is_pin(pin) => return Err(Failure::Code(400, "invalid_pin".into())),
            UnlockMethod::Pin => body["pin"] = json!(pin),
            UnlockMethod::None | UnlockMethod::Totp => {}
        }
        let user_key = self.verify(password)?.user_key;
        let reply: Value = self.send("POST", "/api/unlock-devices", body)?;
        let device: Device = serde_json::from_value(reply).map_err(|_| Failure::Network)?;
        if !is_id(&device.id) {
            return Err(Failure::Network);
        }
        let old = self.unlock_device();
        let record = Record {
            user_id: self.user_id.clone(),
            method,
            sealed: crypto::seal_user_key(&device.secret, &self.user_id, &user_key)?,
            secret: (method == UnlockMethod::None).then(|| device.secret.clone()),
            device_id: device.id,
        };
        let text = Zeroizing::new(serde_json::to_string(&record).map_err(|_| Failure::Storage)?);
        if !self.keys.store().write(Slot::Unlock, self.keys.email(), Some(&text)) {
            self.drop_device(&record.device_id);
            return Err(Failure::Storage);
        }
        if let Some(id) = old {
            self.drop_device(&id);
        }
        Ok(())
    }
}
