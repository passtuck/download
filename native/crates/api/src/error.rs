use passtuck_core::crypto;

#[derive(Debug)]
pub enum Failure {
    Network,
    Code(u16, String),
    Crypto(crypto::Error),
    NeedSecretKey,
    WrongSecretKey,
    SecretKeyOff,
    Storage,
}

impl Failure {
    pub fn unreachable(&self) -> bool {
        match self {
            Self::Network => true,
            Self::Code(502..=504, code) => code == "error",
            _ => false,
        }
    }
}

impl From<crypto::Error> for Failure {
    fn from(e: crypto::Error) -> Self {
        Self::Crypto(e)
    }
}

pub type Result<T> = std::result::Result<T, Failure>;
