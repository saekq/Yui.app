//! End to end encryption for voice calls.
//!
//! Each person in a call holds an X25519 key for that call and a random sender key.
//! Sender keys travel to every other person sealed with ChaCha20-Poly1305 under a
//! pairwise key (HKDF over the X25519 shared secret), so only the people in the call
//! can open each other's audio. When someone joins or leaves, a new epoch starts with
//! fresh sender keys: a newcomer cannot open what was said before, and someone who
//! left cannot open what is said after. The safety code is a hash of everyone's
//! public keys; when it reads the same for everyone, no one sits in the middle.
//!
//! In local mode the other people are simulated on this device, so their side of the
//! exchange runs here too. Every step is the real one: keys are agreed, sender keys
//! are sealed and opened, and every audio block is sealed and opened again before it
//! is heard or drawn.

use crate::crypto;

/// Fills a buffer with secure random bytes; false when the system has none to give.
pub type Rng<'a> = &'a mut dyn FnMut(&mut [u8]) -> bool;

struct Member {
    id: u64,
    index: u32,
    sk: [u8; 32],
    pk: [u8; 32],
    /// This epoch's sender key.
    sender: [u8; 32],
    counter: u64,
}

impl Drop for Member {
    fn drop(&mut self) {
        wipe(&mut self.sk);
        wipe(&mut self.sender);
    }
}

fn wipe(b: &mut [u8; 32]) {
    for x in b.iter_mut() {
        // volatile, so clearing a key that is about to be freed is not optimised away
        unsafe { std::ptr::write_volatile(x, 0) };
    }
}

struct Peer {
    id: u64,
    /// Pairwise key as I derive it, and as they derive it on their side.
    mine: [u8; 32],
    theirs: [u8; 32],
    /// Their sender key as I opened it, and mine as they opened it.
    from: [u8; 32],
    to: [u8; 32],
}

impl Drop for Peer {
    fn drop(&mut self) {
        wipe(&mut self.mine);
        wipe(&mut self.theirs);
        wipe(&mut self.from);
        wipe(&mut self.to);
    }
}

pub struct Call {
    pub id: u64,
    pub epoch: u32,
    me: Member,
    others: Vec<Member>,
    peers: Vec<Peer>,
    next_index: u32,
    /// Twelve digits everyone in the call should see alike.
    pub code: String,
    pub sealed: u64,
    pub opened: u64,
    pub rejected: u64,
}

fn keypair(rng: Rng) -> Option<([u8; 32], [u8; 32])> {
    let mut sk = [0u8; 32];
    if !rng(&mut sk) {
        return None;
    }
    let pk = crypto::x25519_base(&sk);
    Some((sk, pk))
}

fn pair_key(call: u64, sk: &[u8; 32], pk: &[u8; 32]) -> Option<[u8; 32]> {
    let shared = crypto::x25519(sk, pk);
    // a low order point gives an all zero secret: refuse it
    if shared.iter().fold(0u8, |a, b| a | b) == 0 {
        return None;
    }
    let mut k = [0u8; 32];
    crypto::hkdf(&call.to_le_bytes(), &shared, b"yui voice pair", &mut k);
    Some(k)
}

fn nonce(a: u32, b: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..4].copy_from_slice(&a.to_le_bytes());
    n[4..].copy_from_slice(&b.to_le_bytes());
    n
}

impl Call {
    pub fn new(id: u64, me: u64, rng: Rng) -> Option<Call> {
        let (sk, pk) = keypair(rng)?;
        let mut c = Call {
            id,
            epoch: 0,
            me: Member { id: me, index: 0, sk, pk, sender: [0; 32], counter: 0 },
            others: Vec::new(),
            peers: Vec::new(),
            next_index: 1,
            code: String::new(),
            sealed: 0,
            opened: 0,
            rejected: 0,
        };
        c.rekey(rng)?;
        Some(c)
    }

    /// Bring the member list in line with who is in the call; any change starts a new
    /// epoch. False when the exchange failed (the call must not claim encryption then).
    pub fn set_members(&mut self, ids: &[u64], rng: Rng) -> bool {
        let before: Vec<u64> = self.others.iter().map(|m| m.id).collect();
        self.others.retain(|m| ids.contains(&m.id));
        self.peers.retain(|p| ids.contains(&p.id));
        for &id in ids {
            if id == self.me.id || self.others.iter().any(|m| m.id == id) {
                continue;
            }
            let Some((sk, pk)) = keypair(rng) else { return false };
            let (Some(mine), Some(theirs)) = (pair_key(self.id, &self.me.sk, &pk), pair_key(self.id, &sk, &self.me.pk)) else { return false };
            self.others.push(Member { id, index: self.next_index, sk, pk, sender: [0; 32], counter: 0 });
            self.peers.push(Peer { id, mine, theirs, from: [0; 32], to: [0; 32] });
            self.next_index += 1;
        }
        let after: Vec<u64> = self.others.iter().map(|m| m.id).collect();
        if before != after {
            return self.rekey(rng).is_some();
        }
        true
    }

