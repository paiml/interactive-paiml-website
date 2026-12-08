//! Fixed 30 Hz capture cadence, WebCodecs codec probe order, backpressure bounds,
//! manual recording limits, and MediaRecorder fallback selection.

/// Target capture and output frame rate (30 fps).
pub const EXPORT_FPS: u32 = 30;

/// Target H.264 bitrate in bits per second (6 Mbps).
pub const EXPORT_BITRATE_BPS: u32 = 6_000_000;

/// Microseconds per frame at 30 fps (`1_000_000 / 30 = 33_333 us`).
pub const FRAME_DURATION_US: i64 = 33_333;

/// Media ticks per frame in 90 kHz clock (`90_000 / 30 = 3_000`).
pub const FRAME_DURATION_TICKS_90K: u32 = 3_000;

/// Keyframe cadence: IDR keyframe every 60 frames (2.0 seconds at 30 fps).
pub const KEYFRAME_INTERVAL: u32 = 60;

/// Maximum pending frames in `VideoEncoder.encodeQueueSize` before awaiting `ondequeue`.
pub const MAX_ENCODE_QUEUE: u32 = 8;

/// Maximum in-flight frames between main thread and Dedicated Worker encoder pipeline.
pub const MAX_IN_FLIGHT: u32 = 4;

/// Hard duration cap in `Manual` recording mode (120 seconds).
pub const MAX_MANUAL_SECS: u32 = 120;

/// Hard byte cap in `Manual` recording mode (128 MiB).
pub const MAX_MANUAL_BYTES: usize = 128 * 1024 * 1024;

/// WebCodecs H.264 codec probe order (`1920x1080 @ 30fps`, `latencyMode: "realtime"`).
pub const AVC_CODEC_PROBES: &[&str] = &[
    "avc1.42E02A",
    "avc1.42E029",
    "avc1.64002A",
    "avc1.640029",
    "avc1.42E028",
    "avc1.640028",
];

/// MediaRecorder fallback candidate MIME types in preference order.
pub const RECORDER_MIME_PROBES: &[(&str, &str, &str)] = &[
    ("video/mp4;codecs=avc1", "mp4", "video/mp4"),
    ("video/webm;codecs=vp9", "webm", "video/webm"),
    ("video/webm", "webm", "video/webm"),
];

/// User-selected recording duration mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureDuration {
    /// Fixed duration in seconds (`5`, `10`, `15`, or `30`).
    FixedSecs(u32),
    /// Manual start/stop recording capped at `MAX_MANUAL_SECS` / `MAX_MANUAL_BYTES`.
    Manual,
}

impl CaptureDuration {
    /// Parse `<select>` option value (`"5"`, `"10"`, `"15"`, `"30"`, `"manual"`).
    #[must_use]
    pub fn from_value(val: &str) -> Self {
        match val.trim_ascii() {
            "5" | "5s" | "5S" => Self::FixedSecs(5),
            "15" | "15s" | "15S" => Self::FixedSecs(15),
            "30" | "30s" | "30S" => Self::FixedSecs(30),
            "manual" | "Manual" | "MANUAL" => Self::Manual,
            _ => Self::FixedSecs(10),
        }
    }

