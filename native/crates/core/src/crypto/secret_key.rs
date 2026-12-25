use super::aead::{close, decrypt, Key};
use super::error::{Error, Result};
use super::kdf::hkdf;
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use zeroize::Zeroizing;

const ALPHABET: &[u8; 32] = b"ABCDEFGHJKMNPQRSTVWXYZ0123456789";

pub const SECRET_KEY_BYTES: usize = 20;

const AAD: &str = "user/secret-key/v1";

pub(super) fn encode32(bytes: &[u8]) -> String {
    let (mut bits, mut value, mut out) = (0u32, 0u32, String::new());
    for b in bytes {
        value = (value << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            out.push(ALPHABET[((value >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((value << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn decode32(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    if text.len() != (SECRET_KEY_BYTES * 8).div_ceil(5) {
        return None;
    }
    let (mut bits, mut value) = (0u32, 0u32);
    let mut out = Zeroizing::new(Vec::with_capacity(SECRET_KEY_BYTES));
    for c in text.bytes() {
        let c = match c {
            b'O' => b'0',
            b'I' | b'L' => b'1',
            b'U' => b'V',
            c => c,
        };
        value = (value << 5) | ALPHABET.iter().position(|a| *a == c)? as u32;
        bits += 5;
        if bits >= 8 {
            out.push((value >> (bits - 8)) as u8);
            bits -= 8;
        }
    }
    (out.len() == SECRET_KEY_BYTES).then_some(out)
}

pub fn secret_key_bytes(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let clean = Zeroizing::new(text.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>());
    clean.strip_prefix("SK").and_then(decode32).or_else(|| decode32(&clean))
}

fn format(bytes: &[u8]) -> Zeroizing<String> {
    let raw = Zeroizing::new(encode32(bytes));
    let mut text = Zeroizing::new(String::with_capacity(48));
    text.push_str("SK");
    for (n, c) in raw.chars().enumerate() {
        if n % 4 == 0 {
            text.push('-');
        }
        text.push(c);
    }
    text
}

pub fn new_secret_key() -> Zeroizing<String> {
    let mut bytes = Zeroizing::new([0u8; SECRET_KEY_BYTES]);
    OsRng.fill_bytes(bytes.as_mut());
    format(bytes.as_slice())
}

pub fn normalize_secret_key(text: &str) -> Option<Zeroizing<String>> {
    secret_key_bytes(text).map(|b| format(&b))
}

pub fn wrap_secret_key(user_key: &Key, text: &str) -> Result<String> {
    let wrapped = format!("v1.{}", close(user_key, &secret_key_bytes(text).ok_or(Error::BadSecretKey)?, AAD)?);
    if Some(unwrap_secret_key(user_key, &wrapped)?) != normalize_secret_key(text) {
        return Err(Error::Format);
    }
    Ok(wrapped)
}

pub fn unwrap_secret_key(user_key: &Key, wrapped: &str) -> Result<Zeroizing<String>> {
    let bytes = decrypt(user_key, wrapped, AAD)?;
    if bytes.len() != SECRET_KEY_BYTES {
        return Err(Error::BadSecretKey);
    }
    Ok(format(&bytes))
}

pub fn secret_key_id(text: &str) -> Option<String> {
    let mut id = [0u8; 4];
    hkdf(&secret_key_bytes(text)?, &[0; 32], "vault/secret-key/id/v1", &mut id);
    Some(encode32(&id)[..6].to_string())
}
