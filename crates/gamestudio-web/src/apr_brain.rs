//! 44-byte `APR1` (`ModelKind::PolicyMlp = 12`) binary policy format, pure-Rust SHA-256,
//! 6 -> 8 tanh -> 4 sigmoid MLP inference, Imitation ring-buffer SGD, and Xorshift64 PRNG.

use crate::fmt_util::hex_encode;

/// Magic 4-byte prefix for Sovereign AI Stack `.apr` v1 envelopes.
pub const APR_MAGIC: [u8; 4] = *b"APR1";
/// Envelope format version.
pub const APR_VERSION: u8 = 1;
/// Exact 44-byte `APR1` header length.
pub const APR_HEADER_LEN: usize = 44;
/// Policy MLP model kind tag (`ModelKind::PolicyMlp = 12`).
pub const MODEL_KIND_POLICY_MLP: u8 = 12;
/// Input dimension (`obs_6`).
pub const INPUT_DIM: usize = 6;
/// Hidden layer width (`tanh`).
pub const HIDDEN_DIM: usize = 8;
/// Output dimension (`4` independent sigmoid channels).
pub const OUTPUT_DIM: usize = 4;
/// Total `f32` parameters: `6*8 + 8 + 8*4 + 4 = 92`.
pub const POLICY_WEIGHT_COUNT: usize = 92;
/// Payload byte length (`92 * 4 = 368 B`).
pub const POLICY_PAYLOAD_LEN: usize = POLICY_WEIGHT_COUNT * 4;
/// Complete `.apr` file size (`44 + 368 = 412 B`).
pub const APR_TOTAL_LEN: usize = APR_HEADER_LEN + POLICY_PAYLOAD_LEN;
/// Imitation learning ring buffer capacity.
pub const IMITATION_CAP: usize = 256;

const W1_LEN: usize = INPUT_DIM * HIDDEN_DIM;
const B1_OFF: usize = W1_LEN;
const W2_OFF: usize = B1_OFF + HIDDEN_DIM;
const B2_OFF: usize = W2_OFF + HIDDEN_DIM * OUTPUT_DIM;

const SHA_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const SHA_H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

fn compress_block(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (i, word) in w.iter_mut().take(16).enumerate() {
        let j = i * 4;
        *word = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }

    let deltas = [a, b, c, d, e, f, g, h];
    for (s, delta) in state.iter_mut().zip(deltas) {
        *s = s.wrapping_add(delta);
    }
}

/// Pure-Rust FIPS 180-4 SHA-256 digest.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state = SHA_H0;
    let (chunks, rem) = data.as_chunks::<64>();
    for block in chunks {
        compress_block(&mut state, block);
    }
    let mut pad = [0u8; 128];
    pad[..rem.len()].copy_from_slice(rem);
    pad[rem.len()] = 0x80;
    let total_pad = if rem.len() < 56 { 64 } else { 128 };
    let bit_len = (data.len() as u64).wrapping_mul(8);
    pad[total_pad - 8..total_pad].copy_from_slice(&bit_len.to_be_bytes());
    for block in pad[..total_pad].as_chunks::<64>().0 {
        compress_block(&mut state, block);
    }
    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Return true iff `s` is an exact 64-character ASCII hex digest.
pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Deterministic `Xorshift64` PRNG for in-browser ES training and simulation seeds.
#[derive(Clone, Debug)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Construct a seeded generator (maps `0` to non-zero seed `1`).
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 1 } else { seed },
        }
    }

    /// Generate the next pseudo-random 64-bit integer.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Uniform float in `[-1.0, 1.0)`.
    pub fn next_signed(&mut self) -> f32 {
        let u = (self.next_u64() >> 40) as f32 / 8_388_608.0;
        u - 1.0
    }

    /// Approximate zero-mean unit-variance sample (Irwin-Hall 3).
    pub fn next_approx_normal(&mut self) -> f32 {
        (self.next_signed() + self.next_signed() + self.next_signed()) * 1.0
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-30.0, 30.0)).exp())
}