    /// Maximum number of frames to capture at 30 fps.
    #[must_use]
    pub const fn max_frames(self) -> u32 {
        match self {
            Self::FixedSecs(s) => s * EXPORT_FPS,
            Self::Manual => MAX_MANUAL_SECS * EXPORT_FPS,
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

/// Compute frame timestamp in microseconds for `frame_idx`.
#[must_use]
pub const fn frame_timestamp_us(frame_idx: u32) -> i64 {
    (frame_idx as i64) * FRAME_DURATION_US
}

/// True if `frame_idx` should request an IDR keyframe (`frame_idx % 60 == 0`).
#[must_use]
pub const fn is_keyframe_index(frame_idx: u32) -> bool {
    frame_idx.is_multiple_of(KEYFRAME_INTERVAL)
}

/// True when `encodeQueueSize` requires awaiting `ondequeue` backpressure.
#[must_use]
pub const fn needs_backpressure(queue_size: u32) -> bool {
    queue_size >= MAX_ENCODE_QUEUE
}

/// Work held back while the encoder queue is full.
///
/// Counts worker frame `ack`s, or the main-thread's next capture tick.
/// `VideoEncoder.ondequeue` is a single slot, so the holder installs one handler
/// and this gate counts everything waiting on it.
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

/// True if recording must stop because frame count or manual byte cap was reached.
#[must_use]
pub const fn cap_reached(
    duration: CaptureDuration,
    frames_encoded: u32,
    payload_bytes: usize,
) -> bool {
    frames_encoded >= duration.max_frames()
        || (duration.is_manual() && payload_bytes >= MAX_MANUAL_BYTES)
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

/// Format an ASCII-only progress status line for `<output>` (zero `core::fmt::float`).
#[must_use]
pub fn format_progress(duration: CaptureDuration, frames: u32, mode_tag: &str) -> String {
    let tenths = u64::from(frames) * 10 / u64::from(EXPORT_FPS);
    let secs_whole = tenths / 10;
    let secs_frac = tenths % 10;
    let mut out = String::with_capacity(64);
    match duration {
        CaptureDuration::FixedSecs(total_s) => {
            let total_f = total_s * EXPORT_FPS;
            let pct = (u64::from(frames) * 100 / u64::from(total_f.max(1))).min(100);
            out.push_str("Encoding ");
            out.push_str(mode_tag);
            out.push_str(": ");
            push_u64(&mut out, u64::from(frames));
            out.push('/');
            push_u64(&mut out, u64::from(total_f));
            out.push_str(" (");
            push_u64(&mut out, pct);
            out.push_str("%) | ");
            push_u64(&mut out, secs_whole);
            out.push('.');
            push_u64(&mut out, secs_frac);
            out.push('s');
        }
        CaptureDuration::Manual => {
            out.push_str("Recording ");
            out.push_str(mode_tag);
            out.push_str(": ");
            push_u64(&mut out, u64::from(frames));
            out.push_str(" frames | ");
            push_u64(&mut out, secs_whole);
            out.push('.');
            push_u64(&mut out, secs_frac);
            out.push_str("s (max ");
            push_u64(&mut out, u64::from(MAX_MANUAL_SECS));
            out.push_str("s)");
        }
    }
    out
}

/// Progress percentage (`0..=100`) for determinate durations, or `None` for `Manual` (indeterminate).
#[must_use]
pub const fn progress_percent(duration: CaptureDuration, frames: u32) -> Option<u32> {
    match duration {
        CaptureDuration::FixedSecs(total_s) => {
            let total_f = total_s * EXPORT_FPS;
            if total_f == 0 {
                return Some(100);
            }
            let pct = (frames as u64 * 100) / (total_f as u64);
            Some(if pct > 100 { 100 } else { pct as u32 })
        }
        CaptureDuration::Manual => None,
    }
}

/// Format an ASCII-only progress status line with live fps, MB, and ETA (zero `core::fmt::float`).
#[must_use]
pub fn format_progress_telemetry(
    duration: CaptureDuration,
    frames: u32,
    elapsed_ms: u64,
    payload_bytes: usize,
    mode_tag: &str,
) -> String {
    let mut out = format_progress(duration, frames, mode_tag);
    if elapsed_ms >= 100 && frames > 0 {
        let fps = (u64::from(frames) * 1000) / elapsed_ms;
        out.push_str(" | ");
        push_u64(&mut out, fps);
        out.push_str(" fps");
    }
    if payload_bytes > 0 {
        let tenths_mb = ((payload_bytes as u64) * 10) / (1024 * 1024);
        out.push_str(" | ");
        push_u64(&mut out, tenths_mb / 10);
        out.push('.');
        push_u64(&mut out, tenths_mb % 10);
        out.push_str(" MB");
    }
    if let CaptureDuration::FixedSecs(total_s) = duration {
        let total_f = total_s * EXPORT_FPS;
        if frames > 0 && frames < total_f && elapsed_ms >= 100 {
            let rem_frames = u64::from(total_f - frames);
            let eta_secs = (rem_frames * elapsed_ms).div_ceil(u64::from(frames) * 1000);
            out.push_str(" | ETA ");
            push_u64(&mut out, eta_secs);
            out.push('s');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_parsing_and_caps() {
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

        assert_eq!(CaptureDuration::FixedSecs(10).max_frames(), 300);
        assert_eq!(CaptureDuration::Manual.max_frames(), 3600);
        assert!(!CaptureDuration::FixedSecs(5).is_manual());
        assert!(CaptureDuration::Manual.is_manual());

        assert!(!cap_reached(CaptureDuration::FixedSecs(5), 149, 0));
        assert!(cap_reached(CaptureDuration::FixedSecs(5), 150, 0));
        assert!(!cap_reached(
            CaptureDuration::Manual,
            100,
            MAX_MANUAL_BYTES - 1
        ));
        assert!(cap_reached(CaptureDuration::Manual, 100, MAX_MANUAL_BYTES));
    }

    #[test]
    fn cadence_timing_backpressure_and_probes() {
        assert_eq!(AVC_CODEC_PROBES.len(), 6);
        assert_eq!(AVC_CODEC_PROBES[0], "avc1.42E02A");
        assert_eq!(AVC_CODEC_PROBES[5], "avc1.640028");
        assert_eq!(frame_timestamp_us(0), 0);
        assert_eq!(frame_timestamp_us(30), 999_990);
        assert!(is_keyframe_index(0));
        assert!(!is_keyframe_index(1));
        assert!(is_keyframe_index(60));
        assert!(!needs_backpressure(7));
        assert!(needs_backpressure(8));
    }

    /// F1: every frame encoded while the queue is full must still be acked by the
    /// dequeue that follows, or the main thread waits at `MAX_IN_FLIGHT` forever.
    #[test]
    fn backpressure_gate_releases_every_held_ack() {
        let mut gate = BackpressureGate::default();
        for _ in 0..MAX_IN_FLIGHT {
            gate.hold();
            assert_eq!(gate.release(MAX_ENCODE_QUEUE), 0);
        }
        assert_eq!(gate.release(MAX_ENCODE_QUEUE - 1), MAX_IN_FLIGHT);
        assert_eq!(gate.release(0), 0);
        gate.hold();
        assert_eq!(gate.release(0), 1);
        assert_ne!(format!("{gate:?}"), "");
    }

    #[test]
    fn fallback_picker_and_progress_strings() {
        let pick =
            |needle: &str| pick_recorder_fallback(|m| !needle.is_empty() && m.contains(needle));
        let mp4 = pick("video/mp4").expect("mp4");
        assert_eq!(mp4.extension, "mp4");
        assert_eq!(mp4.blob_mime, "video/mp4");
        assert_eq!(mp4.codec_mime, "video/mp4;codecs=avc1");
        let mp4_copy = mp4;
        assert_eq!(mp4, mp4_copy);
        assert_ne!(format!("{mp4:?}"), "");
        assert_eq!(CaptureDuration::Manual, CaptureDuration::Manual);
        assert_ne!(CaptureDuration::Manual, CaptureDuration::FixedSecs(5));
        assert_ne!(
            CaptureDuration::FixedSecs(5),
            CaptureDuration::FixedSecs(10)
        );
        assert_ne!(format!("{:?}", CaptureDuration::Manual), "");
        assert_eq!(CaptureDuration::FixedSecs(5), CaptureDuration::FixedSecs(5));
        assert_ne!(format!("{:?}", CaptureDuration::FixedSecs(5)), "");
        assert!(cap_reached(CaptureDuration::Manual, 3600, 0));

        let vp9 = pick("vp9").expect("vp9");
        assert_ne!(mp4, vp9);
        let diff_ext = FallbackFormat {
            codec_mime: mp4.codec_mime,
            extension: "mkv",
            blob_mime: mp4.blob_mime,
        };
        let diff_blob = FallbackFormat {
            codec_mime: mp4.codec_mime,
            extension: mp4.extension,
            blob_mime: "video/ogg",
        };
        assert_ne!(mp4, diff_ext);
        assert_ne!(mp4, diff_blob);
        assert_eq!(vp9.extension, "webm");
        assert_eq!(vp9.blob_mime, "video/webm");

        let webm = pick("video/webm").expect("webm");
        assert_eq!(webm.extension, "webm");
        assert_eq!(webm.blob_mime, "video/webm");

        assert!(pick("").is_none());

        let mut zero_buf = String::new();
        push_u64(&mut zero_buf, 0);
        assert_eq!(zero_buf, "0");

        let p_fixed = format_progress(CaptureDuration::FixedSecs(10), 150, "1080p MP4");
        assert!(p_fixed.is_ascii());
        assert!(p_fixed.contains("150/300 (50%)"));

        let p_manual = format_progress(CaptureDuration::Manual, 45, "1080p MP4");
        assert!(p_manual.is_ascii());
        assert!(p_manual.contains("45 frames"));

        assert_eq!(MAX_IN_FLIGHT, 4);
        assert_eq!(
            progress_percent(CaptureDuration::FixedSecs(10), 150),
            Some(50)
        );
        assert_eq!(
            progress_percent(CaptureDuration::FixedSecs(10), 400),
            Some(100)
        );
        assert_eq!(
            progress_percent(CaptureDuration::FixedSecs(0), 0),
            Some(100)
        );
        assert_eq!(progress_percent(CaptureDuration::Manual, 45), None);

        let t_fixed = format_progress_telemetry(
            CaptureDuration::FixedSecs(10),
            150,
            2_500,
            2 * 1024 * 1024 + 512 * 1024,
            "1080p MP4 (Worker)",
        );
        assert!(t_fixed.is_ascii());
        assert!(t_fixed.contains("60 fps"));
        assert!(t_fixed.contains("2.5 MB"));
        assert!(t_fixed.contains("ETA 3s"));

        let t_done =
            format_progress_telemetry(CaptureDuration::FixedSecs(10), 300, 5_000, 0, "1080p MP4");
        assert!(!t_done.contains("ETA"));
        assert!(!t_done.contains("MB"));

        let t_early = format_progress_telemetry(CaptureDuration::Manual, 1, 50, 0, "1080p MP4");
        assert!(!t_early.contains("fps"));
    }
}
