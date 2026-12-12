//! Multi-tier 60 Hz capture cadence and H.264 level probe ladder.
//!
//! Supports 720p30 default, 1440p60 and 4K60 opt-in, 1080p60/720p30 graceful fallback,
//! backpressure bounds, manual recording limits, and MediaRecorder fallback selection.

/// Frame rate used when a caller passes 0 (the 720p30 default is 30 fps; 1440p60 is 60 fps).
pub const EXPORT_FPS: u32 = 60;

/// Target H.264 bitrate in bits per second for the 1440p60 option (the 720p30 default is 4 Mbps).
pub const EXPORT_BITRATE_BPS: u32 = 18_000_000;

/// Nominal microseconds per frame at 60 fps (exact timestamps use `frame_timestamp_us_for`).
pub const FRAME_DURATION_US: i64 = 16_667;

/// Media ticks per frame in 90 kHz clock at 60 fps (`90_000 / 60 = 1_500`).
pub const FRAME_DURATION_TICKS_90K: u32 = 1_500;

/// Keyframe cadence at 60 fps: IDR keyframe every 120 frames (2.0 seconds).
pub const KEYFRAME_INTERVAL: u32 = 120;

/// Maximum pending frames in `VideoEncoder.encodeQueueSize` before awaiting `ondequeue`.
pub const MAX_ENCODE_QUEUE: u32 = 8;

/// Maximum in-flight frames between main thread and Dedicated Worker encoder pipeline.
pub const MAX_IN_FLIGHT: u32 = 4;

/// Hard duration cap in `Manual` recording mode (120 seconds).
pub const MAX_MANUAL_SECS: u32 = 120;

/// Hard encoded-payload byte cap across ALL capture modes (128 MiB, prevents WASM OOM).
pub const MAX_MANUAL_BYTES: usize = 128 * 1024 * 1024;

/// H.264 Level 5.2 probes for 4K60 (`3840x2160 @ 60fps`).
pub const AVC_PROBES_4K60: &[&str] = &["avc1.640034", "avc1.4D4034", "avc1.42E034"];

/// H.264 Level 5.1/5.2 probes for 1440p60 (`2560x1440 @ 60fps`).
pub const AVC_PROBES_1440P60: &[&str] =
    &["avc1.640033", "avc1.4D4033", "avc1.42E033", "avc1.640034"];

/// H.264 Level 4.2 probes for 1080p60 (`1920x1080 @ 60fps`).
pub const AVC_PROBES_1080P60: &[&str] = &["avc1.64002A", "avc1.4D402A", "avc1.42E02A"];

/// H.264 Level 4.0/4.1 probes for 720p30 default (`1280x720 @ 30fps`).
pub const AVC_PROBES_720P30: &[&str] =
    &["avc1.42E029", "avc1.640029", "avc1.42E028", "avc1.640028"];

/// MediaRecorder fallback candidate MIME types in preference order.
pub const RECORDER_MIME_PROBES: &[(&str, &str, &str)] = &[
    ("video/mp4;codecs=avc1", "mp4", "video/mp4"),
    ("video/webm;codecs=vp9", "webm", "video/webm"),
    ("video/webm", "webm", "video/webm"),
];

/// Negotiated WebCodecs export resolution/framerate/bitrate tier (NASA-ERS-EXPORT-001 §0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportTier {
    /// 3840x2160 @ 60fps, 36 Mbps, H.264 Level 5.2 (opt-in).
    Uhd4k60,
    /// 2560x1440 @ 60fps, 18 Mbps, H.264 Level 5.1 (selectable, not the default).
    Qhd1440p60,
    /// 1920x1080 @ 60fps, 10 Mbps, H.264 Level 4.2 (first fallback).
    Hd1080p60,
    /// 1280x720 @ 30fps, 4 Mbps, H.264 Level 4.0/4.1 probes (default; last-resort fallback).
    Hd720p30,
}

struct TierSpec {
    w: u32,
    h: u32,
    fps: u32,
    bitrate: u32,
    tag: &'static str,
    probes: &'static [&'static str],
}

const TIER_SPECS: [TierSpec; 4] = [
    TierSpec {
        w: 3840,
        h: 2160,
        fps: 60,
        bitrate: 36_000_000,
        tag: "4k60",
        probes: AVC_PROBES_4K60,
    },
    TierSpec {
        w: 2560,
        h: 1440,
        fps: 60,
        bitrate: 18_000_000,
        tag: "1440p60",
        probes: AVC_PROBES_1440P60,
    },
    TierSpec {
        w: 1920,
        h: 1080,
        fps: 60,
        bitrate: 10_000_000,
        tag: "1080p60",
        probes: AVC_PROBES_1080P60,
    },
    TierSpec {
        w: 1280,
        h: 720,
        fps: 30,
        bitrate: 4_000_000,
        tag: "720p30",
        probes: AVC_PROBES_720P30,
    },
];

