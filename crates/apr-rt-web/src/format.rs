//! Self-contained `APR1` binary model format with SHA-256 payload integrity.

use std::fmt;

use crate::sha256::{hex_encode, sha256};

/// Return true iff `s` is an exact 64-character ASCII hexadecimal SHA-256 digest.
pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub const APR_MAGIC: [u8; 4] = *b"APR1";
pub const APR_VERSION: u8 = 1;
pub const APR_HEADER_LEN: usize = 44;

/// Supported model architectures in `APR1` blobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ModelKind {
    OlsLinear = 1,
    KMeansLloyd = 2,
    TinyMlp = 3,
    Linear1D = 4,
    Linear2D = 5,
    TreeEnsemble = 6,
    ClusterManifold = 7,
    NeuralNet = 8,
    TimeSeries = 9,
    Bayesian = 10,
    NlpSparse = 11,
}

/// Catalog entry mapping a canonical model slug to its `APR1` `(ModelKind, variant)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    pub slug: &'static str,
    pub kind: ModelKind,
    pub variant: u8,
}

/// Complete 55-model Sovereign AI Stack `.apr` catalog mapping.
pub const MODEL_CATALOG: &[ModelSpec] = &[
    // Linear & Generalized Linear (10)
    ModelSpec {
        slug: "ols-regression",
        kind: ModelKind::OlsLinear,
        variant: 0,
    },
    ModelSpec {
        slug: "ridge-regression",
        kind: ModelKind::Linear1D,
        variant: 0,
    },
    ModelSpec {
        slug: "lasso-regression",
        kind: ModelKind::Linear1D,
        variant: 1,
    },
    ModelSpec {
        slug: "elastic-net",
        kind: ModelKind::Linear1D,
        variant: 2,
    },
    ModelSpec {
        slug: "logistic-regression",
        kind: ModelKind::Linear2D,
        variant: 0,
    },
    ModelSpec {
        slug: "softmax-classifier",
        kind: ModelKind::Linear2D,
        variant: 1,
    },
    ModelSpec {
        slug: "poisson-glm",
        kind: ModelKind::Linear1D,
        variant: 3,
    },
    ModelSpec {
        slug: "quantile-regression",
        kind: ModelKind::Linear1D,
        variant: 4,
    },
    ModelSpec {
        slug: "huber-regressor",
        kind: ModelKind::Linear1D,
        variant: 5,
    },
    ModelSpec {
        slug: "ransac-regressor",
        kind: ModelKind::Linear1D,
        variant: 6,
    },
    // Trees & Ensembles (8)
    ModelSpec {
        slug: "cart-decision-tree",
        kind: ModelKind::TreeEnsemble,
        variant: 0,
    },
    ModelSpec {
        slug: "random-forest",
        kind: ModelKind::TreeEnsemble,
        variant: 1,
    },
    ModelSpec {
        slug: "extra-trees",
        kind: ModelKind::TreeEnsemble,
        variant: 2,
    },
    ModelSpec {
        slug: "gradient-boosting",
        kind: ModelKind::TreeEnsemble,
        variant: 3,
    },
    ModelSpec {
        slug: "hist-gbm",
        kind: ModelKind::TreeEnsemble,
        variant: 4,
    },
    ModelSpec {
        slug: "adaboost-samme",
        kind: ModelKind::TreeEnsemble,
        variant: 5,
    },
    ModelSpec {
        slug: "isolation-forest",
        kind: ModelKind::TreeEnsemble,
        variant: 6,
    },
    ModelSpec {
        slug: "quantile-forest",
        kind: ModelKind::TreeEnsemble,
        variant: 7,
    },
    // Clustering & Manifold (10)
    ModelSpec {
        slug: "kmeans-lloyd",
        kind: ModelKind::KMeansLloyd,
        variant: 0,
    },
    ModelSpec {
        slug: "kmeans-plusplus",
        kind: ModelKind::ClusterManifold,
        variant: 0,
    },
    ModelSpec {
        slug: "dbscan-density",
        kind: ModelKind::ClusterManifold,
        variant: 1,
    },
    ModelSpec {
        slug: "hdbscan-hierarchy",
        kind: ModelKind::ClusterManifold,
        variant: 2,
    },
    ModelSpec {
        slug: "hierarchical-ward",
        kind: ModelKind::ClusterManifold,
        variant: 3,
    },
    ModelSpec {
        slug: "gaussian-mixture",
        kind: ModelKind::ClusterManifold,
        variant: 4,
    },
    ModelSpec {
        slug: "spectral-clustering",
        kind: ModelKind::ClusterManifold,
        variant: 5,
    },
    ModelSpec {
        slug: "pca-projection",
        kind: ModelKind::ClusterManifold,
        variant: 6,
    },
    ModelSpec {
        slug: "truncated-svd",
        kind: ModelKind::ClusterManifold,
        variant: 7,
    },
    ModelSpec {
        slug: "umap-manifold",
        kind: ModelKind::ClusterManifold,
        variant: 8,
    },
    // Neural & Transformer (9)
    ModelSpec {
        slug: "mlp-classifier",
        kind: ModelKind::TinyMlp,
        variant: 0,
    },
    ModelSpec {
        slug: "cnn-mnist",
        kind: ModelKind::NeuralNet,
        variant: 0,
    },
    ModelSpec {
        slug: "tiny-transformer",
        kind: ModelKind::NeuralNet,
        variant: 1,
    },
    ModelSpec {
        slug: "lora-adapter",
        kind: ModelKind::NeuralNet,
        variant: 2,
    },
    ModelSpec {
        slug: "qwen25-coder-q4k",
        kind: ModelKind::NeuralNet,
        variant: 3,
    },
    ModelSpec {
        slug: "llama-32-q8",
        kind: ModelKind::NeuralNet,
        variant: 4,
    },
    ModelSpec {
        slug: "whisper-tiny-asr",
        kind: ModelKind::NeuralNet,
        variant: 5,
    },
    ModelSpec {
        slug: "bpe-tokenizer",
        kind: ModelKind::NeuralNet,
        variant: 6,
    },
    ModelSpec {
        slug: "dense-embedding",
        kind: ModelKind::NeuralNet,
        variant: 7,
    },
    // Time Series & Signal (6)
    ModelSpec {
        slug: "arima-forecaster",
        kind: ModelKind::TimeSeries,
        variant: 0,
    },
    ModelSpec {
        slug: "holt-winters-ets",
        kind: ModelKind::TimeSeries,
        variant: 1,
    },
    ModelSpec {
        slug: "kalman-filter",
        kind: ModelKind::TimeSeries,
        variant: 2,
    },
    ModelSpec {
        slug: "fft-spectral",
        kind: ModelKind::TimeSeries,
        variant: 3,
    },
    ModelSpec {
        slug: "brown-noise-synth",
        kind: ModelKind::TimeSeries,
        variant: 4,
    },
    ModelSpec {
        slug: "wavelet-denoiser",
        kind: ModelKind::TimeSeries,
        variant: 5,
    },
    // Probabilistic & Bayesian (6)
    ModelSpec {
        slug: "gaussian-naive-bayes",
        kind: ModelKind::Bayesian,
        variant: 0,
    },
    ModelSpec {
        slug: "gaussian-process",
        kind: ModelKind::Bayesian,
        variant: 1,
    },
    ModelSpec {
        slug: "thompson-sampling",
        kind: ModelKind::Bayesian,
        variant: 2,
    },
    ModelSpec {
        slug: "ucb1-bandit",
        kind: ModelKind::Bayesian,
        variant: 3,
    },
    ModelSpec {
        slug: "hmm-viterbi",
        kind: ModelKind::Bayesian,
        variant: 4,
    },
    ModelSpec {
        slug: "mcmc-metropolis",
        kind: ModelKind::Bayesian,
        variant: 5,
    },
    // NLP & Shell ML (6)
    ModelSpec {
        slug: "sentiment-classifier",
        kind: ModelKind::NlpSparse,
        variant: 0,
    },
    ModelSpec {
        slug: "tfidf-search",
        kind: ModelKind::NlpSparse,
        variant: 1,
    },
    ModelSpec {
        slug: "bm25-ranker",
        kind: ModelKind::NlpSparse,
        variant: 2,
    },
    ModelSpec {
        slug: "shell-command-predictor",
        kind: ModelKind::NlpSparse,
        variant: 3,
    },
    ModelSpec {
        slug: "ner-sequence-tagger",
        kind: ModelKind::NlpSparse,
        variant: 4,
    },
    ModelSpec {
        slug: "ngram-language-model",
        kind: ModelKind::NlpSparse,
        variant: 5,
    },
];

