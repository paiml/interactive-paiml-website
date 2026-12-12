//! Standards-compliant fast-start ISO-BMFF (`.mp4`) H.264 muxer.
//!
//! Produces deterministic byte output (`creation_time = 0`, `modification_time = 0`)
//! with `ftyp -> moov -> mdat` box ordering for immediate streaming/seeking:
//! - `mvhd.timescale = 1000` (milliseconds), `mdhd.timescale = 90000` (90 kHz MPEG clock)
//! - `tkhd` identity matrix + 16.16 fixed-point `width << 16` / `height << 16`
//! - `vmhd` and `dref` (`url `) with `flags = 1`
//! - null-terminated `hdlr` name `b"VideoHandler\0"`
//! - `avcC` box wrapping WebCodecs `decoderConfig.description`
//! - `PTS == DTS` (no `ctts`, matching WebCodecs `latencyMode: "realtime"` B-frame-free output)

/// Timescale for `mvhd` (movie header): 1000 ticks/sec (milliseconds).
pub const MOVIE_TIMESCALE: u32 = 1_000;

/// Timescale for `mdhd` (media header): 90,000 ticks/sec (standard MPEG-4 video clock).
pub const MEDIA_TIMESCALE: u32 = 90_000;

/// A single encoded H.264 video sample in AVCC (length-prefixed NAL) format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedSample {
    /// Sample payload bytes (AVCC length-prefixed NALUs).
    pub data: Vec<u8>,
    /// Sample duration in `MEDIA_TIMESCALE` (90 kHz) ticks (e.g. `3000` for 30 fps).
    pub duration_ticks: u32,
    /// True if this sample is an IDR keyframe (recorded in `stss`).
    pub is_keyframe: bool,
}

/// Fast-start ISO-BMFF H.264 muxer.
#[derive(Clone, Debug)]
pub struct Mp4Muxer {
    width: u16,
    height: u16,
    avcc_config: Vec<u8>,
    samples: Vec<EncodedSample>,
    total_payload_bytes: usize,
}

