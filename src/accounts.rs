//! Local accounts. Everyone who uses Yui on this computer has a name, a password and a
//! world of their own (their own saved file). Passwords are never kept: a salted,
//! stretched hash of each is (PBKDF2 with HMAC SHA-256), compared in constant time.
//!
//! The test harness's builds (`--features autotest`, and `cargo test`) have one more
//! account built in, `admin`, which opens the demo world with a key to every place.
//! A normal build has no built-in account at all.

use crate::crypto::{self, Sha256};
use crate::json::{self, b, s, J};
use std::path::PathBuf;

/// The built-in test account (name and password): only in the test harness's builds.
#[cfg(any(test, feature = "autotest"))]
pub const ADMIN: Option<(&str, &str)> = Some(("admin", "admin"));
#[cfg(not(any(test, feature = "autotest")))]
pub const ADMIN: Option<(&str, &str)> = None;

const ROUNDS: u32 = 30_000;

pub struct Account {
    pub name: String,
    pub salt: [u8; 16],
    pub hash: [u8; 32],
    /// The saved world of this account (a file name in the data folder).
    pub file: String,
    /// The thorny gate (see app/gate.rs): the birthday as yyyymmdd (0: from before the
    /// gate), the country's two letter code, and when a parent agreed (0: no need).
    pub born: u32,
    pub country: String,
    pub consent_at: i64,
}

#[derive(Default)]
pub struct Accounts {
    pub list: Vec<Account>,
    /// Who stayed signed in last time (they skip the sign in).
    pub signed_in: Option<String>,
    /// The world saved before there were accounts goes to the first one made.
    pub legacy_claimed: bool,
}

pub enum Check {
    /// Right: the world file to open, and whether it is the test account.
    Ok {
        file: String,
        admin: bool,
    },
    Wrong,
    /// Nobody of that name yet.
    Unknown,
}

fn path() -> PathBuf {
    crate::persist::data_dir().join("accounts.json")
}