    /// A new epoch: fresh sender keys, each delivered sealed under a pairwise key.
    fn rekey(&mut self, rng: Rng) -> Option<()> {
        self.epoch += 1;
        if !rng(&mut self.me.sender) {
            return None;
        }
        self.me.counter = 0;
        for m in self.others.iter_mut() {
            if !rng(&mut m.sender) {
                return None;
            }
            m.counter = 0;
        }
        const AAD: &[u8] = b"yui sender key";
        for (m, p) in self.others.iter().zip(self.peers.iter_mut()) {
            debug_assert_eq!(m.id, p.id);
            // theirs to me: sealed on their side, opened on mine
            let n = nonce(self.epoch, ((m.index as u64) << 32) | self.me.index as u64);
            let boxed = crypto::seal(&p.theirs, &n, AAD, &m.sender);
            p.from = crypto::open(&p.mine, &n, AAD, &boxed)?.try_into().ok()?;
            // mine to them
            let n = nonce(self.epoch, ((self.me.index as u64) << 32) | m.index as u64);
            let boxed = crypto::seal(&p.mine, &n, AAD, &self.me.sender);
            p.to = crypto::open(&p.theirs, &n, AAD, &boxed)?.try_into().ok()?;
        }
        self.code = self.safety_code();
        Some(())
    }

    fn safety_code(&self) -> String {
        let mut keys: Vec<[u8; 32]> = self.others.iter().map(|m| m.pk).collect();
        keys.push(self.me.pk);
        keys.sort_unstable();
        let mut h = crypto::Sha256::new();
        h.update(b"yui safety code");
        h.update(&self.id.to_le_bytes());
        for k in &keys {
            h.update(k);
        }
        let d = h.finish();
        let v = u64::from_le_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]) % 1_000_000_000_000;
        format!("{:04} {:04} {:04}", v / 100_000_000, (v / 10_000) % 10_000, v % 10_000)
    }

    fn aad(&self, index: u32) -> [u8; 16] {
        let mut a = [0u8; 16];
        a[..8].copy_from_slice(&self.id.to_le_bytes());
        a[8..12].copy_from_slice(&self.epoch.to_le_bytes());
        a[12..].copy_from_slice(&index.to_le_bytes());
        a
    }

    /// A block of my audio: sealed with my sender key, then opened the way a listener
    /// opens it (with the copy of my key they received). Returns what they hear.
    pub fn relay_mine(&mut self, plain: &[u8]) -> Option<Vec<u8>> {
        let n = nonce(self.me.index, self.me.counter);
        self.me.counter += 1;
        let aad = self.aad(self.me.index);
        let sealed = crypto::seal(&self.me.sender, &n, &aad, plain);
        self.sealed += 1;
        let Some(p) = self.peers.first() else {
            // nobody to hear it yet
            return Some(plain.to_vec());
        };
        match crypto::open(&p.to, &n, &aad, &sealed) {
            Some(v) => {
                self.opened += 1;
                Some(v)
            }
            None => {
                self.rejected += 1;
                None
            }
        }
    }

    /// A block from someone else: sealed on their side, opened by me.
    pub fn relay_from(&mut self, id: u64, plain: &[u8]) -> Option<Vec<u8>> {
        let mi = self.others.iter().position(|m| m.id == id)?;
        let (index, counter, sender) = {
            let m = &mut self.others[mi];
            let c = m.counter;
            m.counter += 1;
            (m.index, c, m.sender)
        };
        let n = nonce(index, counter);
        let aad = self.aad(index);
        let sealed = crypto::seal(&sender, &n, &aad, plain);
        self.sealed += 1;
        let key = self.peers.iter().find(|p| p.id == id)?.from;
        match crypto::open(&key, &n, &aad, &sealed) {
            Some(v) => {
                self.opened += 1;
                Some(v)
            }
            None => {
                self.rejected += 1;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> impl FnMut(&mut [u8]) -> bool {
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        move |b: &mut [u8]| {
            for x in b.iter_mut() {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                *x = s as u8;
            }
            true
        }
    }

    #[test]
    fn a_call_seals_and_opens_every_block() {
        let mut r = rng();
        let mut c = Call::new(77, 1, &mut r).expect("call");
        assert!(c.set_members(&[1, 2, 3], &mut r));
        let code = c.code.clone();
        assert_eq!(code.len(), 14);
        let block: Vec<u8> = (0..1600).map(|i| (i * 7) as u8).collect();
        assert_eq!(c.relay_mine(&block).as_deref(), Some(&block[..]));
        assert_eq!(c.relay_from(2, &block).as_deref(), Some(&block[..]));
        assert_eq!(c.relay_from(3, b"hello").as_deref(), Some(&b"hello"[..]));
        assert_eq!(c.rejected, 0);
        // someone leaves: new epoch, new code
        let epoch = c.epoch;
        assert!(c.set_members(&[1, 2], &mut r));
        assert!(c.epoch > epoch);
        assert_ne!(c.code, code);
        assert!(c.relay_from(3, b"gone").is_none());
    }

    #[test]
    fn keys_from_another_epoch_do_not_open() {
        let mut r = rng();
        let mut c = Call::new(5, 1, &mut r).unwrap();
        c.set_members(&[1, 2], &mut r);
        let old = c.peers[0].from;
        c.set_members(&[1, 2, 3], &mut r);
        let n = nonce(c.others[0].index, 0);
        let aad = c.aad(c.others[0].index);
        let sealed = crypto::seal(&c.others[0].sender, &n, &aad, b"x");
        assert!(crypto::open(&old, &n, &aad, &sealed).is_none());
    }
}