/// Compact `6 -> 8 tanh -> 4 sigmoid` policy MLP backed by 92 `f32` weights (`368 B`).
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyMlp {
    pub weights: [f32; POLICY_WEIGHT_COUNT],
}

impl PolicyMlp {
    /// Forward inference returning 4 sigmoid action probabilities in `(0, 1)`.
    pub fn forward(&self, obs: &[f32; INPUT_DIM]) -> [f32; OUTPUT_DIM] {
        let hidden = self.hidden_activations(obs);
        let mut out = [0.0f32; OUTPUT_DIM];
        for (j, slot) in out.iter_mut().enumerate() {
            let mut acc = self.weights[B2_OFF + j];
            for (i, &h) in hidden.iter().enumerate() {
                acc += self.weights[W2_OFF + j * HIDDEN_DIM + i] * h;
            }
            *slot = sigmoid(acc);
        }
        out
    }

    fn hidden_activations(&self, obs: &[f32; INPUT_DIM]) -> [f32; HIDDEN_DIM] {
        let mut hidden = [0.0f32; HIDDEN_DIM];
        for (i, slot) in hidden.iter_mut().enumerate() {
            let mut acc = self.weights[B1_OFF + i];
            for (k, &x) in obs.iter().enumerate() {
                acc += self.weights[i * INPUT_DIM + k] * x;
            }
            *slot = acc.tanh();
        }
        hidden
    }

    /// Threshold the 4 sigmoid channels at `0.5` into simultaneous multi-key actions.
    pub fn act_binary(&self, obs: &[f32; INPUT_DIM]) -> [bool; OUTPUT_DIM] {
        let p = self.forward(obs);
        [p[0] > 0.5, p[1] > 0.5, p[2] > 0.5, p[3] > 0.5]
    }

    /// Encode this policy into the exact 44-byte `APR1` header + 368-byte payload (`412 B`).
    pub fn encode_apr(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(POLICY_PAYLOAD_LEN);
        for &w in &self.weights {
            let clean = if w.is_finite() { w } else { 0.0 };
            payload.extend_from_slice(&clean.to_le_bytes());
        }
        let payload_hash = sha256(&payload);
        let mut out = Vec::with_capacity(APR_TOTAL_LEN);
        out.extend_from_slice(&APR_MAGIC);
        out.push(APR_VERSION);
        out.push(MODEL_KIND_POLICY_MLP);
        out.push(0u8);
        out.push(0u8);
        out.extend_from_slice(&(POLICY_PAYLOAD_LEN as u32).to_le_bytes());
        out.extend_from_slice(&payload_hash);
        out.extend_from_slice(&payload);
        out
    }

    /// Decode and SHA-256 verify an `APR1` `PolicyMlp` binary blob.
    pub fn decode_apr(
        bytes: &[u8],
        expected_file_sha256: Option<&str>,
    ) -> Result<Self, &'static str> {
        verify_expected_sha256(bytes, expected_file_sha256)?;
        let payload = validate_apr_header(bytes)?;
        let mut weights = [0.0f32; POLICY_WEIGHT_COUNT];
        for (idx, chunk) in payload.as_chunks::<4>().0.iter().enumerate() {
            let v = f32::from_le_bytes(*chunk);
            if !v.is_finite() {
                return Err("APR1 error: non-finite weight");
            }
            weights[idx] = v;
        }
        Ok(Self { weights })
    }

    /// Compute the 64-character hex SHA-256 digest of the serialized 412-byte `APR1` blob.
    pub fn file_sha256_hex(&self) -> String {
        hex_encode(&sha256(&self.encode_apr()))
    }
}

fn verify_expected_sha256(bytes: &[u8], expected: Option<&str>) -> Result<(), &'static str> {
    let Some(expected_hex) = expected else {
        return Ok(());
    };
    let trimmed = expected_hex.trim();
    if !is_valid_sha256_hex(trimmed) {
        return Err("APR1 error: invalid expected SHA-256");
    }
    if !hex_encode(&sha256(bytes)).eq_ignore_ascii_case(trimmed) {
        return Err("APR1 error: file SHA-256 mismatch");
    }
    Ok(())
}

