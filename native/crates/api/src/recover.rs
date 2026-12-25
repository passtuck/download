use crate::client::{agent, read, server};
use crate::error::{Failure, Result};
use crate::keys::{matching, KeyStore, Slot};
use passtuck_core::crypto::{self, Key};
use serde::Deserialize;
use serde_json::{json, Value};
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    recovery_key: String,
    secret_key_id: Option<String>,
    protected_secret_key: Option<String>,
}

pub struct Recovery {
    email: String,
    auth: String,
    user_key: Key,
    secret_key_id: Option<String>,
    protected_secret_key: Option<String>,
    unsure: Option<String>,
}

fn find(email: &str, auth: &str) -> Result<Found> {
    let body = json!({ "email": email, "recoveryAuth": auth });
    read(agent().post(format!("{}/api/auth/recover/start", server())).send_json(body))
}

pub fn recover(email: &str, code: &str) -> Result<Recovery> {
    let email = email.trim().to_lowercase();
    let auth = crypto::recovery_auth(code)?;
    let found = find(&email, &auth)?;
    let user_key = crypto::open_recovery(code, &found.recovery_key)?;
    Ok(Recovery {
        email,
        auth,
        user_key,
        secret_key_id: found.secret_key_id,
        protected_secret_key: found.protected_secret_key,
        unsure: None,
    })
}

impl Recovery {
    pub fn email(&self) -> &str {
        &self.email
    }

    fn secret_key(&self, store: &dyn KeyStore, without_key: bool) -> Result<Option<Zeroizing<String>>> {
        let saved = store.read(Slot::Current, &self.email);
        let lost = saved.is_some();
        if let Some(id) = &self.secret_key_id {
            let sent = self.protected_secret_key.as_ref().and_then(|w| crypto::unwrap_secret_key(&self.user_key, w).ok());
            let known = sent.into_iter().chain(saved).chain(store.read(Slot::Pending, &self.email));
            if let Some(key) = matching(id, known) {
                return Ok(Some(key));
            }
        }
        match (self.secret_key_id.is_some() || lost) && !without_key {
            true => Err(Failure::SecretKeyOff),
            false => Ok(None),
        }
    }

    fn settle(&mut self) -> Result<()> {
        let Some(auth) = &self.unsure else { return Ok(()) };
        match find(&self.email, auth) {
            Ok(found) => {
                self.auth.clone_from(auth);
                self.secret_key_id = found.secret_key_id;
                self.protected_secret_key = found.protected_secret_key;
            }
            Err(Failure::Code(401, _)) => {}
            Err(e) => return Err(e),
        }
        self.unsure = None;
        Ok(())
    }

    pub fn finish(&mut self, password: &str, store: &dyn KeyStore, without_key: bool) -> Result<Zeroizing<String>> {
        self.settle()?;
        let key = self.secret_key(store, without_key)?;
        if key.is_some() && !store.write(Slot::Current, &self.email, key.as_ref().map(|k| k.as_str())) {
            return Err(Failure::Storage);
        }
        let next = crypto::change_password(String::new(), &self.user_key, password, key.as_ref().map(|k| k.as_str()))?;
        let kit = crypto::create_recovery(&self.user_key)?;
        let mut body = json!({
            "email": self.email,
            "recoveryAuth": self.auth,
            "salt": next.salt,
            "kdf": next.kdf,
            "authHash": next.new_auth_hash,
            "protectedKey": next.protected_key,
            "newRecoveryAuth": kit.auth,
            "newRecoveryKey": kit.key,
        });
        if key.is_some() {
            body["secretKeyId"] = json!(self.secret_key_id);
        }
        match read::<Value>(agent().post(format!("{}/api/auth/recover/complete", server())).send_json(body)) {
            Ok(_) => {}
            Err(e) => {
                if matches!(e, Failure::Network | Failure::Code(500.., _)) {
                    self.unsure = Some(kit.auth);
                }
                return Err(e);
            }
        }
        store.write(Slot::Current, &self.email, key.as_ref().map(|k| k.as_str()));
        store.write(Slot::Pending, &self.email, None);
        store.write(Slot::Unlock, &self.email, None);
        store.write(Slot::Copy, &self.email, None);
        Ok(kit.code)
    }
}
