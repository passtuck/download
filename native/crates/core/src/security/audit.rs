use super::strength;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use zeroize::Zeroizing;

const OLD_DAYS: i64 = 365;

pub const PREFIX: usize = 5;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Issues {
    pub breached: i64,
    pub weak: bool,
    pub reused: usize,
    pub rotate: bool,
    pub old: bool,
}

impl Issues {
    pub fn all(&self) -> [bool; 5] {
        [self.breached > 0, self.weak, self.reused > 0, self.rotate, self.old]
    }

    pub fn any(&self) -> bool {
        self.all().contains(&true)
    }

    pub fn rank(&self) -> usize {
        self.all().iter().position(|on| *on).unwrap_or(5)
    }
}

pub struct Entry {
    pub passwords: Vec<Zeroizing<String>>,
    pub rotate: bool,
    pub age_days: i64,
}

pub struct Audit {
    pub issues: Vec<Issues>,
    pub checked: usize,
    hashes: Vec<Vec<Zeroizing<String>>>,
}

pub fn fingerprint(password: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(40));
    for byte in Sha1::digest(password.as_bytes()) {
        let _ = write!(out, "{byte:02X}");
    }
    out
}

pub fn check(entries: &[Entry]) -> Audit {
    let mut usage: HashMap<&str, usize> = HashMap::new();
    for e in entries {
        let own: HashSet<&str> = e.passwords.iter().map(|p| p.as_str()).collect();
        own.into_iter().for_each(|p| *usage.entry(p).or_default() += 1);
    }
    let issues = entries.iter().map(|e| Issues {
        breached: 0,
        weak: e.passwords.iter().any(|p| strength::rate(p) == "weak"),
        reused: e.passwords.iter().map(|p| usage[p.as_str()] - 1).max().unwrap_or(0),
        rotate: e.rotate,
        old: !e.passwords.is_empty() && e.age_days >= OLD_DAYS,
    });
    Audit {
        issues: issues.collect(),
        checked: entries.iter().filter(|e| !e.passwords.is_empty()).count(),
        hashes: entries.iter().map(|e| e.passwords.iter().map(|p| fingerprint(p)).collect()).collect(),
    }
}

impl Audit {
    pub fn prefixes(&self) -> Vec<String> {
        let found: HashSet<&str> = self.hashes.iter().flatten().map(|h| &h[..PREFIX]).collect();
        found.into_iter().map(Into::into).collect()
    }

    pub fn note(&mut self, prefix: &str, reply: &str) {
        let known: HashMap<String, i64> = reply
            .lines()
            .filter_map(|line| {
                let (suffix, count) = line.trim().split_once(':')?;
                Some((suffix.to_uppercase(), count.parse().ok().filter(|n| *n > 0)?))
            })
            .collect();
        for (issue, hashes) in self.issues.iter_mut().zip(&self.hashes) {
            for hash in hashes.iter().filter(|h| h.starts_with(prefix)) {
                issue.breached = issue.breached.max(known.get(&hash[PREFIX..]).copied().unwrap_or(0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(passwords: &[&str], age_days: i64) -> Entry {
        Entry { passwords: passwords.iter().map(|p| Zeroizing::new((*p).into())).collect(), rotate: false, age_days }
    }

    #[test]
    fn finds_every_kind_of_problem() {
        let strong = "k9#Vq!27xLmZpR4t";
        let mut audit = check(&[
            entry(&["password"], 1),
            entry(&[strong, strong], 400),
            entry(&[strong], 1),
            entry(&[], 900),
            Entry { rotate: true, ..entry(&["uT5$wq9!Lk2#Zx7p"], 364) },
        ]);
        assert_eq!(audit.checked, 4);
        let flags: Vec<_> = audit.issues.iter().map(Issues::all).collect();
        assert_eq!(flags[0], [false, true, false, false, false]);
        assert_eq!(flags[1], [false, false, true, false, true]);
        assert_eq!((audit.issues[2].reused, flags[3], flags[4]), (1, [false; 5], [false, false, false, true, false]));
        assert_eq!(audit.prefixes().len(), 3);
        assert_eq!(*fingerprint("password"), "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
        audit.note("5BAA6", "0018A45C4D1DEF81644B54AB7F969B88D65:0\r\n1e4c9b93f3f0682250b6cf8331b7ee68fd8:42\r\nbroken");
        assert_eq!((audit.issues[0].breached, audit.issues[0].rank(), audit.issues[1].breached), (42, 0, 0));
    }
}