fn validate_apr_header(bytes: &[u8]) -> Result<&[u8], &'static str> {
    if bytes.len() < APR_HEADER_LEN {
        return Err("APR1 error: shorter than 44-byte header");
    }
    if bytes[0..4] != APR_MAGIC {
        return Err("APR1 error: invalid APR1 magic");
    }
    if bytes[4] != APR_VERSION {
        return Err("APR1 error: unsupported version");
    }
    if bytes[5] != MODEL_KIND_POLICY_MLP {
        return Err("APR1 error: model_kind is not PolicyMlp (12)");
    }
    let payload_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if payload_len != POLICY_PAYLOAD_LEN || bytes.len() != APR_HEADER_LEN + POLICY_PAYLOAD_LEN {
        return Err("APR1 error: invalid payload length");
    }
    let payload = &bytes[APR_HEADER_LEN..];
    if sha256(payload) != bytes[12..44] {
        return Err("APR1 error: payload SHA-256 mismatch");
    }
    Ok(payload)
}

/// One recorded `(obs_6, action_4)` demonstration tuple for `Imitate Me`.
#[derive(Clone, Copy, Debug)]
pub struct ImitationSample {
    pub obs: [f32; INPUT_DIM],
    pub act: [f32; OUTPUT_DIM],
}

/// Fixed 256-entry ring buffer capturing Human demonstrations for rapid BCE SGD training.
#[derive(Clone, Debug)]
pub struct ImitationBuffer {
    samples: Vec<ImitationSample>,
    head: usize,
}

impl Default for ImitationBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl ImitationBuffer {
    /// Allocate an empty 256-entry ring buffer.
    pub fn new() -> Self {
        Self {
            samples: Vec::with_capacity(IMITATION_CAP),
            head: 0,
        }
    }

    /// Number of stored samples (`0..=256`).
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Whether the buffer contains zero samples.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Reset recorded samples.
    pub fn clear(&mut self) {
        self.samples.clear();
        self.head = 0;
    }

    /// Push one `(obs_6, action_4_binary)` tuple, overwriting oldest once full.
    pub fn push(&mut self, obs: [f32; INPUT_DIM], act_bool: [bool; OUTPUT_DIM]) {
        let act = [
            if act_bool[0] { 1.0 } else { 0.0 },
            if act_bool[1] { 1.0 } else { 0.0 },
            if act_bool[2] { 1.0 } else { 0.0 },
            if act_bool[3] { 1.0 } else { 0.0 },
        ];
        let s = ImitationSample { obs, act };
        if self.samples.len() < IMITATION_CAP {
            self.samples.push(s);
        } else {
            self.samples[self.head] = s;
            self.head = (self.head + 1) % IMITATION_CAP;
        }
    }

    /// Run `epochs` deterministic mini-batch BCE SGD updates (`O(epochs * len * 92)`).
    pub fn train_sgd_epochs(&self, brain: &mut PolicyMlp, epochs: usize, lr: f32) -> f32 {
        let len = self.samples.len();
        if len == 0 {
            return 0.0;
        }
        const BATCH: usize = 32;
        let mut last_loss = 0.0f32;
        for _ in 0..epochs {
            let mut bce_sum = 0.0f32;
            for chunk in self.samples.chunks(BATCH) {
                let inv_b = 1.0 / (chunk.len() as f32);
                let mut grad = [0.0f32; POLICY_WEIGHT_COUNT];
                for s in chunk {
                    bce_sum += accumulate_bce_grad(brain, &s.obs, &s.act, &mut grad);
                }
                for (w, &g) in brain.weights.iter_mut().zip(grad.iter()) {
                    *w = (*w - lr * g * inv_b).clamp(-6.0, 6.0);
                }
            }
            last_loss = bce_sum / ((len * OUTPUT_DIM) as f32);
        }
        last_loss
    }
}

