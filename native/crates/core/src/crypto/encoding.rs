use super::error::{Error, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

pub fn b64(text: &str) -> Result<Vec<u8>> {
    STANDARD.decode(text).map_err(|_| Error::Format)
}
