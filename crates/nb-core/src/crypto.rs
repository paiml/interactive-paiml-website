//! Pure-Rust SHA-256 and order-independent per-cell ChaCha8 PRNG.
//! `seed_c = SHA-256(notebook_seed || cell_id || param_hash)[..8]`.

const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

fn compress_block(h: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (i, slot) in w.iter_mut().enumerate().take(16) {
        let j = i * 4;
        *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    let delta = [a, b, c, d, e, f, g, hh];
    for i in 0..8 {
        h[i] = h[i].wrapping_add(delta[i]);
    }
}

/// Compute SHA-256 digest of `data` in pure zero-dep Rust.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = H0;
    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.as_chunks::<64>().0 {
        compress_block(&mut h, chunk);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Compute lowercase 64-char SHA-256 hex string.
pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}

/// Derive an order-independent 64-bit cell seed:
/// `seed_c = SHA-256(notebook_seed || cell_id || param_hash)[..8]`.
pub fn derive_cell_seed(notebook_seed: u64, cell_id: &str, param_hash: &str) -> u64 {
    let mut buf = Vec::with_capacity(8 + cell_id.len() + param_hash.len() + 2);
    buf.extend_from_slice(&notebook_seed.to_le_bytes());
    buf.push(b'|');
    buf.extend_from_slice(cell_id.as_bytes());
    buf.push(b'|');
    buf.extend_from_slice(param_hash.as_bytes());
    let digest = sha256(&buf);
    u64::from_le_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ])
}

fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

/// Pinned pure-Rust ChaCha8 PRNG for reproducible per-cell stochastic draws.
#[derive(Clone, Debug)]
pub struct ChaCha8Rng {
    state: [u32; 16],
    buf: [u32; 16],
    pos: usize,
}

impl ChaCha8Rng {
    /// Initialize ChaCha8 from a 64-bit cell seed expanded via SHA-256.
    pub fn from_seed(seed: u64) -> Self {
        let key = sha256(&seed.to_le_bytes());
        let mut state = [0u32; 16];
        state[0] = 0x6170_7865;
        state[1] = 0x3320_646e;
        state[2] = 0x7962_2d32;
        state[3] = 0x6b20_6574;
        for i in 0..8 {
            let j = i * 4;
            state[4 + i] = u32::from_le_bytes([key[j], key[j + 1], key[j + 2], key[j + 3]]);
        }
        state[12] = 0;
        state[13] = 0;
        state[14] = (seed & 0xffff_ffff) as u32;
        state[15] = (seed >> 32) as u32;
        Self {
            state,
            buf: [0u32; 16],
            pos: 16,
        }
    }

    fn refill(&mut self) {
        let mut x = self.state;
        for _ in 0..4 {
            qr(&mut x, 0, 4, 8, 12);
            qr(&mut x, 1, 5, 9, 13);
            qr(&mut x, 2, 6, 10, 14);
            qr(&mut x, 3, 7, 11, 15);
            qr(&mut x, 0, 5, 10, 15);
            qr(&mut x, 1, 6, 11, 12);
            qr(&mut x, 2, 7, 8, 13);
            qr(&mut x, 3, 4, 9, 14);
        }
        for (i, &v) in x.iter().enumerate() {
            self.buf[i] = v.wrapping_add(self.state[i]);
        }
        self.state[12] = self.state[12].wrapping_add(1);
        self.pos = 0;
    }

    /// Generate the next deterministic `u32`.
    pub fn next_u32(&mut self) -> u32 {
        if self.pos >= 16 {
            self.refill();
        }
        let v = self.buf[self.pos];
        self.pos += 1;
        v
    }

    /// Generate the next deterministic `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let lo = u64::from(self.next_u32());
        let hi = u64::from(self.next_u32());
        lo | (hi << 32)
    }

    /// Uniform `f64` in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn per_cell_chacha8_is_deterministic_and_order_independent() {
        let s1 = derive_cell_seed(1973, "cell-ols", "deadbeef");
        let s2 = derive_cell_seed(1973, "cell-ols", "deadbeef");
        let s3 = derive_cell_seed(1973, "cell-other", "deadbeef");
        assert_eq!(s1, s2);
        assert_ne!(s1, s3);

        let mut r1 = ChaCha8Rng::from_seed(s1);
        let mut r2 = ChaCha8Rng::from_seed(s2);
        for _ in 0..20 {
            let v1 = r1.next_f64();
            let v2 = r2.next_f64();
            assert!((0.0..1.0).contains(&v1));
            assert!((v1 - v2).abs() < 1e-15);
        }
    }
}

#[cfg(test)]
mod pins_660_cell_seed_chacha {
    use super::*;

    #[test]
    fn derive_cell_seed_is_first_eight_le_bytes_of_sha256_over_layout() {
        let mut layout = 1973u64.to_le_bytes().to_vec();
        layout.extend_from_slice(b"|cell-ols|deadbeef");
        let digest = sha256(&layout);
        let mut first_eight = [0u8; 8];
        first_eight.copy_from_slice(&digest[..8]);
        assert_eq!(
            derive_cell_seed(1973, "cell-ols", "deadbeef"),
            u64::from_le_bytes(first_eight)
        );
    }

    #[test]
    fn from_seed_places_constants_counter_and_seed_halves() {
        let rng = ChaCha8Rng::from_seed(0x0000_0003_0000_0002);
        assert_eq!(rng.state[0], 0x6170_7865);
        assert_eq!(rng.state[3], 0x6b20_6574);
        assert_eq!(rng.state[12], 0);
        assert_eq!(rng.state[14], 2);
        assert_eq!(rng.state[15], 3);
        assert_eq!(rng.pos, 16);
    }

    #[test]
    fn counter_advances_once_per_block_refill() {
        let mut rng = ChaCha8Rng::from_seed(0x0000_0003_0000_0002);
        rng.next_u32();
        assert_eq!(rng.state[12], 1);
        assert_eq!(rng.pos, 1);
        for _ in 1..16 {
            rng.next_u32();
        }
        assert_eq!(rng.state[12], 1);
        assert_eq!(rng.pos, 16);
        rng.next_u32();
        assert_eq!(rng.state[12], 2);
        assert_eq!(rng.pos, 1);
    }

    #[test]
    fn next_u64_is_lo_then_hi_u32_pair() {
        let mut rng = ChaCha8Rng::from_seed(0x0000_0003_0000_0002);
        let mut pair = rng.clone();
        let lo = u64::from(pair.next_u32());
        let hi = u64::from(pair.next_u32());
        assert_eq!(rng.next_u64(), lo | (hi << 32));
    }
}