fn accumulate_bce_grad(
    brain: &PolicyMlp,
    obs: &[f32; INPUT_DIM],
    target: &[f32; OUTPUT_DIM],
    grad: &mut [f32; POLICY_WEIGHT_COUNT],
) -> f32 {
    let h = brain.hidden_activations(obs);
    let mut bce = 0.0f32;
    let mut dh = [0.0f32; HIDDEN_DIM];

    for j in 0..OUTPUT_DIM {
        let mut z2 = brain.weights[B2_OFF + j];
        for (i, &hi) in h.iter().enumerate() {
            z2 += brain.weights[W2_OFF + j * HIDDEN_DIM + i] * hi;
        }
        let p = sigmoid(z2).clamp(1e-6, 1.0 - 1e-6);
        let y = target[j];
        bce -= y * p.ln() + (1.0 - y) * (1.0 - p).ln();
        let dz2 = p - y;
        grad[B2_OFF + j] += dz2;
        for (i, &hi) in h.iter().enumerate() {
            let w_idx = W2_OFF + j * HIDDEN_DIM + i;
            grad[w_idx] += dz2 * hi;
            dh[i] += brain.weights[w_idx] * dz2;
        }
    }

    for (i, &hi) in h.iter().enumerate() {
        let dz1 = dh[i] * (1.0 - hi * hi);
        grad[B1_OFF + i] += dz1;
        for (k, &xk) in obs.iter().enumerate() {
            grad[i * INPUT_DIM + k] += dz1 * xk;
        }
    }
    bce
}

/// Canonical preset `.apr` brain slugs shipped in `site/assets/games-apr/`.
pub const GAME_BRAIN_SLUGS: [&str; 4] = [
    "game-hunter",
    "game-stalker",
    "game-dodger",
    "game-baseline",
];

fn build_policy(
    w1: [[f32; INPUT_DIM]; HIDDEN_DIM],
    b1: [f32; HIDDEN_DIM],
    w2: [[f32; HIDDEN_DIM]; OUTPUT_DIM],
    b2: [f32; OUTPUT_DIM],
) -> PolicyMlp {
    let mut weights = [0.0f32; POLICY_WEIGHT_COUNT];
    for (i, row) in w1.iter().enumerate() {
        for (k, &v) in row.iter().enumerate() {
            weights[i * INPUT_DIM + k] = v;
        }
    }
    weights[B1_OFF..W2_OFF].copy_from_slice(&b1);
    for (j, row) in w2.iter().enumerate() {
        for (i, &v) in row.iter().enumerate() {
            weights[W2_OFF + j * HIDDEN_DIM + i] = v;
        }
    }
    weights[B2_OFF..].copy_from_slice(&b2);
    PolicyMlp { weights }
}