impl Mp4Muxer {
    /// Create a new muxer for `width x height` video (e.g. `1920 x 1080`).
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            avcc_config: Vec::new(),
            samples: Vec::new(),
            total_payload_bytes: 0,
        }
    }

    /// Store the raw `avcC` payload from WebCodecs `decoderConfig.description`.
    pub fn set_avcc_config(&mut self, description: Vec<u8>) {
        if !description.is_empty() {
            self.avcc_config = description;
        }
    }

    /// Return whether an `avcC` decoder configuration record has been captured.
    #[must_use]
    pub fn has_avcc_config(&self) -> bool {
        !self.avcc_config.is_empty()
    }

    /// Append one encoded H.264 sample.
    pub fn push_sample(&mut self, data: Vec<u8>, duration_ticks: u32, is_keyframe: bool) {
        self.total_payload_bytes = self.total_payload_bytes.saturating_add(data.len());
        self.samples.push(EncodedSample {
            data,
            duration_ticks: duration_ticks.max(1),
            is_keyframe,
        });
    }

    /// Number of samples pushed so far.
    #[must_use]
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Total encoded sample payload bytes accumulated so far.
    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        self.total_payload_bytes
    }

    /// Finalize into a fast-start `ftyp -> moov -> mdat` ISO-BMFF byte vector.
    pub fn finalize(&self) -> Result<Vec<u8>, &'static str> {
        if self.width == 0 || self.height == 0 {
            return Err("invalid video dimensions");
        }
        if self.avcc_config.is_empty() {
            return Err("missing avcC decoder configuration");
        }
        if self.samples.is_empty() {
            return Err("no encoded samples to mux");
        }

        let media_dur: u64 = self
            .samples
            .iter()
            .map(|s| u64::from(s.duration_ticks))
            .sum();
        let movie_dur = (media_dur * u64::from(MOVIE_TIMESCALE))
            .div_ceil(u64::from(MEDIA_TIMESCALE))
            .max(1) as u32;

        let mut out = Vec::with_capacity(1024 + self.samples.len() * 8 + self.total_payload_bytes);
        let ftyp = begin_box(&mut out, *b"ftyp");
        out.extend_from_slice(b"isom");
        push_u32(&mut out, 0x0000_0200);
        out.extend_from_slice(b"isomiso2avc1mp41");
        end_box(&mut out, ftyp);

        let stco_val_pos = self.write_moov(&mut out, movie_dur, media_dur as u32);
        let mdat_payload_offset = (out.len() + 8) as u32;
        out[stco_val_pos..stco_val_pos + 4].copy_from_slice(&mdat_payload_offset.to_be_bytes());

        push_u32(&mut out, (8 + self.total_payload_bytes) as u32);
        out.extend_from_slice(b"mdat");
        for sample in &self.samples {
            out.extend_from_slice(&sample.data);
        }
        Ok(out)
    }

    fn write_moov(&self, out: &mut Vec<u8>, movie_dur: u32, media_dur: u32) -> usize {
        let moov = begin_box(out, *b"moov");
        write_mvhd(out, movie_dur);

        let trak = begin_box(out, *b"trak");
        write_tkhd(out, movie_dur, self.width, self.height);

        let mdia = begin_box(out, *b"mdia");
        write_mdhd(out, media_dur);
        write_hdlr(out);

        let minf = begin_box(out, *b"minf");
        let vmhd = begin_full_box(out, *b"vmhd", 0, 1);
        out.extend_from_slice(&[0u8; 8]);
        end_box(out, vmhd);

        let dinf = begin_box(out, *b"dinf");
        let dref = begin_full_box(out, *b"dref", 0, 0);
        push_u32(out, 1);
        let url = begin_full_box(out, *b"url ", 0, 1);
        end_box(out, url);
        end_box(out, dref);
        end_box(out, dinf);

        let stbl = begin_box(out, *b"stbl");
        write_stsd(out, self.width, self.height, &self.avcc_config);
        write_stts(out, &self.samples);
        write_stss(out, &self.samples);
        write_stsc(out, self.samples.len() as u32);
        write_stsz(out, &self.samples);

        let stco = begin_full_box(out, *b"stco", 0, 0);
        push_u32(out, 1);
        let stco_val_pos = out.len();
        push_u32(out, 0);
        end_box(out, stco);

        end_box(out, stbl);
        end_box(out, minf);
        end_box(out, mdia);
        end_box(out, trak);
        end_box(out, moov);
        stco_val_pos
    }
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn begin_box(out: &mut Vec<u8>, fourcc: [u8; 4]) -> usize {
    let start = out.len();
    push_u32(out, 0);
    out.extend_from_slice(&fourcc);
    start
}

fn begin_full_box(out: &mut Vec<u8>, fourcc: [u8; 4], version: u8, flags: u32) -> usize {
    let start = begin_box(out, fourcc);
    push_u32(out, (u32::from(version) << 24) | (flags & 0x00FF_FFFF));
    start
}

fn end_box(out: &mut [u8], start: usize) {
    let len = (out.len().saturating_sub(start)) as u32;
    out[start..start + 4].copy_from_slice(&len.to_be_bytes());
}

fn push_identity_matrix(buf: &mut Vec<u8>) {
    for &val in &[0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        push_u32(buf, val);
    }
}

fn write_mvhd(out: &mut Vec<u8>, duration_ms: u32) {
    let b = begin_full_box(out, *b"mvhd", 0, 0);
    push_u32(out, 0);
    push_u32(out, 0);
    push_u32(out, MOVIE_TIMESCALE);
    push_u32(out, duration_ms);
    push_u32(out, 0x0001_0000);
    push_u16(out, 0x0100);
    out.extend_from_slice(&[0u8; 10]);
    push_identity_matrix(out);
    out.extend_from_slice(&[0u8; 24]);
    push_u32(out, 2);
    end_box(out, b);
}

fn write_tkhd(out: &mut Vec<u8>, duration_ms: u32, width: u16, height: u16) {
    let b = begin_full_box(out, *b"tkhd", 0, 3);
    push_u32(out, 0);
    push_u32(out, 0);
    push_u32(out, 1);
    push_u32(out, 0);
    push_u32(out, duration_ms);
    out.extend_from_slice(&[0u8; 16]);
    push_identity_matrix(out);
    push_u32(out, u32::from(width) << 16);
    push_u32(out, u32::from(height) << 16);
    end_box(out, b);
}

