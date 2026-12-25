use crate::client::Session;
use crate::error::{Failure, Result};
use passtuck_core::crypto;
use serde_json::{json, Value};
use zeroize::Zeroizing;

pub struct PreparedKey {
    pub key: Zeroizing<String>,
    body: Value,
}

impl Session {
    fn key_change(&self, password: &str, key: Option<&str>) -> Result<Value> {
        let now = self.verify(password)?;
        let change = crypto::change_password(now.auth_hash, &now.user_key, password, key)?;
        let mut body = serde_json::to_value(change).map_err(|_| Failure::Network)?;
        body["secretKeyId"] = json!(key.and_then(crypto::secret_key_id));
        body["protectedSecretKey"] = match key {
            Some(key) => json!(crypto::wrap_secret_key(&now.user_key, key)?),
            None => Value::Null,
        };
        Ok(body)
    }

    fn applied(&self, body: &Value) -> Option<bool> {
        let now: Value = self.get("/api/me/credentials").ok()?;
        Some(now["salt"] == body["salt"] && now["secretKeyId"] == body["secretKeyId"])
    }

    fn replace_known(&self, body: &Value) {
        match serde_json::from_value(body.clone()) {
            Ok(known) => self.update_copy(known),
            Err(_) => self.forget_copy(),
        }
    }

    pub fn prepare_secret_key(&self, password: &str) -> Result<PreparedKey> {
        let key = crypto::new_secret_key();
        let body = self.key_change(password, Some(&key))?;
        Ok(PreparedKey { key, body })
    }

    pub fn enable_secret_key(&self, prepared: &PreparedKey) -> Result<()> {
        self.keys.expect(Some(&prepared.key));
        if let Err(e) = self.send("PUT", "/api/me/secret-key", prepared.body.clone()) {
            match self.applied(&prepared.body) {
                Some(true) => {}
                Some(false) => {
                    self.keys.expect(None);
                    return Err(e);
                }
                None => return Err(e),
            }
        }
        self.keys.keep(Some(prepared.key.clone()));
        self.replace_known(&prepared.body);
        Ok(())
    }

    pub fn disable_secret_key(&self, password: &str) -> Result<()> {
        let body = self.key_change(password, None)?;
        if let Err(e) = self.send("PUT", "/api/me/secret-key", body.clone()) {
            if self.applied(&body) != Some(true) {
                return Err(e);
            }
        }
        self.keys.keep(None);
        self.replace_known(&body);
        Ok(())
    }

    pub fn reveal_secret_key(&self, password: &str) -> Result<Zeroizing<String>> {
        self.verify(password)?.secret_key.ok_or_else(|| Failure::Code(409, "secret_key_changed".into()))
    }

    pub fn secret_key_link(&self, key: &str) -> Zeroizing<String> {
        let part = |text: &str| url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>();
        Zeroizing::new(format!("{}/login#sk={}&e={}", self.base, part(key), part(self.keys.email())))
    }
}
