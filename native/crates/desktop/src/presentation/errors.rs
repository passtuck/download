use crate::i18n::{find, t, tf};
use passtuck_api::Failure;
use passtuck_core::crypto;

pub fn text(failure: &Failure) -> String {
    match failure {
        Failure::Network => t("err.network_error"),
        Failure::NeedSecretKey | Failure::SecretKeyOff => String::new(),
        Failure::WrongSecretKey => t("sk.mismatch"),
        Failure::Crypto(crypto::Error::BadSecretKey) => t("sk.badFormat"),
        Failure::Storage => t("err.storage"),
        Failure::Crypto(_) => t("err.decrypt"),
        Failure::Code(status, code) => {
            find(&format!("err.{code}")).map_or_else(|| tf("err.generic", &[("status", &status.to_string())]), Into::into)
        }
    }
}