impl ExportTier {
    const fn spec(self) -> &'static TierSpec {
        &TIER_SPECS[self as usize]
    }

    /// Parse `<select data-mp4-resolution>` value into a requested `ExportTier`.
    #[must_use]
    pub fn from_value(val: &str) -> Self {
        match val.trim_ascii() {
            "4k60" | "4k" | "2160p60" => Self::Uhd4k60,
            "1080p60" | "1080p" => Self::Hd1080p60,
            "1440p60" => Self::Qhd1440p60,
            _ => Self::Hd720p30,
        }
    }

    /// Output pixel dimensions `(width, height)`.
    #[must_use]
    pub const fn dims(self) -> (u32, u32) {
        let s = self.spec();
        (s.w, s.h)
    }

    /// Frame rate in frames per second (`60` or `30`).
    #[must_use]
    pub const fn fps(self) -> u32 {
        self.spec().fps
    }

    /// Target H.264 bitrate in bits per second.
    #[must_use]
    pub const fn bitrate_bps(self) -> u32 {
        self.spec().bitrate
    }

    /// Exact 90 kHz MPEG-4 sample duration ticks per frame (`1500` @ 60fps, `3000` @ 30fps).
    #[must_use]
    pub const fn ticks_90k(self) -> u32 {
        90_000 / self.fps()
    }

    /// IDR keyframe interval in frames (2.0 seconds).
    #[must_use]
    pub const fn keyframe_interval(self) -> u32 {
        self.fps() * 2
    }

    /// Short ASCII tier tag used in filenames, worker IPC, and progress telemetry.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        self.spec().tag
    }

    /// Ordered H.264 codec probe strings for this tier.
    #[must_use]
    pub const fn codec_probes(self) -> &'static [&'static str] {
        self.spec().probes
    }

    /// Idle export-button label for this tier, e.g. `Download MP4 (1440p60)`.
    #[must_use]
    pub fn download_label(self) -> String {
        let mut s = String::from("Download MP4 (");
        s.push_str(self.tag());
        s.push(')');
        s
    }

    /// Longest `Manual` recording in whole seconds at this tier's target bitrate: the
    /// `MAX_MANUAL_SECS` cap or the `MAX_MANUAL_BYTES` cap, whichever binds first.
    #[must_use]
    pub const fn manual_limit_secs(self) -> u32 {
        let by_bytes = (MAX_MANUAL_BYTES as u64 * 8 / self.bitrate_bps() as u64) as u32;
        if by_bytes < MAX_MANUAL_SECS {
            by_bytes
        } else {
            MAX_MANUAL_SECS
        }
    }

    /// Next lower fallback tier when WebCodecs rejects this tier.
    #[must_use]
    pub const fn fallback(self) -> Option<Self> {
        match self {
            Self::Uhd4k60 => Some(Self::Qhd1440p60),
            Self::Qhd1440p60 => Some(Self::Hd1080p60),
            Self::Hd1080p60 => Some(Self::Hd720p30),
            Self::Hd720p30 => None,
        }
    }
}

/// User-selected recording duration mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureDuration {
    /// Fixed duration in seconds (`5`, `10`, `15`, or `30`).
    FixedSecs(u32),
    /// Manual start/stop recording capped at `MAX_MANUAL_SECS` / `MAX_MANUAL_BYTES`.
    Manual,
}

/// The digits of a clip value, without a trailing `s` or `S`.
fn secs_digits(t: &str) -> &[u8] {
    let b = t.as_bytes();
    match b.last() {
        Some(b's' | b'S') => &b[..b.len() - 1],
        _ => b,
    }
}

impl CaptureDuration {
    /// Parse `<select>` option value (`"5"`, `"10"`, `"15"`, `"30"`, `"manual"`).
    #[must_use]
    pub fn from_value(val: &str) -> Self {
        let t = val.trim_ascii();
        if t.eq_ignore_ascii_case("manual") {
            return Self::Manual;
        }
        Self::FixedSecs(match secs_digits(t) {
            b"5" => 5,
            b"15" => 15,
            b"30" => 30,
            _ => 10,
        })
    }

    /// Maximum number of frames to capture at `fps`.
    #[must_use]
    pub const fn max_frames_for(self, fps: u32) -> u32 {
        match self {
            Self::FixedSecs(s) => s * fps,
            Self::Manual => MAX_MANUAL_SECS * fps,
        }
    }

    /// True if recording runs until the user clicks Stop (or hits the 120s / 128 MiB cap).
    #[must_use]
    pub const fn is_manual(self) -> bool {
        matches!(self, Self::Manual)
    }
}

/// Resolved fallback MediaRecorder format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FallbackFormat {
    pub codec_mime: &'static str,
    pub extension: &'static str,
    pub blob_mime: &'static str,
}