impl ModelKind {
    /// Decode a wire `u8` tag into `ModelKind`.
    pub fn from_u8(v: u8) -> Result<Self, AprError> {
        const KINDS: [ModelKind; 11] = [
            ModelKind::OlsLinear,
            ModelKind::KMeansLloyd,
            ModelKind::TinyMlp,
            ModelKind::Linear1D,
            ModelKind::Linear2D,
            ModelKind::TreeEnsemble,
            ModelKind::ClusterManifold,
            ModelKind::NeuralNet,
            ModelKind::TimeSeries,
            ModelKind::Bayesian,
            ModelKind::NlpSparse,
        ];
        v.checked_sub(1)
            .and_then(|i| KINDS.get(i as usize).copied())
            .ok_or(AprError::UnknownModelKind(v))
    }

    /// Look up the full `(ModelKind, variant)` specification for any of the 55 slugs.
    pub fn spec_from_slug(slug: &str) -> Result<ModelSpec, AprError> {
        MODEL_CATALOG
            .iter()
            .copied()
            .find(|s| s.slug == slug)
            .ok_or(AprError::UnknownModelSlug)
    }

    /// Look up the `ModelKind` for a canonical model slug.
    pub fn from_slug(slug: &str) -> Result<Self, AprError> {
        Self::spec_from_slug(slug).map(|s| s.kind)
    }
}