fn write_mdhd(out: &mut Vec<u8>, duration_ticks: u32) {
    let b = begin_full_box(out, *b"mdhd", 0, 0);
    push_u32(out, 0);
    push_u32(out, 0);
    push_u32(out, MEDIA_TIMESCALE);
    push_u32(out, duration_ticks);
    push_u16(out, 0x55C4);
    push_u16(out, 0);
    end_box(out, b);
}

fn write_hdlr(out: &mut Vec<u8>) {
    let b = begin_full_box(out, *b"hdlr", 0, 0);
    push_u32(out, 0);
    out.extend_from_slice(b"vide");
    out.extend_from_slice(&[0u8; 12]);
    out.extend_from_slice(b"VideoHandler\0");
    end_box(out, b);
}

fn write_stsd(out: &mut Vec<u8>, width: u16, height: u16, avcc_config: &[u8]) {
    let stsd = begin_full_box(out, *b"stsd", 0, 0);
    push_u32(out, 1);
    let avc1 = begin_box(out, *b"avc1");
    out.extend_from_slice(&[0u8; 6]);
    push_u16(out, 1);
    out.extend_from_slice(&[0u8; 16]);
    push_u16(out, width);
    push_u16(out, height);
    push_u32(out, 0x0048_0000);
    push_u32(out, 0x0048_0000);
    push_u32(out, 0);
    push_u16(out, 1);
    out.extend_from_slice(&[0u8; 32]);
    push_u16(out, 0x0018);
    push_u16(out, 0xFFFF);
    let avcc = begin_box(out, *b"avcC");
    out.extend_from_slice(avcc_config);
    end_box(out, avcc);
    end_box(out, avc1);
    end_box(out, stsd);
}

fn write_stts(out: &mut Vec<u8>, samples: &[EncodedSample]) {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for s in samples {
        if let Some(last) = runs.last_mut() {
            if last.1 == s.duration_ticks {
                last.0 += 1;
                continue;
            }
        }
        runs.push((1, s.duration_ticks));
    }
    let b = begin_full_box(out, *b"stts", 0, 0);
    push_u32(out, runs.len() as u32);
    for (count, delta) in runs {
        push_u32(out, count);
        push_u32(out, delta);
    }
    end_box(out, b);
}

fn write_stss(out: &mut Vec<u8>, samples: &[EncodedSample]) {
    let mut keyframes: Vec<u32> = samples
        .iter()
        .enumerate()
        .filter_map(|(idx, s)| s.is_keyframe.then_some((idx + 1) as u32))
        .collect();
    if keyframes.is_empty() {
        keyframes.push(1);
    }
    let b = begin_full_box(out, *b"stss", 0, 0);
    push_u32(out, keyframes.len() as u32);
    for k in keyframes {
        push_u32(out, k);
    }
    end_box(out, b);
}

fn write_stsc(out: &mut Vec<u8>, sample_count: u32) {
    let b = begin_full_box(out, *b"stsc", 0, 0);
    push_u32(out, 1);
    push_u32(out, 1);
    push_u32(out, sample_count);
    push_u32(out, 1);
    end_box(out, b);
}

