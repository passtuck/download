use super::aead::{close, Key};
use super::error::{Error, Result};
use super::kdf::{derive_login, unlock_user_key, Kdf};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordChange {
    pub auth_hash: String,
    pub new_auth_hash: String,
    pub salt: String,
    pub kdf: Kdf,
    pub protected_key: String,
}

pub fn change_password(auth_hash: String, user_key: &Key, next: &str, secret_key: Option<&str>) -> Result<PasswordChange> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let (salt, kdf) = (STANDARD.encode(salt), Kdf::default());
    let login = derive_login(next, &salt, &kdf, secret_key)?;
    let protected_key = format!("v1.{}", close(&login.enc_key, &user_key[..], "user/key/v1")?);
    let check = derive_login(next, &salt, &kdf, secret_key)?;
    if check.auth_hash != login.auth_hash || unlock_user_key(&check.enc_key, &protected_key)? != *user_key {
        return Err(Error::Format);
    }
    Ok(PasswordChange { auth_hash, new_auth_hash: login.auth_hash, salt, kdf, protected_key })
}
