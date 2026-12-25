use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use sha2::{Digest, Sha256};

pub fn below(max: usize) -> usize {
    let max = max as u64;
    let limit = (1u64 << 32) / max * max;
    loop {
        let n = u64::from(OsRng.next_u32());
        if n < limit {
            return (n % max) as usize;
        }
    }
}

pub fn hex(bytes: usize) -> String {
    let mut out = vec![0u8; bytes];
    OsRng.fill_bytes(&mut out);
    out.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn uuid() -> String {
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    written(b)
}

pub fn stable_uuid(seed: &str, n: usize) -> String {
    let digest = Sha256::new().chain_update(n.to_be_bytes()).chain_update(seed).finalize();
    written(digest[..16].try_into().expect("16 bytes"))
}

fn written(mut b: [u8; 16]) -> String {
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_entries_the_same_way_as_the_web_app() {
        assert_eq!(stable_uuid("sealed", 0), "e5097b51-472f-403f-b6e6-87adca6e35fb");
        assert_eq!(stable_uuid("sealed", 1), "94f2187a-a209-4137-96b1-ecd32ca1896b");
    }
}
