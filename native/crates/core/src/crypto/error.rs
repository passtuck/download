#[derive(Debug, PartialEq)]
pub enum Error {
    Format,
    Decrypt,
    WeakKdf,
    BadSecretKey,
}

pub type Result<T> = std::result::Result<T, Error>;