/// Construct one of the 4 deterministic preset `PolicyMlp` brains.
pub fn preset_brain(slug: &str) -> PolicyMlp {
    match slug {
        "game-stalker" => build_policy(
            [
                [3.2, 0.0, 0.0, 0.0, 0.0, 0.0],
                [-3.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                [0.0, 3.8, 0.0, 0.0, 0.0, 0.0],
                [0.0, -3.8, 0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 0.8, 0.5, 0.0],
                [0.0, 0.0, 0.0, -0.8, 0.5, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 4.0],
                [0.0, 0.0, 1.5, 0.0, 0.0, 0.0],
            ],
            [0.4, -0.2, 0.0, 0.0, -0.4, -0.4, -0.4, 0.0],
            [
                [2.8, -1.8, -0.4, -0.4, 0.0, 0.0, 0.0, 0.8],
                [-2.2, 2.6, -1.0, 3.4, 0.5, -0.5, 0.0, 0.0],
                [-0.8, -0.8, 3.4, -1.0, -0.5, 0.5, 0.0, 0.0],
                [0.4, -0.6, -0.5, -0.5, 0.0, 0.0, 4.2, 0.0],
            ],
            [0.5, -0.5, -0.5, -0.8],
        ),
        "game-dodger" => build_policy(
            [
                [2.2, 0.0, 0.0, 0.0, -1.2, 0.0],
                [-2.4, 0.0, 0.0, 0.0, 0.0, 0.0],
                [0.0, 2.5, 0.0, 0.0, 0.0, 0.0],
                [0.0, -2.5, 0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 3.5, 2.2, 0.0],
                [0.0, 0.0, 0.0, -3.5, 2.2, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 3.2],
                [0.0, 0.0, 0.0, 0.0, 3.0, 0.0],
            ],
            [0.2, -0.2, 0.0, 0.0, -0.8, -0.8, -0.6, -1.0],
            [
                [2.4, -1.5, 0.0, 0.0, 0.2, 0.2, 0.0, 1.4],
                [-1.8, 2.2, -0.6, 2.4, 3.2, -2.2, 0.0, 0.0],
                [-0.6, -0.6, 2.4, -0.6, -2.2, 3.2, 0.0, 0.0],
                [0.0, 0.0, -0.4, -0.4, 0.0, 0.0, 3.6, 0.0],
            ],
            [0.2, -0.7, -0.7, -1.0],
        ),
        "game-hunter" => build_policy(
            [
                [3.4, 0.0, 0.0, 0.0, -0.4, 0.0],
                [-3.4, 0.0, 0.0, 0.0, 0.0, 0.0],
                [0.0, 3.6, 0.0, 0.0, 0.0, 0.0],
                [0.0, -3.6, 0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 2.8, 1.8, 0.0],
                [0.0, 0.0, 0.0, -2.8, 1.8, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 4.2],
                [0.0, 0.0, 1.2, 0.0, 1.4, 0.0],
            ],
            [0.3, -0.1, 0.0, 0.0, -0.7, -0.7, -0.3, -0.4],
            [
                [3.0, -2.0, -0.2, -0.2, 0.1, 0.1, 0.0, 0.8],
                [-2.0, 3.0, -0.8, 3.2, 2.2, -1.4, 0.0, 0.0],
                [-0.6, -0.6, 3.2, -0.8, -1.4, 2.2, 0.0, 0.0],
                [0.2, -0.4, -0.3, -0.3, 0.0, 0.0, 4.4, 0.0],
            ],
            [0.35, -0.6, -0.6, -0.9],
        ),
        _ => {
            // `game-baseline`: weak, low-gain starter policy designed for live ES/SGD improvement.
            let mut rng = Xorshift64::new(0x4741_4d45_4241_5345);
            let mut weights = [0.0f32; POLICY_WEIGHT_COUNT];
            for w in &mut weights {
                *w = rng.next_signed() * 0.25;
            }
            PolicyMlp { weights }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 56+ byte two-block padding branch
        let two = hex_encode(&sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
        ));
        assert_eq!(
            two,
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert!(is_valid_sha256_hex(&two));
        assert!(!is_valid_sha256_hex("short"));
    }

    #[test]
    fn apr1_encode_decode_roundtrip_and_tamper_checks() {
        for slug in GAME_BRAIN_SLUGS {
            let brain = preset_brain(slug);
            let blob = brain.encode_apr();
            assert_eq!(blob.len(), APR_TOTAL_LEN);
            assert_eq!(&blob[0..4], b"APR1");
            assert_eq!(blob[4], 1);
            assert_eq!(blob[5], 12);
            assert_eq!(blob[6], 0);
            assert_eq!(blob[7], 0);
            assert_eq!(&blob[8..12], &368u32.to_le_bytes());

            let sha = brain.file_sha256_hex();
            let decoded = PolicyMlp::decode_apr(&blob, Some(&sha)).expect("valid apr");
            assert_eq!(decoded, brain);

            let act = brain.act_binary(&[0.9, 0.2, 0.4, 0.0, 0.1, 1.0]);
            assert_eq!(act.len(), 4);
        }

        let mut blob = preset_brain("game-hunter").encode_apr();
        assert!(PolicyMlp::decode_apr(&blob, Some("bad")).is_err());
        assert!(PolicyMlp::decode_apr(&blob, Some(&"0".repeat(64))).is_err());
        assert!(PolicyMlp::decode_apr(&blob[..10], None).is_err());

        let mut bad_magic = blob.clone();
        bad_magic[0] = b'X';
        assert!(PolicyMlp::decode_apr(&bad_magic, None).is_err());

        let mut bad_ver = blob.clone();
        bad_ver[4] = 9;
        assert!(PolicyMlp::decode_apr(&bad_ver, None).is_err());

        let mut bad_kind = blob.clone();
        bad_kind[5] = 3;
        assert!(PolicyMlp::decode_apr(&bad_kind, None).is_err());

        let mut bad_len = blob.clone();
        bad_len[8] = 10;
        assert!(PolicyMlp::decode_apr(&bad_len, None).is_err());

        blob[APR_TOTAL_LEN - 1] ^= 0x01;
        assert!(PolicyMlp::decode_apr(&blob, None).is_err());

        // Non-finite weight with matching payload hash must still fail decoding.
        let mut nan_brain = preset_brain("game-baseline");
        nan_brain.weights[0] = f32::NAN;
        let mut nan_blob = nan_brain.encode_apr();
        let mut nan_payload = nan_blob[APR_HEADER_LEN..].to_vec();
        nan_payload[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
        let nan_hash = sha256(&nan_payload);
        nan_blob[12..44].copy_from_slice(&nan_hash);
        nan_blob[APR_HEADER_LEN..].copy_from_slice(&nan_payload);
        assert!(PolicyMlp::decode_apr(&nan_blob, None).is_err());
    }

    #[test]
    fn imitation_ring_buffer_trains_deterministically() {
        let mut buf = ImitationBuffer::default();
        assert!(buf.is_empty());
        let mut b = preset_brain("game-baseline");
        assert_eq!(buf.train_sgd_epochs(&mut b, 20, 0.35), 0.0);

        for i in 0..300 {
            let obs = [
                if i % 2 == 0 { 0.9 } else { -0.9 },
                0.0,
                0.5,
                0.0,
                0.0,
                if i % 2 == 0 { 1.0 } else { -1.0 },
            ];
            let act = [i % 2 == 0, i % 2 == 1, false, i % 2 == 0];
            buf.push(obs, act);
        }
        assert_eq!(buf.len(), IMITATION_CAP);
        let loss1 = buf.train_sgd_epochs(&mut b, 20, 0.5);
        assert!(loss1.is_finite() && loss1 < 0.2, "loss1={loss1}");
        assert!(b.act_binary(&[0.9, 0.0, 0.5, 0.0, 0.0, 1.0])[0]);
        assert!(b.act_binary(&[-0.9, 0.0, 0.5, 0.0, 0.0, -1.0])[1]);
        buf.clear();
        assert_eq!(buf.len(), 0);
        let mut rng = Xorshift64::new(0);
        assert!(rng.next_approx_normal().is_finite());
    }
}

#[cfg(test)]
mod act_binary_threshold_tests {
    use super::*;

    #[test]
    fn act_binary_thresholds_each_channel_strictly_above_half() {
        // All weights zero: hidden activations are tanh(0) = 0, so each channel is sigmoid(bias).
        // sigmoid(0.08) ~ 0.520 (true), sigmoid(-0.08) ~ 0.480 (false), sigmoid(0.0) = 0.5 exactly (false: strict > 0.5).
        let mut weights = [0.0f32; POLICY_WEIGHT_COUNT];
        weights[B2_OFF] = 0.08;
        weights[B2_OFF + 1] = -0.08;
        weights[B2_OFF + 2] = 0.0;
        weights[B2_OFF + 3] = 0.08;
        let brain = PolicyMlp { weights };
        let obs = [0.5f32; INPUT_DIM];
        assert_eq!(brain.act_binary(&obs), [true, false, false, true]);
    }
}