/// Decoded `APR1` envelope header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AprHeader {
    pub version: u8,
    pub model_kind: ModelKind,
    pub variant: u8,
    pub payload_len: u32,
    pub payload_sha256: [u8; 32],
}

/// Errors returned while validating or decoding an `.apr` blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AprError {
    TooShort,
    BadMagic,
    UnsupportedVersion(u8),
    UnknownModelKind(u8),
    VariantMismatch { expected: u8, actual: u8 },
    UnknownModelSlug,
    LengthMismatch { expected: usize, actual: usize },
    PayloadHashMismatch,
    FileHashMismatch,
    UnexpectedEof,
    TrailingBytes,
    InvalidModelData,
}

impl AprError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TooShort => "APR1 error: blob shorter than 44-byte header",
            Self::BadMagic => "APR1 error: invalid magic bytes",
            Self::UnsupportedVersion(_) => "APR1 error: unsupported version",
            Self::UnknownModelKind(_) => "APR1 error: unknown model_kind",
            Self::VariantMismatch { .. } => "APR1 error: model variant mismatch",
            Self::UnknownModelSlug => "APR1 error: unknown data-apr-model slug",
            Self::LengthMismatch { .. } => "APR1 error: payload_len mismatch",
            Self::PayloadHashMismatch => "APR1 error: payload SHA-256 verification failed",
            Self::FileHashMismatch => "APR1 error: full-file SHA-256 verification failed",
            Self::UnexpectedEof => "APR1 error: unexpected end of payload",
            Self::TrailingBytes => "APR1 error: unexpected trailing bytes in payload",
            Self::InvalidModelData => "APR1 error: invalid model weights or counts",
        }
    }
}

impl fmt::Display for AprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for AprError {}

/// Encode a payload into an `APR1` binary blob with `variant = 0`.
pub fn encode_apr(kind: ModelKind, payload: &[u8]) -> Vec<u8> {
    encode_apr_variant(kind, 0, payload)
}

/// Encode a payload into an `APR1` binary blob with explicit `variant` byte and `payload_sha256`.
pub fn encode_apr_variant(kind: ModelKind, variant: u8, payload: &[u8]) -> Vec<u8> {
    let hash = sha256(payload);
    let mut out = Vec::with_capacity(APR_HEADER_LEN + payload.len());
    out.extend_from_slice(&APR_MAGIC);
    out.push(APR_VERSION);
    out.push(kind as u8);
    out.push(variant);
    out.push(0u8);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&hash);
    out.extend_from_slice(payload);
    out
}

fn verify_file_sha256(bytes: &[u8], expected_file_sha256: Option<&str>) -> Result<(), AprError> {
    let Some(expected_hex) = expected_file_sha256 else {
        return Ok(());
    };
    let trimmed = expected_hex.trim();
    if !is_valid_sha256_hex(trimmed) {
        return Err(AprError::FileHashMismatch);
    }
    let actual_hex = hex_encode(&sha256(bytes));
    if !actual_hex.eq_ignore_ascii_case(trimmed) {
        return Err(AprError::FileHashMismatch);
    }
    Ok(())
}

