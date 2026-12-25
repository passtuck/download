use super::aead::{close, decrypt, to_key, Key};
use super::error::{Error, Result};
use super::kdf::hkdf;
use super::secret_key::{encode32, secret_key_bytes};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use zeroize::Zeroizing;

const AAD: &str = "user/key/recovery/v1";

pub struct RecoveryKit {
    pub code: Zeroizing<String>,
    pub auth: String,
    pub key: String,
}

fn derive(secret: &[u8]) -> (Key, String) {
    let (mut enc, mut auth) = (Key::default(), Key::default());
    hkdf(secret, &[0; 32], "vault/recovery/enc/v1", enc.as_mut());
    hkdf(secret, &[0; 32], "vault/recovery/auth/v1", auth.as_mut());
    (enc, STANDARD.encode(auth.as_slice()))
}

pub fn create_recovery(user_key: &Key) -> Result<RecoveryKit> {
    let mut secret = Zeroizing::new([0u8; 20]);
    OsRng.fill_bytes(secret.as_mut());
    let (enc, auth) = derive(secret.as_slice());
    let raw = Zeroizing::new(encode32(secret.as_slice()));
    let mut code = Zeroizing::new(String::with_capacity(40));
    for (n, c) in raw.chars().enumerate() {
        if n > 0 && n % 4 == 0 {
            code.push('-');
        }
        code.push(c);
    }
    let key = format!("v1.{}", close(&enc, &user_key[..], AAD)?);
    if open_recovery(&code, &key)? != *user_key {
        return Err(Error::Format);
    }
    Ok(RecoveryKit { code, auth, key })
}

fn secret(code: &str) -> Result<Zeroizing<Vec<u8>>> {
    secret_key_bytes(&format!("SK{code}")).ok_or(Error::Format)
}

pub fn recovery_auth(code: &str) -> Result<String> {
    Ok(derive(&secret(code)?).1)
}

pub fn open_recovery(code: &str, key: &str) -> Result<Key> {
    to_key(&decrypt(&derive(&secret(code)?).0, key, AAD)?)
}