fn hex(v: &[u8]) -> String {
    v.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex<const N: usize>(t: &str) -> Option<[u8; N]> {
    if t.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(t.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// PBKDF2 with HMAC SHA-256, one block (32 bytes).
pub fn pbkdf2(password: &[u8], salt: &[u8], rounds: u32) -> [u8; 32] {
    // the key's inner and outer pads, hashed once and reused every round
    let mut k = [0u8; 64];
    if password.len() > 64 {
        k[..32].copy_from_slice(&crypto::sha256(password));
    } else {
        k[..password.len()].copy_from_slice(password);
    }
    let mut inner = Sha256::new();
    inner.update(&k.map(|x| x ^ 0x36));
    let mut outer = Sha256::new();
    outer.update(&k.map(|x| x ^ 0x5c));
    let mac = |data: &[u8]| {
        let mut i = inner.clone();
        i.update(data);
        let ih = i.finish();
        let mut o = outer.clone();
        o.update(&ih);
        o.finish()
    };
    let mut first = salt.to_vec();
    first.extend_from_slice(&1u32.to_be_bytes());
    let mut u = mac(&first);
    let mut out = u;
    for _ in 1..rounds {
        u = mac(&u);
        for (o, x) in out.iter_mut().zip(u.iter()) {
            *o ^= x;
        }
    }
    out
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A name as typed, tidied: trimmed, lower case, no spaces at the ends.
pub fn tidy(name: &str) -> String {
    name.trim().to_lowercase().chars().filter(|c| !c.is_control()).take(32).collect()
}

/// The world file of a name: derived from it, so it never needs escaping.
fn world_file(name: &str) -> String {
    format!("world-{}.json", &hex(&crypto::sha256(name.as_bytes()))[..16])
}

impl Accounts {
    pub fn load() -> Accounts {
        let Some(j) = std::fs::read_to_string(path()).ok().and_then(|t| json::parse(&t).ok()) else {
            return Accounts::default();
        };
        let list = j
            .get("accounts")
            .arr()
            .iter()
            .filter_map(|a| {
                let name = tidy(a.get("name").str());
                if name.is_empty() {
                    return None;
                }
                Some(Account {
                    file: world_file(&name),
                    salt: unhex(a.get("salt").str())?,
                    hash: unhex(a.get("hash").str())?,
                    born: a.get("born").u64().min(99991231) as u32,
                    country: a.get("country").str().chars().filter(|c| c.is_ascii_alphabetic()).take(2).collect(),
                    consent_at: a.get("consent_at").i64(),
                    name,
                })
            })
            .take(64)
            .collect();
        let signed_in = Some(tidy(j.get("signed_in").str())).filter(|n| !n.is_empty());
        Accounts { list, signed_in, legacy_claimed: j.get("legacy_claimed").bool(false) }
    }

    pub fn save(&self) {
        let j = json::obj(vec![
            (
                "accounts",
                J::Arr(
                    self.list
                        .iter()
                        .map(|a| {
                            json::obj(vec![
                                ("name", s(&a.name)),
                                ("salt", s(&hex(&a.salt))),
                                ("hash", s(&hex(&a.hash))),
                                ("born", J::Num(a.born as f64)),
                                ("country", s(&a.country)),
                                ("consent_at", J::Num(a.consent_at as f64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("signed_in", s(self.signed_in.as_deref().unwrap_or(""))),
            ("legacy_claimed", b(self.legacy_claimed)),
        ]);
        let dir = crate::persist::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let tmp = dir.join("accounts.json.tmp");
        if std::fs::write(&tmp, json::to_string(&j)).is_ok() {
            let _ = std::fs::rename(&tmp, path());
        }
    }

    pub fn is_admin(name: &str) -> bool {
        ADMIN.map(|(n, _)| tidy(name) == n).unwrap_or(false)
    }

    /// The world file of someone who stayed signed in (and whether it's the test account).
    pub fn stayed(&self) -> Option<(String, bool)> {
        let n = self.signed_in.as_ref()?;
        if Self::is_admin(n) {
            return Some((world_file(n), true));
        }
        self.list.iter().find(|a| &a.name == n).map(|a| (a.file.clone(), false))
    }

    pub fn check(&self, name: &str, password: &str) -> Check {
        let name = tidy(name);
        if let Some((an, ap)) = ADMIN {
            if name == an {
                return if same(password.as_bytes(), ap.as_bytes()) { Check::Ok { file: world_file(&name), admin: true } } else { Check::Wrong };
            }
        }
        match self.list.iter().find(|a| a.name == name) {
            Some(a) => {
                if same(&pbkdf2(password.as_bytes(), &a.salt, ROUNDS), &a.hash) {
                    Check::Ok { file: a.file.clone(), admin: false }
                } else {
                    Check::Wrong
                }
            }
            None => Check::Unknown,
        }
    }

    /// A new account. Returns its world file, or None without a secure random source
    /// (or for a name that can't be used).
    pub fn create(&mut self, name: &str, password: &str) -> Option<String> {
        let name = tidy(name);
        if name.is_empty() || Self::is_admin(&name) || self.list.iter().any(|a| a.name == name) {
            return None;
        }
        let mut salt = [0u8; 16];
        if !crate::platform::os_random(&mut salt) {
            return None;
        }
        let hash = pbkdf2(password.as_bytes(), &salt, ROUNDS);
        let file = world_file(&name);
        self.list.push(Account { name, salt, hash, file: file.clone(), born: 0, country: String::new(), consent_at: 0 });
        Some(file)
    }

    /// What the thorny gate learned about a new account.
    pub fn set_gate(&mut self, name: &str, born: u32, country: &str, consent_at: i64) {
        let name = tidy(name);
        if let Some(a) = self.list.iter_mut().find(|a| a.name == name) {
            a.born = born;
            a.country = country.to_string();
            a.consent_at = consent_at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_matches_the_known_vector() {
        // RFC 7914 section 11 (PBKDF2 HMAC SHA-256, "passwd", "salt", 1 round, first block)
        let out = pbkdf2(b"passwd", b"salt", 1);
        assert_eq!(hex(&out[..16]), "55ac046e56e3089fec1691c22544b605");
    }

    #[test]
    fn accounts_check_and_the_test_account() {
        let mut a = Accounts::default();
        assert!(matches!(a.check("admin", "admin"), Check::Ok { admin: true, .. }));
        assert!(matches!(a.check(" Admin ", "admin"), Check::Ok { admin: true, .. }));
        assert!(matches!(a.check("admin", "nope"), Check::Wrong));
        assert!(matches!(a.check("vale", "x"), Check::Unknown));
        let f = a.create("Vale", "moss and stars").unwrap();
        assert!(matches!(a.check("vale", "moss and stars"), Check::Ok { admin: false, .. }));
        assert!(matches!(a.check("vale", "moss and star"), Check::Wrong));
        assert!(a.create("vale", "again").is_none());
        assert!(a.create("admin", "x").is_none());
        assert!(f.starts_with("world-") && f.ends_with(".json"));
    }
}
