mod aead;
mod device;
mod encoding;
mod error;
mod export;
mod kdf;
mod password;
mod recovery;
mod seal;
mod secret_key;
#[cfg(test)]
mod tests;

pub use aead::{decrypt, decrypt_json, encrypt, encrypt_json, new_key, Key};
pub use device::{seal_user_key, unseal_user_key};
pub use error::{Error, Result};
pub use export::{open_export, seal_export, SealedExport};
pub use kdf::{derive_login, unlock_user_key, Kdf, Login};
pub use password::{change_password, PasswordChange};
pub use recovery::{create_recovery, open_recovery, recovery_auth, RecoveryKit};
pub use seal::{
    new_request_key, open_submission, unlock_private_key, unseal, unwrap_shared_key, wrap_key_for, wrap_shared_key, PrivateKey, PublicKey,
};
pub use secret_key::{new_secret_key, normalize_secret_key, secret_key_id, unwrap_secret_key, wrap_secret_key};
