use super::aead::{close, decrypt, open, to_key, Key};
use super::encoding::b64;
use super::error::{Error, Result};
use super::kdf::hkdf;
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ml_kem::array::Array;
use ml_kem::kem::{Decapsulate, Encapsulate};
use ml_kem::{EncodedSizeUser, KemCore, MlKem768};
use p256::elliptic_curve::{sec1::ToSec1Point, Generate};
use p256::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey};
use zeroize::{Zeroize, Zeroizing};

const HYBRID: [u8; 3] = [0x50, 0x51, 0x01];

const SEED: usize = 64;

type PqKey = <MlKem768 as KemCore>::DecapsulationKey;

type PqPublic = <MlKem768 as KemCore>::EncapsulationKey;

pub struct PublicKey {
    ec: p256::PublicKey,
    pq: Option<Box<PqPublic>>,
}

impl PublicKey {
    pub fn parse(text: &str) -> Result<Self> {
        let parts: Vec<&str> = text.split('.').collect();
        let (spki, pq) = match parts[..] {
            ["h1", spki, pq] => (spki, Some(pq)),
            [spki] => (spki, None),
            _ => return Err(Error::Format),
        };
        let ec = p256::PublicKey::from_public_key_der(&b64(spki)?).map_err(|_| Error::Format)?;
        let pq = pq
            .map(|pq| {
                let bytes = b64(pq)?;
                let encoded = Array::try_from(&bytes[..]).map_err(|_| Error::Format)?;
                Ok(Box::new(PqPublic::from_bytes(&encoded)))
            })
            .transpose()?;
        Ok(Self { ec, pq })
    }
}

pub struct PrivateKey {
    pub(super) ec: p256::SecretKey,
    pub(super) pq: Option<Box<PqKey>>,
}

impl PrivateKey {
    fn from_blob(blob: &[u8]) -> Result<Self> {
        let (pkcs8, seed) = if blob.starts_with(&HYBRID) {
            let len = usize::from(u16::from_be_bytes([*blob.get(3).ok_or(Error::Format)?, *blob.get(4).ok_or(Error::Format)?]));
            let pkcs8 = blob.get(5..5 + len).ok_or(Error::Format)?;
            (pkcs8, Some(blob.get(5 + len..).filter(|s| s.len() == SEED).ok_or(Error::Format)?))
        } else {
            (blob, None)
        };
        let ec = p256::SecretKey::from_pkcs8_der(pkcs8).map_err(|_| Error::Format)?;
        Ok(Self { ec, pq: seed.map(|seed| Box::new(pq_pair(seed).0)) })
    }
}

fn pq_pair(seed: &[u8]) -> (PqKey, PqPublic) {
    let mut d = Array::try_from(&seed[..32]).expect("32 bytes");
    let mut z = Array::try_from(&seed[32..]).expect("32 bytes");
    let pair = MlKem768::generate_deterministic(&d, &z);
    d.zeroize();
    z.zeroize();
    pair
}

pub fn unlock_private_key(user_key: &Key, protected: &str) -> Result<PrivateKey> {
    PrivateKey::from_blob(&decrypt(user_key, protected, "user/private-key/v1")?)
}

pub fn new_request_key(folder: &Key, request: &str) -> Result<(String, String)> {
    let ec = p256::SecretKey::generate();
    let mut seed = Zeroizing::new([0u8; SEED]);
    OsRng.fill_bytes(seed.as_mut());
    let public = pq_pair(seed.as_slice()).1;
    let spki = ec.public_key().to_public_key_der().map_err(|_| Error::Format)?;
    let pkcs8 = ec.to_pkcs8_der().map_err(|_| Error::Format)?;
    let mut blob = Zeroizing::new(Vec::with_capacity(5 + pkcs8.as_bytes().len() + SEED));
    blob.extend_from_slice(&HYBRID);
    blob.extend_from_slice(&u16::try_from(pkcs8.as_bytes().len()).map_err(|_| Error::Format)?.to_be_bytes());
    blob.extend_from_slice(pkcs8.as_bytes());
    blob.extend_from_slice(seed.as_slice());
    let public = format!("h1.{}.{}", STANDARD.encode(spki.as_bytes()), STANDARD.encode(&public.as_bytes()[..]));
    Ok((public, format!("v1.{}", close(folder, &blob, &format!("request-key|{request}"))?)))
}