/// Verify optional full-file SHA-256 hex digest, then parse & verify `APR1` header and `payload_sha256`.
pub fn decode_apr<'a>(
    bytes: &'a [u8],
    expected_file_sha256: Option<&str>,
) -> Result<(AprHeader, &'a [u8]), AprError> {
    verify_file_sha256(bytes, expected_file_sha256)?;

    if bytes.len() < APR_HEADER_LEN {
        return Err(AprError::TooShort);
    }
    if bytes[0..4] != APR_MAGIC {
        return Err(AprError::BadMagic);
    }
    let version = bytes[4];
    if version != APR_VERSION {
        return Err(AprError::UnsupportedVersion(version));
    }
    let model_kind = ModelKind::from_u8(bytes[5])?;
    let variant = bytes[6];
    let payload_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let mut payload_sha256 = [0u8; 32];
    payload_sha256.copy_from_slice(&bytes[12..44]);

    let payload = &bytes[APR_HEADER_LEN..];
    if payload.len() != payload_len as usize {
        return Err(AprError::LengthMismatch {
            expected: payload_len as usize,
            actual: payload.len(),
        });
    }

    if sha256(payload) != payload_sha256 {
        return Err(AprError::PayloadHashMismatch);
    }

    Ok((
        AprHeader {
            version,
            model_kind,
            variant,
            payload_len,
            payload_sha256,
        },
        payload,
    ))
}

/// Little-endian binary reader for `APR1` payloads.
pub struct PayloadReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> PayloadReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn read_u8(&mut self) -> Result<u8, AprError> {
        Ok(self.take(1)?[0])
    }

    pub fn read_u16(&mut self) -> Result<u16, AprError> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    pub fn read_u32(&mut self) -> Result<u32, AprError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    #[inline(never)]
    pub fn read_f32(&mut self) -> Result<f32, AprError> {
        let s = self.take(4)?;
        let val = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        if !val.is_finite() {
            return Err(AprError::InvalidModelData);
        }
        Ok(val)
    }

    #[inline(never)]
    pub fn read_f32_block(&mut self, max: usize) -> Result<Vec<f32>, AprError> {
        let len = self.read_u32()? as usize;
        if len > max {
            return Err(AprError::InvalidModelData);
        }
        self.read_f32_vec(len)
    }

    #[inline(never)]
    pub fn read_pairs(&mut self, min: usize, max: usize) -> Result<Vec<[f32; 2]>, AprError> {
        let len = self.read_u32()? as usize;
        if len < min || len > max {
            return Err(AprError::InvalidModelData);
        }
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push([self.read_f32()?, self.read_f32()?]);
        }
        Ok(out)
    }

    #[inline(never)]
    pub fn read_str_block(&mut self, min: usize, max: usize) -> Result<Vec<String>, AprError> {
        let len = self.read_u32()? as usize;
        if len < min || len > max {
            return Err(AprError::InvalidModelData);
        }
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.read_short_str()?);
        }
        Ok(out)
    }

    #[inline(never)]
    pub fn read_f32_vec(&mut self, len: usize) -> Result<Vec<f32>, AprError> {
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.read_f32()?);
        }
        Ok(out)
    }

    pub fn read_bytes(&mut self, len: usize) -> Result<Vec<u8>, AprError> {
        Ok(self.take(len)?.to_vec())
    }

    pub fn read_short_str(&mut self) -> Result<String, AprError> {
        let len = self.read_u8()? as usize;
        if len > 64 {
            return Err(AprError::InvalidModelData);
        }
        let raw = self.take(len)?;
        std::str::from_utf8(raw)
            .map(str::to_string)
            .map_err(|_| AprError::InvalidModelData)
    }

    pub fn finish(&self) -> Result<(), AprError> {
        if self.pos != self.buf.len() {
            return Err(AprError::TrailingBytes);
        }
        Ok(())
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], AprError> {
        if self.pos.saturating_add(n) > self.buf.len() {
            return Err(AprError::UnexpectedEof);
        }
        let slice = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }
}

