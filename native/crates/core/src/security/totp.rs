use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

pub struct Totp {
    key: Zeroizing<Vec<u8>>,
    digits: u32,
    period: u64,
    algorithm: Algorithm,
}

enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

fn base32(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let (mut bits, mut value) = (0, 0u32);
    let mut out = Zeroizing::new(Vec::new());
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '=' && *c != '-') {
        let digit = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u32 - 'A' as u32,
            c @ '2'..='7' => c as u32 - '2' as u32 + 26,
            _ => return None,
        };
        value = (value << 5) | digit;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((value >> bits) as u8);
            value &= (1 << bits) - 1;
        }
    }
    Some(out)
}

impl Totp {
    pub fn parse(input: &str) -> Option<Self> {
        let text = input.trim();
        if !text.to_ascii_lowercase().starts_with("otpauth://") {
            let key = base32(text).filter(|k| k.len() >= 10)?;
            return Some(Self { key, digits: 6, period: 30, algorithm: Algorithm::Sha1 });
        }
        let url = url::Url::parse(text).ok().filter(|u| u.host_str().is_some_and(|h| h.eq_ignore_ascii_case("totp")))?;
        let get = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
        let key = base32(&get("secret")?).filter(|k| !k.is_empty())?;
        let digits = get("digits").map_or(Some(6), |v| v.parse().ok()).filter(|d| (6..=8).contains(d))?;
        let period = get("period").map_or(Some(30), |v| v.parse().ok()).filter(|p| *p > 0)?;
        let algorithm = match get("algorithm").unwrap_or_default().to_ascii_uppercase().as_str() {
            "SHA256" => Algorithm::Sha256,
            "SHA512" => Algorithm::Sha512,
            _ => Algorithm::Sha1,
        };
        Some(Self { key, digits, period, algorithm })
    }

    pub fn code_at(&self, seconds: u64) -> String {
        let counter = (seconds / self.period).to_be_bytes();
        macro_rules! mac {
            ($hash:ty) => {{
                let mut mac = Hmac::<$hash>::new_from_slice(&self.key).expect("any key length");
                mac.update(&counter);
                mac.finalize().into_bytes().to_vec()
            }};
        }
        let mac = match self.algorithm {
            Algorithm::Sha1 => mac!(Sha1),
            Algorithm::Sha256 => mac!(Sha256),
            Algorithm::Sha512 => mac!(Sha512),
        };
        let at = usize::from(mac[mac.len() - 1] & 15);
        let number = u32::from_be_bytes([mac[at] & 0x7f, mac[at + 1], mac[at + 2], mac[at + 3]]);
        format!("{:0width$}", number % 10u32.pow(self.digits), width = self.digits as usize)
    }

    pub fn now(&self) -> (String, i32) {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        (self.code_at(seconds), (self.period - seconds % self.period) as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_rfc_6238_vectors() {
        let keys = [
            ("SHA1", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", "94287082", "07081804"),
            ("SHA256", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA", "46119246", "68084774"),
        ];
        for (hash, key, first, second) in keys {
            let totp = Totp::parse(&format!("otpauth://totp/x?secret={key}&digits=8&algorithm={hash}")).unwrap();
            assert_eq!(totp.code_at(59), first);
            assert_eq!(totp.code_at(1111111109), second);
        }
    }

    #[test]
    fn rejects_broken_keys() {
        assert!(Totp::parse("").is_none());
        assert!(Totp::parse("short").is_none());
        assert!(Totp::parse("not a key 1890").is_none());
        assert!(Totp::parse("otpauth://hotp/x?secret=GEZDGNBVGY3TQOJQ").is_none());
        assert!(Totp::parse("jbsw y3dp-ehpk 3pxp jbsw y3dp").is_some());
    }
}