pub fn open_submission(folder: &Key, request: &str, protected: &str, sealed: &str) -> Result<Zeroizing<Vec<u8>>> {
    let key = PrivateKey::from_blob(&decrypt(folder, protected, &format!("request-key|{request}"))?)?;
    unseal(&key, sealed, &format!("request|{request}"))
}

pub fn unseal(private: &PrivateKey, sealed: &str, aad: &str) -> Result<Zeroizing<Vec<u8>>> {
    let parts: Vec<&str> = sealed.split('.').collect();
    let (eph, pq_ct, iv, data) = match parts[..] {
        ["s1", eph, iv, data] => (eph, None, iv, data),
        ["s2", eph, pq, iv, data] => (eph, Some(pq), iv, data),
        _ => return Err(Error::Format),
    };
    let mut salt = b64(eph)?;
    let public = p256::PublicKey::from_sec1_bytes(&salt).map_err(|_| Error::Format)?;
    let shared = p256::ecdh::diffie_hellman(private.ec.to_nonzero_scalar(), public.as_affine());
    let mut ikm = Zeroizing::new(Vec::with_capacity(64));
    ikm.extend_from_slice(shared.raw_secret_bytes());
    let version = if let Some(pq_ct) = pq_ct {
        let bytes = b64(pq_ct)?;
        let ct = Array::try_from(&bytes[..]).map_err(|_| Error::Format)?;
        let mut pq = private.pq.as_ref().ok_or(Error::Format)?.decapsulate(&ct).map_err(|_| Error::Decrypt)?;
        ikm.extend_from_slice(&pq);
        pq.zeroize();
        salt.extend_from_slice(&bytes);
        "v2"
    } else {
        "v1"
    };
    let mut key = Key::default();
    hkdf(&ikm, &salt, &format!("passtuck/seal/{version}|{aad}"), key.as_mut());
    open(&key, iv, data, aad)
}

pub fn wrap_shared_key(owner: &PrivateKey, key: &Key, aad: &str) -> Result<String> {
    let pq = owner.pq.as_ref().map(|pq| Box::new(pq.encapsulation_key().clone()));
    wrap_key_for(&PublicKey { ec: owner.ec.public_key(), pq }, key, aad)
}

pub fn wrap_key_for(person: &PublicKey, key: &Key, aad: &str) -> Result<String> {
    let ephemeral = p256::ecdh::EphemeralSecret::generate();
    let shared = ephemeral.diffie_hellman(&person.ec);
    let mut salt = ephemeral.public_key().to_sec1_point(false).as_bytes().to_vec();
    let mut ikm = Zeroizing::new(Vec::with_capacity(64));
    ikm.extend_from_slice(shared.raw_secret_bytes());
    let (mut head, mut version) = (format!("s1.{}", STANDARD.encode(&salt)), "v1");
    if let Some(pq) = &person.pq {
        let (ct, mut secret) = pq.encapsulate(&mut OsRng).map_err(|_| Error::Format)?;
        ikm.extend_from_slice(&secret);
        secret.zeroize();
        head = format!("s2.{}.{}", STANDARD.encode(&salt), STANDARD.encode(&ct[..]));
        salt.extend_from_slice(&ct);
        version = "v2";
    }
    let mut seal = Key::default();
    hkdf(&ikm, &salt, &format!("passtuck/seal/{version}|{aad}"), seal.as_mut());
    Ok(format!("{head}.{}", close(&seal, key.as_ref(), aad)?))
}

pub fn unwrap_shared_key(private: &PrivateKey, wrapped: &str, aad: &str) -> Result<Key> {
    to_key(&unseal(private, wrapped, aad)?)
}
