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
}

impl ModelKind {
    pub fn from_u8(v: u8) -> Result<Self, AprError> {
        match v {
            1 => Ok(Self::OlsLinear),
            2 => Ok(Self::KMeansLloyd),
            3 => Ok(Self::TinyMlp),
            _ => Err(AprError::UnknownModelKind(v)),
        }
    }

    pub fn from_slug(slug: &str) -> Result<Self, AprError> {
        match slug {
            "ols-regression" => Ok(Self::OlsLinear),
            "kmeans-lloyd" => Ok(Self::KMeansLloyd),
            "mlp-classifier" => Ok(Self::TinyMlp),
            _ => Err(AprError::UnknownModelSlug),
        }
    }
}

/// Decoded `APR1` envelope header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AprHeader {
    pub version: u8,
    pub model_kind: ModelKind,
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

/// Encode a payload into an `APR1` binary blob with computed `payload_sha256`.
pub fn encode_apr(kind: ModelKind, payload: &[u8]) -> Vec<u8> {
    let hash = sha256(payload);
    let mut out = Vec::with_capacity(APR_HEADER_LEN + payload.len());
    out.extend_from_slice(&APR_MAGIC);
    out.push(APR_VERSION);
    out.push(kind as u8);
    out.extend_from_slice(&[0u8, 0u8]);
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

    pub fn read_u32(&mut self) -> Result<u32, AprError> {
        let slice = self.take(4)?;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    pub fn read_f32(&mut self) -> Result<f32, AprError> {
        let slice = self.take(4)?;
        let val = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
        if !val.is_finite() {
            return Err(AprError::InvalidModelData);
        }
        Ok(val)
    }

    pub fn read_f32_vec(&mut self, len: usize) -> Result<Vec<f32>, AprError> {
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.read_f32()?);
        }
        Ok(out)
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

pub fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn push_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip() {
        let payload = b"hello apr1 payload";
        let blob = encode_apr(ModelKind::OlsLinear, payload);
        let file_hash = hex_encode(&sha256(&blob));
        let (hdr, decoded) = decode_apr(&blob, Some(&file_hash)).expect("valid blob");
        assert_eq!(hdr.version, 1);
        assert_eq!(hdr.model_kind, ModelKind::OlsLinear);
        assert_eq!(hdr.payload_len as usize, payload.len());
        assert_eq!(decoded, payload);
    }

    #[test]
    fn rejects_tampered_payload() {
        let mut blob = encode_apr(ModelKind::KMeansLloyd, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert_eq!(decode_apr(&blob, None), Err(AprError::PayloadHashMismatch));
    }

    #[test]
    fn rejects_bad_file_sha256() {
        let blob = encode_apr(ModelKind::TinyMlp, &[9, 8, 7, 6]);
        let bad = "0000000000000000000000000000000000000000000000000000000000000000";
        assert_eq!(
            decode_apr(&blob, Some(bad)),
            Err(AprError::FileHashMismatch)
        );
    }

    #[test]
    fn rejects_bad_magic_and_short_blob() {
        assert_eq!(decode_apr(&[0u8; 10], None), Err(AprError::TooShort));
        let mut blob = encode_apr(ModelKind::OlsLinear, &[1, 2, 3, 4]);
        blob[0] = b'X';
        assert_eq!(decode_apr(&blob, None), Err(AprError::BadMagic));
    }

    #[test]
    fn rejects_empty_and_malformed_file_sha256() {
        let blob = encode_apr(ModelKind::OlsLinear, &[1, 2, 3, 4]);
        assert_eq!(decode_apr(&blob, Some("")), Err(AprError::FileHashMismatch));
        assert_eq!(
            decode_apr(&blob, Some("   ")),
            Err(AprError::FileHashMismatch)
        );
        assert_eq!(
            decode_apr(&blob, Some("abcd")),
            Err(AprError::FileHashMismatch)
        );
        let non_hex = "g".repeat(64);
        assert_eq!(
            decode_apr(&blob, Some(&non_hex)),
            Err(AprError::FileHashMismatch)
        );
    }

    #[test]
    fn payload_reader_rejects_trailing_bytes() {
        let mut r = PayloadReader::new(&[1, 0, 0, 0, 99]);
        assert_eq!(r.read_u32(), Ok(1));
        assert_eq!(r.finish(), Err(AprError::TrailingBytes));
    }
}
