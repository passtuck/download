use super::aead::{close, decrypt, to_key, Key};
use super::encoding::b64;
use super::error::{Error, Result};
use super::kdf::hkdf;
use zeroize::Zeroizing;

const AAD: &str = "device/unlock/v1";

fn device_key(secret: &str, user_id: &str) -> Result<Key> {
    let secret = Zeroizing::new(b64(secret)?);
    if secret.len() != 32 {
        return Err(Error::Format);
    }
    let mut key = Key::default();
    hkdf(&secret, b"passtuck/unlock", user_id, key.as_mut());
    Ok(key)
}

pub fn seal_user_key(secret: &str, user_id: &str, user_key: &Key) -> Result<String> {
    Ok(format!("v1.{}", close(&*device_key(secret, user_id)?, user_key.as_ref(), AAD)?))
}

pub fn unseal_user_key(secret: &str, user_id: &str, sealed: &str) -> Result<Key> {
    to_key(&decrypt(&*device_key(secret, user_id)?, sealed, AAD)?)
}