pub fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn push_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn push_short_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(64);
    out.push(len as u8);
    out.extend_from_slice(&bytes[..len]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_all_55_unique_slugs() {
        assert_eq!(MODEL_CATALOG.len(), 55);
        let mut seen = std::collections::BTreeSet::new();
        for spec in MODEL_CATALOG {
            assert!(seen.insert(spec.slug), "duplicate slug {}", spec.slug);
            assert_eq!(ModelKind::from_slug(spec.slug), Ok(spec.kind));
            assert_eq!(ModelKind::from_u8(spec.kind as u8), Ok(spec.kind));
        }
        assert_eq!(
            ModelKind::from_slug("does-not-exist"),
            Err(AprError::UnknownModelSlug)
        );
        assert_eq!(ModelKind::from_u8(99), Err(AprError::UnknownModelKind(99)));
    }

    #[test]
    fn encode_decode_roundtrip_and_errors() {
        let payload = b"hello apr1 payload";
        let blob = encode_apr_variant(ModelKind::Linear1D, 4, payload);
        let file_hash = hex_encode(&sha256(&blob));
        let (hdr, decoded) = decode_apr(&blob, Some(&file_hash)).expect("valid blob");
        assert_eq!(hdr.version, 1);
        assert_eq!(hdr.model_kind, ModelKind::Linear1D);
        assert_eq!(hdr.variant, 4);
        assert_eq!(hdr.payload_len as usize, payload.len());
        assert_eq!(decoded, payload);

        let mut bad_ver = blob.clone();
        bad_ver[4] = 9;
        assert_eq!(
            decode_apr(&bad_ver, None),
            Err(AprError::UnsupportedVersion(9))
        );

        let mut bad_len = blob.clone();
        bad_len[8] = 200;
        assert_eq!(
            decode_apr(&bad_len, None),
            Err(AprError::LengthMismatch {
                expected: 200,
                actual: payload.len()
            })
        );
    }

    #[test]
    fn rejects_tampered_payload_and_bad_headers() {
        let mut blob = encode_apr(ModelKind::KMeansLloyd, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert_eq!(decode_apr(&blob, None), Err(AprError::PayloadHashMismatch));

        let bad_hash = "0".repeat(64);
        assert_eq!(
            decode_apr(&blob, Some(&bad_hash)),
            Err(AprError::FileHashMismatch)
        );
        assert_eq!(decode_apr(&blob, Some("")), Err(AprError::FileHashMismatch));
        assert_eq!(
            decode_apr(&blob, Some("abcd")),
            Err(AprError::FileHashMismatch)
        );
        assert_eq!(decode_apr(&[0u8; 10], None), Err(AprError::TooShort));

        let mut bad_magic = encode_apr(ModelKind::OlsLinear, &[1, 2, 3, 4]);
        bad_magic[0] = b'X';
        assert_eq!(decode_apr(&bad_magic, None), Err(AprError::BadMagic));
    }

    #[test]
    fn payload_reader_and_error_display() {
        let mut buf = Vec::new();
        buf.push(7);
        push_u16(&mut buf, 513);
        push_u32(&mut buf, 99);
        push_f32(&mut buf, 1.5);
        push_short_str(&mut buf, "apr");
        buf.extend_from_slice(&[10, 20]);

        let mut r = PayloadReader::new(&buf);
        assert_eq!(r.read_u8(), Ok(7));
        assert_eq!(r.read_u16(), Ok(513));
        assert_eq!(r.read_u32(), Ok(99));
        assert_eq!(r.read_f32(), Ok(1.5));
        assert_eq!(r.read_short_str().as_deref(), Ok("apr"));
        assert_eq!(r.read_bytes(2), Ok(vec![10, 20]));
        assert_eq!(r.finish(), Ok(()));

        let mut r_trail = PayloadReader::new(&[1, 0, 0, 0, 99]);
        assert_eq!(r_trail.read_u32(), Ok(1));
        assert_eq!(r_trail.finish(), Err(AprError::TrailingBytes));
        assert_eq!(r_trail.read_u8(), Ok(99));
        assert_eq!(r_trail.read_u8(), Err(AprError::UnexpectedEof));

        let mut bad_f = Vec::new();
        push_f32(&mut bad_f, f32::NAN);
        assert_eq!(
            PayloadReader::new(&bad_f).read_f32(),
            Err(AprError::InvalidModelData)
        );

        let mut bad_s = vec![65u8; 66];
        assert_eq!(
            PayloadReader::new(&bad_s).read_short_str(),
            Err(AprError::InvalidModelData)
        );
        bad_s[0] = 2;
        bad_s[1] = 0xff;
        bad_s[2] = 0xfe;
        assert_eq!(
            PayloadReader::new(&bad_s).read_short_str(),
            Err(AprError::InvalidModelData)
        );

        for err in [
            AprError::TooShort,
            AprError::BadMagic,
            AprError::UnsupportedVersion(2),
            AprError::UnknownModelKind(99),
            AprError::VariantMismatch {
                expected: 0,
                actual: 1,
            },
            AprError::UnknownModelSlug,
            AprError::LengthMismatch {
                expected: 1,
                actual: 2,
            },
            AprError::PayloadHashMismatch,
            AprError::FileHashMismatch,
            AprError::UnexpectedEof,
            AprError::TrailingBytes,
            AprError::InvalidModelData,
        ] {
            assert!(!err.to_string().is_empty());
        }
    }
}

#[cfg(test)]
mod short_str_and_sha_hex_boundary_pins {
    use super::*;

    #[test]
    fn sha_hex_is_exactly_64_ascii_hex_any_case() {
        assert!(is_valid_sha256_hex(&"ABCDEF0123456789".repeat(4)));
        assert!(!is_valid_sha256_hex(&"a".repeat(63)));
        assert!(!is_valid_sha256_hex(&"a".repeat(65)));
        assert!(!is_valid_sha256_hex(&format!("g{}", "a".repeat(63))));
        assert!(!is_valid_sha256_hex(
            &("a".repeat(31) + " " + &"a".repeat(32))
        ));
    }

    #[test]
    fn push_short_str_caps_at_64_and_read_accepts_64() {
        let mut out = Vec::new();
        push_short_str(&mut out, &"x".repeat(70));
        assert_eq!(out.len(), 65);
        assert_eq!(out[0], 64);
        assert_eq!(
            PayloadReader::new(&out).read_short_str(),
            Ok("x".repeat(64))
        );

        let mut full = vec![64u8];
        full.extend_from_slice(&[b'y'; 64]);
        let mut reader = PayloadReader::new(&full);
        assert_eq!(reader.read_short_str(), Ok("y".repeat(64)));
        assert_eq!(reader.finish(), Ok(()));
    }
}

#[cfg(test)]
mod payload_block_inclusive_bound_pins {
    use super::*;
    #[test]
    fn f32_and_str_blocks_accept_max_and_reject_one_past() {
        let mut f = Vec::new();
        push_u32(&mut f, 2);
        push_f32(&mut f, 1.0);
        push_f32(&mut f, 2.0);
        assert_eq!(PayloadReader::new(&f).read_f32_block(2), Ok(vec![1.0, 2.0]));
        f[0] = 3;
        assert_eq!(
            PayloadReader::new(&f).read_f32_block(2),
            Err(AprError::InvalidModelData)
        );
        let mut s = Vec::new();
        push_u32(&mut s, 2);
        s.extend_from_slice(&[1, b'a', 1, b'b']);
        assert_eq!(
            PayloadReader::new(&s).read_str_block(1, 2),
            Ok(vec!["a".into(), "b".into()])
        );
        s[0] = 3;
        assert_eq!(
            PayloadReader::new(&s).read_str_block(1, 2),
            Err(AprError::InvalidModelData)
        );
    }
}
#[cfg(test)]
mod read_pairs_length_bound_pins {
    use super::*;

    #[test]
    fn read_pairs_accepts_min_and_max_and_rejects_outside() {
        let err = |b: &[u8]| PayloadReader::new(b).read_pairs(1, 3).err();
        let mut blob = Vec::new();
        push_u32(&mut blob, 0);
        assert_eq!(err(&blob), Some(AprError::InvalidModelData));
        blob[0] = 4;
        assert_eq!(err(&blob), Some(AprError::InvalidModelData));
        blob[0] = 1;
        push_f32(&mut blob, 5.0);
        push_f32(&mut blob, 6.0);
        let pairs = PayloadReader::new(&blob).read_pairs(1, 3).expect("min");
        assert!((pairs[0][0] - 5.0).abs() < 1e-6 && (pairs[0][1] - 6.0).abs() < 1e-6);
        blob[0] = 3;
        for v in [1.0, 2.0, 3.0, 4.0] {
            push_f32(&mut blob, v);
        }
        let pairs = PayloadReader::new(&blob).read_pairs(1, 3).expect("max");
        assert_eq!(pairs.len(), 3);
    }
}
