use super::encoding::b64;
use super::error::{Error, Result};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::{Aead, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub type Key = Zeroizing<[u8; 32]>;

pub fn new_key() -> Key {
    let mut key = Key::default();
    OsRng.fill_bytes(key.as_mut());
    key
}

pub fn to_key(bytes: &[u8]) -> Result<Key> {
    Ok(Zeroizing::new(bytes.try_into().map_err(|_| Error::Format)?))
}

pub fn open(key: &[u8; 32], iv: &str, data: &str, aad: &str) -> Result<Zeroizing<Vec<u8>>> {
    let iv: [u8; 12] = b64(iv)?.try_into().map_err(|_| Error::Format)?;
    Aes256Gcm::new(key.into())
        .decrypt(&Nonce::from(iv), Payload { msg: &b64(data)?, aad: aad.as_bytes() })
        .map(Zeroizing::new)
        .map_err(|_| Error::Decrypt)
}

pub fn close(key: &[u8; 32], plain: &[u8], aad: &str) -> Result<String> {
    let mut iv = [0u8; 12];
    OsRng.fill_bytes(&mut iv);
    let data =
        Aes256Gcm::new(key.into()).encrypt(&Nonce::from(iv), Payload { msg: plain, aad: aad.as_bytes() }).map_err(|_| Error::Format)?;
    Ok(format!("{}.{}", STANDARD.encode(iv), STANDARD.encode(data)))
}

pub fn decrypt(key: &[u8; 32], payload: &str, aad: &str) -> Result<Zeroizing<Vec<u8>>> {
    match payload.split('.').collect::<Vec<_>>()[..] {
        ["v1", iv, data] => open(key, iv, data, aad),
        _ => Err(Error::Format),
    }
}

pub fn decrypt_json<T: for<'a> Deserialize<'a>>(key: &[u8; 32], payload: &str, aad: &str) -> Result<T> {
    serde_json::from_slice(&decrypt(key, payload, aad)?).map_err(|_| Error::Format)
}

pub fn encrypt(key: &[u8; 32], plain: &[u8], aad: &str) -> Result<String> {
    Ok(format!("v1.{}", close(key, plain, aad)?))
}

pub fn encrypt_json<T: Serialize>(key: &[u8; 32], value: &T, aad: &str) -> Result<String> {
    encrypt(key, &Zeroizing::new(serde_json::to_vec(value).map_err(|_| Error::Format)?), aad)
}