/// Pick the highest-priority supported MediaRecorder MIME type.
#[must_use]
pub fn pick_recorder_fallback<F>(mut is_supported: F) -> Option<FallbackFormat>
where
    F: FnMut(&str) -> bool,
{
    RECORDER_MIME_PROBES
        .iter()
        .copied()
        .find(|&(codec_mime, _, _)| is_supported(codec_mime))
        .map(|(codec_mime, extension, blob_mime)| FallbackFormat {
            codec_mime,
            extension,
            blob_mime,
        })
}

/// Compute exact drift-free frame timestamp in microseconds: `round(frame_idx * 1_000_000 / fps)`.
#[must_use]
pub const fn frame_timestamp_us_for(frame_idx: u32, fps: u32) -> i64 {
    let f = if fps == 0 { EXPORT_FPS } else { fps } as u64;
    (((frame_idx as u64) * 1_000_000 + f / 2) / f) as i64
}

/// Exact frame duration in microseconds (`ts(n+1) - ts(n)`) with zero cumulative drift.
#[must_use]
pub const fn frame_duration_us_for(frame_idx: u32, fps: u32) -> i64 {
    frame_timestamp_us_for(frame_idx + 1, fps) - frame_timestamp_us_for(frame_idx, fps)
}

/// True if `frame_idx` should request an IDR keyframe for `tier`.
#[must_use]
pub const fn is_keyframe_index_for(frame_idx: u32, tier: ExportTier) -> bool {
    frame_idx.is_multiple_of(tier.keyframe_interval())
}

/// True when `encodeQueueSize` requires awaiting `ondequeue` backpressure.
#[must_use]
pub const fn needs_backpressure(queue_size: u32) -> bool {
    queue_size >= MAX_ENCODE_QUEUE
}

/// Work held back while the encoder queue is full.
#[derive(Clone, Copy, Debug, Default)]
pub struct BackpressureGate {
    held: u32,
}

impl BackpressureGate {
    /// Record one more unit of held work.
    pub fn hold(&mut self) {
        self.held = self.held.saturating_add(1);
    }

    /// Take **every** held unit once the queue has room; `0` while it is still full.
    #[must_use]
    pub fn release(&mut self, queue_size: u32) -> u32 {
        if needs_backpressure(queue_size) {
            0
        } else {
            std::mem::take(&mut self.held)
        }
    }
}

/// Replace the guard in `slot` with one made by `engage`, releasing the OLD guard first.
///
/// A guard's `Drop` undoes what its `engage` did. Assigning `*slot = engage()` would engage the
/// new guard and only then run the old one's `Drop`, which would undo the new guard's work.
pub fn replace_guard<G>(slot: &mut Option<G>, engage: impl FnOnce() -> Option<G>) {
    drop(slot.take());
    *slot = engage();
}

/// True if recording must stop because frame count or the 128 MiB WASM memory cap was reached.
#[must_use]
pub const fn cap_reached_for(
    duration: CaptureDuration,
    fps: u32,
    frames_encoded: u32,
    payload_bytes: usize,
) -> bool {
    frames_encoded >= duration.max_frames_for(fps) || payload_bytes >= MAX_MANUAL_BYTES
}

/// Append a base-10 `u64` into `out` without pulling in `core::fmt`.
pub fn push_u64(out: &mut String, mut n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &b in &buf[i..] {
        out.push(char::from(b));
    }
}

/// Progress percentage (`0..=100`) for determinate durations, or `None` for `Manual`.
#[must_use]
pub const fn progress_percent_for(duration: CaptureDuration, fps: u32, frames: u32) -> Option<u32> {
    match duration {
        CaptureDuration::FixedSecs(total_s) => {
            let total_f = total_s * fps;
            if total_f == 0 {
                return Some(100);
            }
            let pct = (frames as u64 * 100) / (total_f as u64);
            Some(if pct > 100 { 100 } else { pct as u32 })
        }
        CaptureDuration::Manual => None,
    }
}

/// Append `tenths / 10` as `<whole>.<tenth>`.
fn push_tenths(out: &mut String, tenths: u64) {
    push_u64(out, tenths / 10);
    out.push('.');
    push_u64(out, tenths % 10);
}

/// The status line up to and including the clock (`Encoding ...` or `Recording ...`).
fn push_progress_head(
    out: &mut String,
    duration: CaptureDuration,
    fps: u32,
    frames: u32,
    mode_tag: &str,
    limit_secs: u32,
) {
    let tenths = u64::from(frames) * 10 / u64::from(fps.max(1));
    match duration {
        CaptureDuration::FixedSecs(total_s) => {
            let total_f = total_s * fps;
            let pct = (u64::from(frames) * 100 / u64::from(total_f.max(1))).min(100);
            out.push_str("Encoding ");
            out.push_str(mode_tag);
            out.push_str(": ");
            push_u64(out, u64::from(frames));
            out.push('/');
            push_u64(out, u64::from(total_f));
            out.push_str(" (");
            push_u64(out, pct);
            out.push_str("%) | ");
            push_tenths(out, tenths);
            out.push('s');
        }
        CaptureDuration::Manual => {
            out.push_str("Recording ");
            out.push_str(mode_tag);
            out.push_str(": ");
            push_u64(out, u64::from(frames));
            out.push_str(" frames | ");
            push_tenths(out, tenths);
            out.push_str("s (max ~");
            push_u64(out, u64::from(limit_secs));
            out.push_str("s)");
        }
    }
}

