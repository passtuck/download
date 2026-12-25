use crate::client::Session;
use crate::error::{Failure, Result};
use crate::keys::matching;
use crate::unlock::UnlockMethod;
use passtuck_core::crypto::{self, Kdf, Key};
use serde::Deserialize;
use serde_json::{json, Value};
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Current {
    salt: String,
    kdf: Kdf,
    secret_key_id: Option<String>,
    protected_secret_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Checked {
    protected_key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub kind: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: String,
    pub last_seen_at: String,
    pub current: bool,
    pub label: Option<String>,
}

pub(crate) struct Verified {
    pub auth_hash: String,
    pub user_key: Key,
    pub secret_key: Option<Zeroizing<String>>,
    secret_key_id: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Protection {
    pub two_factor_enabled: bool,
    pub totp_policy: String,
    pub backup_codes_left: i32,
    pub recovery_created_at: Option<String>,
    pub secret_key: bool,
    pub secret_key_offered: bool,
}

#[derive(Deserialize)]
pub struct TotpSetup {
    pub otpauth: String,
    pub secret: String,
}

fn codes(reply: &Value, name: &str) -> Vec<String> {
    let list = reply[name].as_array().into_iter().flatten();
    list.filter_map(|c| c.as_str().map(String::from)).collect()
}

impl Session {
    pub fn protection(&self) -> Result<Protection> {
        self.get("/api/me")
    }

    pub fn save_totp_policy(&self, policy: &str) -> Result<()> {
        self.send("PUT", "/api/me/totp-policy", json!({ "policy": policy })).map(|_| ())
    }

    pub fn start_totp(&self) -> Result<TotpSetup> {
        let reply = self.send("POST", "/api/2fa/setup", json!({}))?;
        serde_json::from_value(reply).map_err(|_| Failure::Network)
    }

    pub fn enable_totp(&self, code: &str) -> Result<Vec<String>> {
        Ok(codes(&self.send("POST", "/api/2fa/enable", json!({ "code": code }))?, "backupCodes"))
    }

    pub fn disable_totp(&self, password: &str, code: &str) -> Result<()> {
        let auth_hash = self.verify(password)?.auth_hash;
        self.send("POST", "/api/2fa/disable", json!({ "authHash": auth_hash, "code": code }))?;
        if self.unlock_method() == UnlockMethod::Totp {
            self.forget_unlock();
        }
        Ok(())
    }

    pub fn new_backup_codes(&self, password: &str) -> Result<Vec<String>> {
        let auth_hash = self.verify(password)?.auth_hash;
        Ok(codes(&self.send("POST", "/api/2fa/backup-codes", json!({ "authHash": auth_hash }))?, "codes"))
    }

    pub fn new_recovery_key(&self, password: &str) -> Result<Zeroizing<String>> {
        let now = self.verify(password)?;
        let kit = crypto::create_recovery(&now.user_key)?;
        self.send("PUT", "/api/me/recovery", json!({ "authHash": now.auth_hash, "recoveryAuth": kit.auth, "recoveryKey": kit.key }))?;
        Ok(kit.code)
    }

    pub fn save_locale(&self, locale: &str) {
        let _ = self.send("PUT", "/api/me/locale", json!({ "locale": locale }));
    }

    pub fn save_theme(&self, theme: &str) {
        let _ = self.send("PUT", "/api/me/theme", json!({ "theme": theme }));
    }

    fn current_secret_key(&self, now: &Current) -> Result<Option<Zeroizing<String>>> {
        let known = self.keys.current();
        let Some(id) = &now.secret_key_id else {
            return if known.is_some() { Err(Failure::Code(409, "secret_key_changed".into())) } else { Ok(None) };
        };
        let sent = || now.protected_secret_key.as_ref().and_then(|w| crypto::unwrap_secret_key(&self.user_key, w).ok());
        if let Some(key) = matching(id, known.clone()) {
            return Ok(Some(key));
        }
        let key = matching(id, self.keys.pending().into_iter().chain(sent()));
        let key = key.ok_or_else(|| Failure::Code(409, "secret_key_missing".into()))?;
        self.keys.keep(Some(key.clone()));
        Ok(Some(key))
    }

    pub(crate) fn verify(&self, password: &str) -> Result<Verified> {
        let now: Current = self.get("/api/me/credentials")?;
        let secret_key = self.current_secret_key(&now)?;
        let login = crypto::derive_login(password, &now.salt, &now.kdf, secret_key.as_ref().map(|k| k.as_str()))?;
        let checked = self.send("POST", "/api/me/credentials", json!({ "authHash": login.auth_hash }))?;
        let checked: Checked = serde_json::from_value(checked).map_err(|_| Failure::Network)?;
        let user_key = crypto::unlock_user_key(&login.enc_key, &checked.protected_key)?;
        Ok(Verified { auth_hash: login.auth_hash, user_key, secret_key, secret_key_id: now.secret_key_id })
    }

    pub fn change_password(&self, password: &str, next: &str) -> Result<()> {
        let now = self.verify(password)?;
        let change = crypto::change_password(now.auth_hash, &now.user_key, next, now.secret_key.as_ref().map(|k| k.as_str()))?;
        let mut body = serde_json::to_value(change).map_err(|_| Failure::Network)?;
        if let Some(id) = now.secret_key_id {
            body["secretKeyId"] = json!(id);
        }
        self.send("POST", "/api/auth/password", body)?;
        self.forget_unlock();
        self.forget_copy();
        Ok(())
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        self.get("/api/sessions")
    }

    pub fn end_device(&self, id: &str) -> Result<()> {
        self.send("DELETE", &format!("/api/sessions/{id}"), json!({})).map(|_| ())
    }

    pub fn label_device(&self, id: &str, label: &str) -> Result<()> {
        self.send("PUT", &format!("/api/sessions/{id}/label"), json!({ "label": label })).map(drop)
    }

    pub fn end_other_devices(&self) -> Result<i32> {
        let reply = self.send(
            "POST",
            "/api/sessions/revoke-others",
            self.unlock_device().map_or_else(|| json!({}), |id| json!({ "keepDevice": id })),
        )?;
        Ok(reply["count"].as_i64().unwrap_or_default() as i32)
    }
}
