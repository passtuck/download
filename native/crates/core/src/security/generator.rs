use super::random::below;
use zeroize::Zeroizing;

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";

const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

const DIGITS: &str = "0123456789";

const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/~";

pub fn password(length: usize, wanted: [bool; 4]) -> Option<Zeroizing<String>> {
    let sets: Vec<&str> = [LOWER, UPPER, DIGITS, SYMBOLS].into_iter().zip(wanted).filter(|(_, on)| *on).map(|(s, _)| s).collect();
    if sets.is_empty() {
        return None;
    }
    let all = sets.concat().into_bytes();
    let mut out: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(length.max(4)));
    out.extend(sets.iter().map(|s| s.as_bytes()[below(s.len())]));
    while out.len() < length.max(4) {
        out.push(all[below(all.len())]);
    }
    for i in (1..out.len()).rev() {
        out.swap(i, below(i + 1));
    }
    Some(Zeroizing::new(String::from_utf8_lossy(&out).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::super::random::uuid;
    use super::*;

    #[test]
    fn uses_every_chosen_set_and_nothing_else() {
        for _ in 0..200 {
            let p = password(8, [true, false, true, true]).unwrap();
            assert_eq!(p.len(), 8);
            assert!([LOWER, DIGITS, SYMBOLS].iter().all(|s| p.chars().any(|c| s.contains(c))));
            assert!(!p.chars().any(|c| UPPER.contains(c)));
        }
        assert!(password(20, [false; 4]).is_none());
        assert_ne!(*password(20, [true; 4]).unwrap(), *password(20, [true; 4]).unwrap());
    }

    #[test]
    fn makes_version_4_ids() {
        let id = uuid();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]));
    }
}