/// The ETA suffix of a fixed-length export, once enough time has passed to measure it.
fn push_eta(out: &mut String, total_f: u32, frames: u32, elapsed_ms: u64) {
    if frames > 0 && frames < total_f && elapsed_ms >= 100 {
        let rem_frames = u64::from(total_f - frames);
        let eta_secs = (rem_frames * elapsed_ms).div_ceil(u64::from(frames) * 1000);
        out.push_str(" | ETA ");
        push_u64(out, eta_secs);
        out.push('s');
    }
}

/// Format an ASCII-only progress status line with live fps, MB, and ETA (zero `core::fmt::float`).
/// `limit_secs` is the real `Manual` limit (`ExportTier::manual_limit_secs`).
#[must_use]
pub fn format_progress_telemetry_for(
    duration: CaptureDuration,
    fps: u32,
    frames: u32,
    elapsed_ms: u64,
    payload_bytes: usize,
    mode_tag: &str,
    limit_secs: u32,
) -> String {
    let mut out = String::with_capacity(80);
    push_progress_head(&mut out, duration, fps, frames, mode_tag, limit_secs);
    if elapsed_ms >= 100 && frames > 0 {
        out.push_str(" | ");
        push_u64(&mut out, (u64::from(frames) * 1000) / elapsed_ms);
        out.push_str(" fps");
    }
    if payload_bytes > 0 {
        out.push_str(" | ");
        push_tenths(&mut out, ((payload_bytes as u64) * 10) / (1024 * 1024));
        out.push_str(" MB");
    }
    if let CaptureDuration::FixedSecs(total_s) = duration {
        push_eta(&mut out, total_s * fps, frames, elapsed_ms);
    }
    out
}

/// Tier for the main-thread retry after the worker failed, or `None` to fail the export.
///
/// An init failure (`step_down == false`) retries the requested tier before the first frame; an
/// encoder error within the first frame steps down one tier, and at the lowest tier retries
/// that same tier instead of failing.
#[must_use]
pub fn worker_retry_tier(
    step_down: bool,
    frame_idx: u32,
    requested: ExportTier,
    actual: ExportTier,
) -> Option<ExportTier> {
    if !step_down {
        return (frame_idx == 0).then_some(requested);
    }
    (frame_idx <= 1).then(|| actual.fallback().unwrap_or(actual))
}

/// Whether the export UI may offer a tier for a source of height `src_h`.
///
/// The source is the on-page stage (EXPORT-QUALITY T4h, #344). A tier at or below 1080p is always
/// offered. A taller tier is offered only when its true upscale factor `tier_h / src_h` is at most
/// 2.0, written as `tier_h <= 2 * src_h` in integers so the 2.0x boundary is exact.
#[must_use]
pub fn tier_offered(src_h: u32, tier: ExportTier) -> bool {
    let tier_h = u64::from(tier.dims().1);
    tier_h <= 1080 || tier_h <= 2 * u64::from(src_h)
}

/// Export tiers from the highest to the lowest, the order `offered_tier` walks.
const TIERS_HIGH_TO_LOW: [ExportTier; 4] = [
    ExportTier::Uhd4k60,
    ExportTier::Qhd1440p60,
    ExportTier::Hd1080p60,
    ExportTier::Hd720p30,
];

/// The tier to export for a source of height `src_h` (T4w, #352).
///
/// `requested` when `tier_offered` allows it, else the highest offered tier, so a selection the
/// source cannot fill never reaches the encoder.
#[must_use]
pub fn offered_tier(src_h: u32, requested: ExportTier) -> ExportTier {
    if tier_offered(src_h, requested) {
        return requested;
    }
    TIERS_HIGH_TO_LOW
        .into_iter()
        .find(|&t| tier_offered(src_h, t))
        .unwrap_or(ExportTier::Hd720p30)
}