fn write_stsz(out: &mut Vec<u8>, samples: &[EncodedSample]) {
    let b = begin_full_box(out, *b"stsz", 0, 0);
    push_u32(out, 0);
    push_u32(out, samples.len() as u32);
    for s in samples {
        push_u32(out, s.data.len() as u32);
    }
    end_box(out, b);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_avcc() -> Vec<u8> {
        vec![
            0x01, 0x42, 0xE0, 0x2A, 0xFF, 0xE1, 0x00, 0x04, 0x67, 0x42, 0xE0, 0x2A, 0x01, 0x00,
            0x02, 0x68, 0xCE,
        ]
    }

    fn read_u32_be(buf: &[u8], off: usize) -> u32 {
        u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    #[test]
    fn muxer_emits_deterministic_fast_start_mp4() {
        let mut m = Mp4Muxer::new(1920, 1080);
        assert!(!m.has_avcc_config());
        m.set_avcc_config(Vec::new());
        assert!(!m.has_avcc_config());
        m.set_avcc_config(sample_avcc());
        assert!(m.has_avcc_config());

        m.push_sample(vec![0, 0, 0, 2, 0x65, 0x88], 3_000, true);
        m.push_sample(vec![0, 0, 0, 2, 0x41, 0x9A], 3_000, false);
        m.push_sample(vec![0, 0, 0, 2, 0x41, 0x9B], 6_000, false);
        assert_eq!(m.sample_count(), 3);
        assert_eq!(m.payload_bytes(), 18);

        let a = m.finalize().expect("mux succeeds");
        let b = m.finalize().expect("deterministic repeat");
        assert_eq!(a, b);

        let ftyp_len = read_u32_be(&a, 0) as usize;
        assert_eq!(&a[4..8], b"ftyp");
        let moov_len = read_u32_be(&a, ftyp_len) as usize;
        assert_eq!(&a[ftyp_len + 4..ftyp_len + 8], b"moov");
        let mdat_pos = ftyp_len + moov_len;
        let mdat_len = read_u32_be(&a, mdat_pos) as usize;
        assert_eq!(&a[mdat_pos + 4..mdat_pos + 8], b"mdat");
        assert_eq!(mdat_pos + mdat_len, a.len());
        assert_eq!(mdat_len, 8 + 18);

        let moov_slice = &a[ftyp_len..mdat_pos];
        assert!(moov_slice.windows(13).any(|w| w == b"VideoHandler\0"));
        assert!(moov_slice.windows(4).any(|w| w == b"avcC"));
        assert!(moov_slice.windows(4).any(|w| w == b"stco"));

        let stco_idx = moov_slice
            .windows(4)
            .position(|w| w == b"stco")
            .expect("stco present");
        let stco_offset = read_u32_be(moov_slice, stco_idx + 12);
        assert_eq!(stco_offset, (mdat_pos + 8) as u32);
    }

    #[test]
    fn muxer_rejects_invalid_inputs_and_handles_no_keyframe_flag() {
        assert!(Mp4Muxer::new(0, 1080).finalize().is_err());
        assert!(Mp4Muxer::new(1920, 0).finalize().is_err());
        assert!(Mp4Muxer::new(1920, 1080).finalize().is_err());

        let mut no_samples = Mp4Muxer::new(1920, 1080);
        no_samples.set_avcc_config(sample_avcc());
        assert!(no_samples.finalize().is_err());

        no_samples.push_sample(vec![1, 2, 3, 4], 3_000, false);
        let bytes = no_samples.finalize().expect("valid fallback stss");
        assert!(bytes.windows(4).any(|w| w == b"stss"));
    }
}

#[cfg(test)]
mod movie_duration_ceil_tests {
    use super::*;

    /// Muxes one sample per entry of `ticks` and returns the mvhd duration field (movie ms).
    fn movie_duration_ms(ticks: &[u32]) -> u32 {
        let mut muxer = Mp4Muxer::new(1920, 1080);
        muxer.set_avcc_config(vec![0x01, 0x42, 0xE0, 0x1F]);
        for &t in ticks {
            muxer.push_sample(vec![0, 0, 0, 1, 0x65], t, true);
        }
        let bytes = muxer.finalize().expect("mux succeeds");
        let mvhd = bytes
            .windows(4)
            .position(|w| w == b"mvhd")
            .expect("mvhd present");
        // The fourcc sits at box start + 4; the duration field sits at box start + 24.
        let d = mvhd + 20;
        u32::from_be_bytes([bytes[d], bytes[d + 1], bytes[d + 2], bytes[d + 3]])
    }

    #[test]
    fn ninety_ticks_is_exactly_one_movie_ms() {
        assert_eq!(movie_duration_ms(&[90]), 1);
    }

    #[test]
    fn ninety_one_ticks_rounds_up_to_two_movie_ms() {
        assert_eq!(movie_duration_ms(&[91]), 2);
    }

    #[test]
    fn summed_sample_ticks_round_up_at_the_total() {
        assert_eq!(movie_duration_ms(&[45, 46]), 2);
    }

    #[test]
    fn ceiling_at_1081_ticks_pins_movie_timescale() {
        assert_eq!(movie_duration_ms(&[1081]), 13);
    }

    #[test]
    fn ceiling_at_90001_ticks_pins_media_timescale() {
        assert_eq!(movie_duration_ms(&[90_001]), 1001);
    }
}
