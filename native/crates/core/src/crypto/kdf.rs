use super::aead::{decrypt, to_key, Key};
use super::encoding::b64;
use super::error::{Error, Result};
use super::secret_key::{secret_key_bytes, SECRET_KEY_BYTES};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

pub const MIN_MEMORY: u32 = 19 * 1024;

pub const MIN_ITERATIONS: u32 = 2;

pub const MAX_MEMORY: u32 = 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kdf {
    pub alg: String,
    #[serde(rename = "memoryKiB")]
    pub memory_ki_b: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for Kdf {
    fn default() -> Self {
        Self { alg: "argon2id".into(), memory_ki_b: 64 * 1024, iterations: 3, parallelism: 1 }
    }
}

pub struct Login {
    pub enc_key: Key,
    pub auth_hash: String,
}

pub fn hkdf(ikm: &[u8], salt: &[u8], info: &str, out: &mut [u8]) {
    Hkdf::<Sha256>::new(Some(salt), ikm).expand(info.as_bytes(), out).expect("valid length");
}

pub fn derive_login(password: &str, salt: &str, kdf: &Kdf, secret_key: Option<&str>) -> Result<Login> {
    if kdf.alg != "argon2id"
        || kdf.memory_ki_b < MIN_MEMORY
        || kdf.memory_ki_b > MAX_MEMORY
        || kdf.iterations < MIN_ITERATIONS
        || kdf.parallelism < 1
    {
        return Err(Error::WeakKdf);
    }
    let mut material = Zeroizing::new(vec![0u8; 32]);
    let normalized = Zeroizing::new(password.nfkc().collect::<String>());
    let params = Params::new(kdf.memory_ki_b, kdf.iterations, kdf.parallelism, Some(32)).map_err(|_| Error::WeakKdf)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(normalized.as_bytes(), &b64(salt)?, &mut material)
        .map_err(|_| Error::Format)?;
    let version = match secret_key {
        Some(text) => {
            let mut bytes = Zeroizing::new(Vec::with_capacity(32 + SECRET_KEY_BYTES));
            bytes.extend_from_slice(&material);
            bytes.extend_from_slice(&secret_key_bytes(text).ok_or(Error::BadSecretKey)?);
            material = bytes;
            "v2"
        }
        None => "v1",
    };
    let mut enc_key = Key::default();
    let mut auth = Zeroizing::new([0u8; 32]);
    hkdf(&material, &[0; 32], &format!("vault/enc/{version}"), enc_key.as_mut());
    hkdf(&material, &[0; 32], &format!("vault/auth/{version}"), auth.as_mut());
    Ok(Login { enc_key, auth_hash: STANDARD.encode(&auth[..]) })
}

pub fn unlock_user_key(enc_key: &Key, protected: &str) -> Result<Key> {
    to_key(&decrypt(enc_key, protected, "user/key/v1")?)
}