/// The export tiers from the highest to the lowest, each with whether `tier_offered` allows it.
#[must_use]
pub fn offered_tiers(src_h: u32) -> [(ExportTier, bool); 4] {
    TIERS_HIGH_TO_LOW.map(|t| (t, tier_offered(src_h, t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_tiers_match_nasa_ers_001_envelope() {
        assert_eq!(ExportTier::from_value("4k60"), ExportTier::Uhd4k60);
        assert_eq!(ExportTier::from_value("1440p60"), ExportTier::Qhd1440p60);
        assert_eq!(ExportTier::from_value(""), ExportTier::Hd720p30);
        assert_eq!(ExportTier::from_value("720p30"), ExportTier::Hd720p30);
        assert_eq!(ExportTier::from_value("720p"), ExportTier::Hd720p30);
        assert_eq!(ExportTier::from_value("1080p60"), ExportTier::Hd1080p60);
        assert_eq!(ExportTier::from_value("1080p30"), ExportTier::Hd720p30);

        assert_eq!(ExportTier::Uhd4k60.dims(), (3840, 2160));
        assert_eq!(ExportTier::Uhd4k60.fps(), 60);
        assert_eq!(ExportTier::Uhd4k60.bitrate_bps(), 36_000_000);
        assert_eq!(ExportTier::Uhd4k60.ticks_90k(), 1_500);
        assert_eq!(ExportTier::Uhd4k60.keyframe_interval(), 120);
        assert_eq!(ExportTier::Uhd4k60.tag(), "4k60");
        assert_eq!(ExportTier::Uhd4k60.codec_probes()[0], "avc1.640034");
        assert_eq!(ExportTier::Uhd4k60.fallback(), Some(ExportTier::Qhd1440p60));

        assert_eq!(ExportTier::Qhd1440p60.dims(), (2560, 1440));
        assert_eq!(ExportTier::Qhd1440p60.fps(), 60);
        assert_eq!(ExportTier::Qhd1440p60.bitrate_bps(), 18_000_000);
        assert_eq!(ExportTier::Qhd1440p60.tag(), "1440p60");
        assert_eq!(ExportTier::Qhd1440p60.codec_probes()[0], "avc1.640033");
        assert_eq!(
            ExportTier::Qhd1440p60.fallback(),
            Some(ExportTier::Hd1080p60)
        );

        assert_eq!(ExportTier::Hd1080p60.dims(), (1920, 1080));
        assert_eq!(ExportTier::Hd1080p60.fps(), 60);
        assert_eq!(ExportTier::Hd1080p60.bitrate_bps(), 10_000_000);
        assert_eq!(ExportTier::Hd1080p60.tag(), "1080p60");
        assert_eq!(ExportTier::Hd1080p60.codec_probes()[0], "avc1.64002A");
        assert_eq!(ExportTier::Hd1080p60.fallback(), Some(ExportTier::Hd720p30));

        assert_eq!(ExportTier::Hd720p30.dims(), (1280, 720));
        assert_eq!(ExportTier::Hd720p30.fps(), 30);
        assert_eq!(ExportTier::Hd720p30.bitrate_bps(), 4_000_000);
        assert_eq!(ExportTier::Hd720p30.ticks_90k(), 3_000);
        assert_eq!(ExportTier::Hd720p30.keyframe_interval(), 60);
        assert_eq!(ExportTier::Hd720p30.tag(), "720p30");
        assert_eq!(ExportTier::Hd720p30.codec_probes()[0], "avc1.42E029");
        assert_eq!(
            ExportTier::Hd720p30.download_label(),
            "Download MP4 (720p30)"
        );
        assert_eq!(ExportTier::Hd720p30.fallback(), None);
    }

    #[test]
    fn duration_parsing_timestamps_and_caps() {
        assert_eq!(
            CaptureDuration::from_value("5s"),
            CaptureDuration::FixedSecs(5)
        );
        assert_eq!(
            CaptureDuration::from_value("10"),
            CaptureDuration::FixedSecs(10)
        );
        assert_eq!(
            CaptureDuration::from_value("15s"),
            CaptureDuration::FixedSecs(15)
        );
        assert_eq!(
            CaptureDuration::from_value("30"),
            CaptureDuration::FixedSecs(30)
        );
        assert_eq!(
            CaptureDuration::from_value("manual"),
            CaptureDuration::Manual
        );
        assert_eq!(
            CaptureDuration::from_value("unknown"),
            CaptureDuration::FixedSecs(10)
        );
        assert!(!CaptureDuration::FixedSecs(5).is_manual());
        assert!(CaptureDuration::Manual.is_manual());

        assert_eq!(CaptureDuration::FixedSecs(10).max_frames_for(60), 600);
        assert_eq!(CaptureDuration::Manual.max_frames_for(60), 7200);
        assert!(!cap_reached_for(CaptureDuration::FixedSecs(5), 60, 299, 0));
        assert!(cap_reached_for(CaptureDuration::FixedSecs(5), 60, 300, 0));
        assert!(cap_reached_for(
            CaptureDuration::FixedSecs(30),
            60,
            10,
            MAX_MANUAL_BYTES
        ));

        // Exact drift-free timestamps: frame 60 == 1_000_000 us exactly!
        assert_eq!(frame_timestamp_us_for(0, 60), 0);
        assert_eq!(frame_timestamp_us_for(60, 60), 1_000_000);
        assert_eq!(frame_timestamp_us_for(60, 0), 1_000_000);
        assert_eq!(frame_duration_us_for(0, 60), 16_667);
        assert_eq!(frame_duration_us_for(1, 60), 16_666);
        assert!(is_keyframe_index_for(0, ExportTier::Qhd1440p60));
        assert!(!is_keyframe_index_for(60, ExportTier::Qhd1440p60));
        assert!(is_keyframe_index_for(120, ExportTier::Qhd1440p60));
        assert!(is_keyframe_index_for(60, ExportTier::Hd720p30));
        assert!(!needs_backpressure(7));
        assert!(needs_backpressure(8));
    }

    #[test]
    fn backpressure_gate_fallback_picker_and_telemetry() {
        let mut gate = BackpressureGate::default();
        for _ in 0..MAX_IN_FLIGHT {
            gate.hold();
            assert_eq!(gate.release(MAX_ENCODE_QUEUE), 0);
        }
        assert_eq!(gate.release(MAX_ENCODE_QUEUE - 1), MAX_IN_FLIGHT);
        assert_eq!(gate.release(0), 0);

        let mp4 = pick_recorder_fallback(|m| m.contains("mp4")).unwrap();
        assert_eq!((mp4.extension, mp4.blob_mime), ("mp4", "video/mp4"));
        assert!(pick_recorder_fallback(|_| false).is_none());

        let mut z = String::new();
        push_u64(&mut z, 0);
        assert_eq!(z, "0");

        assert_eq!(
            progress_percent_for(CaptureDuration::FixedSecs(10), 60, 300),
            Some(50)
        );
        assert_eq!(
            progress_percent_for(CaptureDuration::FixedSecs(10), 60, 700),
            Some(100)
        );
        assert_eq!(
            progress_percent_for(CaptureDuration::FixedSecs(0), 60, 0),
            Some(100)
        );
        assert_eq!(progress_percent_for(CaptureDuration::Manual, 60, 45), None);

        let t = format_progress_telemetry_for(
            CaptureDuration::FixedSecs(10),
            60,
            300,
            5_000,
            3 * 1024 * 1024,
            "1440p60 MP4 (Worker)",
            59,
        );
        assert!(t.is_ascii());
        assert!(t.contains("300/600 (50%)"));
        assert!(t.contains("60 fps"));
        assert!(t.contains("3.0 MB"));
        assert!(t.contains("ETA 5s"));

        let tm = format_progress_telemetry_for(
            CaptureDuration::Manual,
            60,
            90,
            50,
            0,
            "1440p60 MP4",
            ExportTier::Qhd1440p60.manual_limit_secs(),
        );
        assert!(tm.contains("90 frames"));
        assert!(tm.ends_with("s (max ~59s)"), "{tm}");
        assert!(!tm.contains("fps"));
        assert!(!tm.contains("MB"));

        let td = format_progress_telemetry_for(
            CaptureDuration::FixedSecs(10),
            60,
            600,
            5_000,
            1024 * 1024,
            "1440p60 MP4",
            59,
        );
        assert!(td.contains("600/600 (100%)"));
        assert!(!td.contains("ETA"));
    }

    struct LogGuard(&'static str, std::rc::Rc<std::cell::RefCell<Vec<String>>>);

    impl Drop for LogGuard {
        fn drop(&mut self) {
            self.1.borrow_mut().push(format!("release {}", self.0));
        }
    }

    #[test]
    fn replacing_a_guard_releases_the_old_one_before_engaging_the_new_one() {
        let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut slot = Some(LogGuard("old", log.clone()));
        let l = log.clone();
        replace_guard(&mut slot, || {
            l.borrow_mut().push("engage new".to_string());
            Some(LogGuard("new", l.clone()))
        });
        assert_eq!(*log.borrow(), ["release old", "engage new"]);
        assert_eq!(slot.as_ref().map(|g| g.0), Some("new"));

        // An engage that finds no bridge leaves the slot empty, after releasing the old guard.
        replace_guard(&mut slot, || None);
        assert_eq!(*log.borrow(), ["release old", "engage new", "release new"]);
        assert!(slot.is_none());

        // An empty slot just engages.
        replace_guard(&mut slot, || Some(LogGuard("third", log.clone())));
        assert_eq!(log.borrow().len(), 3);
        assert!(slot.is_some());
    }

    #[test]
    fn worker_failure_retries_the_same_or_next_tier_never_fails_at_the_bottom() {
        use ExportTier::{Hd1080p60, Hd720p30, Qhd1440p60, Uhd4k60};
        // Init failure: the requested tier, only before the first frame.
        assert_eq!(
            worker_retry_tier(false, 0, Uhd4k60, Hd1080p60),
            Some(Uhd4k60)
        );
        assert_eq!(worker_retry_tier(false, 1, Uhd4k60, Uhd4k60), None);
        // Encoder error within the first frame: next tier down, and the lowest tier retries itself.
        assert_eq!(
            worker_retry_tier(true, 1, Qhd1440p60, Qhd1440p60),
            Some(Hd1080p60)
        );
        assert_eq!(
            worker_retry_tier(true, 0, Hd1080p60, Hd1080p60),
            Some(Hd720p30)
        );
        assert_eq!(
            worker_retry_tier(true, 0, Hd720p30, Hd720p30),
            Some(Hd720p30)
        );
        assert_eq!(worker_retry_tier(true, 2, Hd1080p60, Hd1080p60), None);
    }

    #[test]
    fn manual_limit_is_whichever_cap_binds_first() {
        // 128 MiB at the target bitrate: 4K60 36 Mbps, 1440p60 18 Mbps, 1080p60 10 Mbps.
        assert_eq!(
            ExportTier::Qhd1440p60.download_label(),
            "Download MP4 (1440p60)"
        );
        assert_eq!(ExportTier::Uhd4k60.download_label(), "Download MP4 (4k60)");
        assert_eq!(ExportTier::Uhd4k60.manual_limit_secs(), 29);
        assert_eq!(ExportTier::Qhd1440p60.manual_limit_secs(), 59);
        assert_eq!(ExportTier::Hd1080p60.manual_limit_secs(), 107);
        // 720p30 at 4 Mbps would take 268 s to fill 128 MiB, so the 120 s cap binds.
        assert_eq!(ExportTier::Hd720p30.manual_limit_secs(), MAX_MANUAL_SECS);
        for t in [
            ExportTier::Uhd4k60,
            ExportTier::Qhd1440p60,
            ExportTier::Hd1080p60,
            ExportTier::Hd720p30,
        ] {
            let bytes_at_limit = u64::from(t.manual_limit_secs()) * u64::from(t.bitrate_bps()) / 8;
            assert!(bytes_at_limit <= MAX_MANUAL_BYTES as u64);
            assert!(t.manual_limit_secs() <= MAX_MANUAL_SECS);
        }
    }

    #[test]
    fn tier_offered_table_for_each_source_height() {
        // Columns: [4k60, 1440p60, 1080p60, 720p30]. Hand-derived from `tier_h <= 2 * src_h`:
        // 4K needs src_h >= 1080 (2160 <= 2 * 1080); 1440p needs src_h >= 720 (1440 <= 2 * 720).
        type Case<'a> = (&'a str, u32, [bool; 4]);
        let cases: [Case<'_>; 6] = [
            // 2 * 381 = 762: 1440 > 762 and 2160 > 762, so only 1080p and 720p.
            ("381", 381, [false, false, true, true]),
            // 2 * 540 = 1080: 1440 > 1080 and 2160 > 1080.
            ("540", 540, [false, false, true, true]),
            // 2 * 720 = 1440: 1440 <= 1440 (exactly 2.0x, offered); 2160 > 1440.
            ("720", 720, [false, true, true, true]),
            // 2 * 1080 = 2160: 2160 <= 2160 (exactly 2.0x, offered); 1440 <= 2160.
            ("1080", 1080, [true, true, true, true]),
            // 2 * 1440 = 2880: 2160 and 1440 both fit under 2.0x.
            ("1440", 1440, [true, true, true, true]),
            // 2 * 2160 = 4320: every tier fits.
            ("2160", 2160, [true, true, true, true]),
        ];
        let order = [
            ExportTier::Uhd4k60,
            ExportTier::Qhd1440p60,
            ExportTier::Hd1080p60,
            ExportTier::Hd720p30,
        ];
        for (label, src_h, want) in cases {
            for (tier, expected) in order.iter().zip(want) {
                assert_eq!(
                    tier_offered(src_h, *tier),
                    expected,
                    "src {label}, tier {}",
                    tier.tag()
                );
            }
        }
    }

    #[test]
    fn tier_offered_two_x_boundary_is_inclusive() {
        // 1440p at 720: 1440 <= 1440 is offered. At 719: 2 * 719 = 1438 < 1440, hidden.
        assert!(tier_offered(720, ExportTier::Qhd1440p60));
        assert!(!tier_offered(719, ExportTier::Qhd1440p60));
        // 4K at 1080: 2160 <= 2160 is offered. At 1079: 2 * 1079 = 2158 < 2160, hidden.
        assert!(tier_offered(1080, ExportTier::Uhd4k60));
        assert!(!tier_offered(1079, ExportTier::Uhd4k60));
    }

    #[test]
    fn tier_offered_at_or_below_1080p_ignores_source_height() {
        // 1080p at 381: 2 * 381 = 762 < 1080, so only the `tier_h <= 1080` clause offers it.
        assert!(tier_offered(381, ExportTier::Hd1080p60));
        // Zero source height: 2 * 0 = 0, so 720p and 1080p stay offered; both taller tiers hide.
        assert!(tier_offered(0, ExportTier::Hd720p30));
        assert!(tier_offered(0, ExportTier::Hd1080p60));
        assert!(!tier_offered(0, ExportTier::Qhd1440p60));
        assert!(!tier_offered(0, ExportTier::Uhd4k60));
        // The doubled height is computed in u64, so the largest u32 cannot overflow.
        assert!(tier_offered(u32::MAX, ExportTier::Uhd4k60));
    }

    #[test]
    fn offered_tier_keeps_a_selection_the_source_fills() {
        assert_eq!(offered_tier(1440, ExportTier::Uhd4k60), ExportTier::Uhd4k60);
        assert_eq!(
            offered_tier(720, ExportTier::Qhd1440p60),
            ExportTier::Qhd1440p60
        );
        assert_eq!(
            offered_tier(360, ExportTier::Hd720p30),
            ExportTier::Hd720p30
        );
    }

    #[test]
    fn offered_tier_falls_back_to_the_highest_offered_tier() {
        // 4K at 720 is hidden (2160 > 1440); 1440p is the highest tier the 2.0x rule allows.
        assert_eq!(
            offered_tier(720, ExportTier::Uhd4k60),
            ExportTier::Qhd1440p60
        );
        // At 540 both taller tiers are hidden, so 1080p is the highest offered.
        assert_eq!(
            offered_tier(540, ExportTier::Uhd4k60),
            ExportTier::Hd1080p60
        );
        assert_eq!(
            offered_tier(540, ExportTier::Qhd1440p60),
            ExportTier::Hd1080p60
        );
        // A zero-height source offers only the tiers at or below 1080p.
        assert_eq!(offered_tier(0, ExportTier::Uhd4k60), ExportTier::Hd1080p60);
    }

    /// The offered flags in `offered_tiers` order: 4K60, 1440p60, 1080p60, 720p30.
    fn offered_flags(src_h: u32) -> [bool; 4] {
        offered_tiers(src_h).map(|(_, offered)| offered)
    }

    #[test]
    fn offered_tiers_flip_at_the_two_x_boundaries() {
        type Case<'a> = (&'a str, u32, [bool; 4]);
        let cases: [Case<'_>; 4] = [
            ("1440p at 719", 719, [false, false, true, true]),
            ("1440p at 720", 720, [false, true, true, true]),
            ("4K at 1079", 1079, [false, true, true, true]),
            ("4K at 1080", 1080, [true, true, true, true]),
        ];
        for (name, src_h, want) in cases {
            assert_eq!(offered_flags(src_h), want, "{name}");
        }
    }

    #[test]
    fn offered_tiers_handles_zero_and_the_largest_source() {
        assert_eq!(offered_flags(0), [false, false, true, true]);
        assert_eq!(offered_flags(u32::MAX), [true, true, true, true]);
    }

    #[test]
    fn offered_tiers_offers_a_hidden_tier_again_when_the_source_grows() {
        assert_eq!(offered_flags(540), [false, false, true, true]);
        assert_eq!(offered_flags(1080), [true, true, true, true]);
        assert_eq!(offered_flags(540), [false, false, true, true]);
    }

    #[test]
    fn offered_tiers_lists_every_tier_from_the_highest() {
        let tiers = offered_tiers(0).map(|(tier, _)| tier);
        assert_eq!(
            tiers,
            [
                ExportTier::Uhd4k60,
                ExportTier::Qhd1440p60,
                ExportTier::Hd1080p60,
                ExportTier::Hd720p30,
            ]
        );
    }
}

#[cfg(test)]
mod cap_reached_byte_term_tests {
    use super::*;

    #[test]
    fn cap_reached_for_byte_term_flips_at_128_mib_with_5_percent_cases() {
        // 30 s at 60 fps allows 1800 frames, so 10 frames leaves only the byte term live.
        let duration = CaptureDuration::FixedSecs(30);
        assert!(!cap_reached_for(duration, 60, 10, 134_217_727));
        assert!(cap_reached_for(duration, 60, 10, 134_217_728));
        assert!(!cap_reached_for(duration, 60, 10, 127_506_841));
        assert!(cap_reached_for(duration, 60, 10, 141_028_614));
    }
}

#[cfg(test)]
mod frame_ts_tie_tests {
    use super::*;

    #[test]
    fn frame_timestamp_rounds_exact_half_up_at_128_fps() {
        // 1_000_000 mod 128 = 64 = fps / 2, so frames 1 and 3 are exact ties.
        assert_eq!(frame_timestamp_us_for(1, 128), 7813);
        assert_eq!(frame_timestamp_us_for(3, 128), 23_438);
    }

    #[test]
    fn frame_timestamp_exact_multiple_at_128_fps_is_unchanged() {
        assert_eq!(frame_timestamp_us_for(2, 128), 15_625);
    }
}
