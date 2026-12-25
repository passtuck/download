use super::aead::{close, decrypt};
use super::error::Result;
use super::kdf::{derive_login, Kdf};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

const AAD: &str = "export/v1";

#[derive(Deserialize, Serialize)]
pub struct SealedExport {
    pub format: String,
    pub version: u32,
    pub encrypted: bool,
    pub kdf: Kdf,
    pub salt: String,
    pub data: String,
}

pub fn seal_export(plain: &[u8], password: &str) -> Result<SealedExport> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let (salt, kdf) = (STANDARD.encode(salt), Kdf::default());
    let login = derive_login(password, &salt, &kdf, None)?;
    let data = format!("v1.{}", close(&login.enc_key, plain, AAD)?);
    Ok(SealedExport { format: "passtuck".into(), version: 1, encrypted: true, kdf, salt, data })
}

pub fn open_export(file: &SealedExport, password: &str) -> Result<Zeroizing<Vec<u8>>> {
    decrypt(&derive_login(password, &file.salt, &file.kdf, None)?.enc_key, &file.data, AAD)
}
