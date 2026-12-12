//! Compact `APR1` (`ModelKind::PolicyMlp = 12`) binary codec, pure-Rust SHA-256, and `6 -> 8 tanh -> 4 sigmoid` MLP.

pub const APR_MAGIC: [u8; 4] = *b"APR1";
pub const APR_VERSION: u8 = 1;
pub const APR_HEADER_LEN: usize = 44;
pub const MODEL_KIND_POLICY_MLP: u8 = 12;
pub const INPUT_DIM: usize = 6;
pub const HIDDEN_DIM: usize = 8;
pub const OUTPUT_DIM: usize = 4;
pub const POLICY_WEIGHT_COUNT: usize = 92;
pub const POLICY_PAYLOAD_LEN: usize = POLICY_WEIGHT_COUNT * 4;
pub const APR_TOTAL_LEN: usize = APR_HEADER_LEN + POLICY_PAYLOAD_LEN;

const W1_LEN: usize = INPUT_DIM * HIDDEN_DIM;
const B1_OFF: usize = W1_LEN;
const W2_OFF: usize = B1_OFF + HIDDEN_DIM;
pub const B2_OFF: usize = W2_OFF + HIDDEN_DIM * OUTPUT_DIM;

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

/// Encode raw bytes into lowercase ASCII hexadecimal without `core::fmt`.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Return true iff `s` is an exact 64-character ASCII hex digest.
pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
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
    /// Construct a `PolicyMlp` from explicit layer weight matrices and biases.
    pub fn from_layers(
        w1: [[f32; INPUT_DIM]; HIDDEN_DIM],
        b1: [f32; HIDDEN_DIM],
        w2: [[f32; HIDDEN_DIM]; OUTPUT_DIM],
        b2: [f32; OUTPUT_DIM],
    ) -> Self {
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
        Self { weights }
    }

    fn hidden_activations(&self, obs: &[f32; INPUT_DIM]) -> [f32; HIDDEN_DIM] {
        let mut hidden = [0.0f32; HIDDEN_DIM];
        for (i, slot) in hidden.iter_mut().enumerate() {
            let mut acc = self.weights[B1_OFF + i];
            for (k, &x) in obs.iter().enumerate() {
                acc += self.weights[i * INPUT_DIM + k] * x;
            }
            *slot = 2.0 * sigmoid(2.0 * acc) - 1.0;
        }
        hidden
    }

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

fn validate_apr_prefix(bytes: &[u8]) -> Result<(), &'static str> {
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
    Ok(())
}

fn validate_apr_header(bytes: &[u8]) -> Result<&[u8], &'static str> {
    validate_apr_prefix(bytes)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_and_apr1_roundtrip_and_tamper_fail() {
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let two = hex_encode(&sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
        ));
        assert_eq!(
            two,
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert!(is_valid_sha256_hex(&two));
        assert!(!is_valid_sha256_hex("short"));

        let mut brain = PolicyMlp::from_layers(
            [[1.0; INPUT_DIM]; HIDDEN_DIM],
            [0.1; HIDDEN_DIM],
            [[0.2; HIDDEN_DIM]; OUTPUT_DIM],
            [0.05; OUTPUT_DIM],
        );
        let probs = brain.forward(&[0.5, -0.5, 1.0, 0.0, -1.0, 0.25]);
        assert!(probs.iter().all(|&p| (0.0..=1.0).contains(&p)));

        let blob = brain.encode_apr();
        assert_eq!(blob.len(), APR_TOTAL_LEN);
        let sha = brain.file_sha256_hex();
        let decoded = PolicyMlp::decode_apr(&blob, Some(&sha)).expect("valid apr1");
        assert_eq!(decoded, brain);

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

        let mut bad_payload = blob.clone();
        bad_payload[APR_TOTAL_LEN - 1] ^= 0x01;
        assert!(PolicyMlp::decode_apr(&bad_payload, None).is_err());

        brain.weights[0] = f32::NAN;
        let mut nan_blob = brain.encode_apr();
        let mut nan_payload = nan_blob[APR_HEADER_LEN..].to_vec();
        nan_payload[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
        let nan_hash = sha256(&nan_payload);
        nan_blob[12..44].copy_from_slice(&nan_hash);
        nan_blob[APR_HEADER_LEN..].copy_from_slice(&nan_payload);
        assert!(PolicyMlp::decode_apr(&nan_blob, None).is_err());
    }
}

#[cfg(test)]
mod sigmoid_lower_cap_pin {
    use super::*;

    const TOL: f32 = 1e-20;

    #[test]
    fn sigmoid_at_minus_30_equals_one_over_one_plus_exp_30() {
        let expected = 1.0 / (1.0 + 30.0_f32.exp());
        assert!((sigmoid(-30.0) - expected).abs() < TOL);
    }

    #[test]
    fn sigmoid_at_minus_31_equals_sigmoid_at_minus_30() {
        assert!((sigmoid(-31.0) - sigmoid(-30.0)).abs() < TOL);
    }

    #[test]
    fn sigmoid_at_minus_29_is_greater_than_sigmoid_at_minus_30() {
        assert!(sigmoid(-29.0) > sigmoid(-30.0));
    }
}
