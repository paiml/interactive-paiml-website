//! `sim-scenario-v1` ordered beat-driven deterministic scenario runner and
//! `share-hook` / `lecture` profile & matte URL pill validation.

use std::collections::BTreeMap;

use crate::hash::digest_hex;
use crate::product::SimProduct;
use crate::state::{CameraState, ContractError, SimStateV1};

/// Maximum timestamp for the opening *in media res* viral hook beat (`share-hook` profile).
pub const SHARE_HOOK_OPENING_WINDOW_S: f64 = 3.0;
pub const SHARE_HOOK_MIN_S: f64 = 12.0;
pub const SHARE_HOOK_MAX_S: f64 = 15.0;
/// Minimum & maximum durations for `lecture` (60–120s).
pub const LECTURE_MIN_S: f64 = 60.0;
pub const LECTURE_MAX_S: f64 = 120.0;
/// Fixed matte URL pill height in pixels.
pub const MATTE_PILL_HEIGHT_PX: u32 = 38;
/// Minimum legible matte URL pill font size at 480px viewport width.
pub const MATTE_PILL_MIN_FONT_PX_AT_480: u32 = 14;

/// Video capture / scenario execution profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioProfile {
    /// 12–15s *in media res* social / viral share hook.
    ShareHook,
    /// 60–120s course / lecture master capture.
    Lecture,
}

impl ScenarioProfile {
    #[must_use]
    pub fn duration_bounds(self) -> (f64, f64) {
        match self {
            Self::ShareHook => (SHARE_HOOK_MIN_S, SHARE_HOOK_MAX_S),
            Self::Lecture => (LECTURE_MIN_S, LECTURE_MAX_S),
        }
    }
}

/// Bottom matte URL pill typography & geometry contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MattePillSpec {
    pub height_px: u32,
    pub font_px_at_480: u32,
    pub url_text: String,
}

impl MattePillSpec {
    #[must_use]
    pub fn standard(url_text: impl Into<String>) -> Self {
        Self {
            height_px: MATTE_PILL_HEIGHT_PX,
            font_px_at_480: MATTE_PILL_MIN_FONT_PX_AT_480,
            url_text: url_text.into(),
        }
    }
}

/// A single choreographed beat in a `SimScenarioV1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    pub at_s: f64,
    pub param_changes: BTreeMap<String, f64>,
    pub commands: Vec<String>,
    pub camera_target: Option<CameraState>,
    pub camera_ease_ms: u32,
    pub label_anchor: String,
    pub narration: String,
    pub expected_hash: Option<[u8; 32]>,
}

/// Ordered beat-driven simulation scenario (`sim-scenario-v1`).
#[derive(Clone, Debug, PartialEq)]
pub struct SimScenarioV1 {
    pub page_id: String,
    pub profile: ScenarioProfile,
    pub initial_state: SimStateV1,
    pub seed: u64,
    pub fps: u32,
    pub duration_s: f64,
    pub matte_pill: MattePillSpec,
    pub beats: Vec<Beat>,
}

/// Deterministic receipt emitted at each beat boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeatReceipt {
    pub beat_index: usize,
    pub at_ms: u64,
    pub state_hash: [u8; 32],
    pub checks_passed: bool,
}

fn validate_matte_pill(pill: &MattePillSpec) -> Result<(), ContractError> {
    if pill.height_px != MATTE_PILL_HEIGHT_PX {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "matte_pill_height",
            pill.height_px.to_string(),
        ));
    }
    if pill.font_px_at_480 < MATTE_PILL_MIN_FONT_PX_AT_480 {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "matte_pill_font_too_small",
            pill.font_px_at_480.to_string(),
        ));
    }
    if pill.url_text.is_empty() {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "matte_pill_empty_url",
            "<empty>",
        ));
    }
    Ok(())
}

fn validate_beat_ordering(beats: &[Beat], duration_s: f64) -> Result<(), ContractError> {
    let mut prev_t: Option<f64> = None;
    for beat in beats {
        if !beat.at_s.is_finite() || beat.at_s < 0.0 || beat.at_s > duration_s {
            return Err(ContractError::new(
                "sim-scenario-v1",
                "beat_time_out_of_range",
                beat.at_s.to_string(),
            ));
        }
        if let Some(pt) = prev_t {
            if beat.at_s <= pt {
                return Err(ContractError::new(
                    "sim-scenario-v1",
                    "beats_not_strictly_ordered",
                    format!("{pt} >= {}", beat.at_s),
                ));
            }
        }
        prev_t = Some(beat.at_s);
    }
    Ok(())
}

fn validate_beats(
    beats: &[Beat],
    duration_s: f64,
    profile: ScenarioProfile,
) -> Result<(), ContractError> {
    if beats.is_empty() {
        return Err(ContractError::new("sim-scenario-v1", "empty_beats", "0"));
    }
    if profile == ScenarioProfile::ShareHook
        && !beats.iter().any(|b| b.at_s <= SHARE_HOOK_OPENING_WINDOW_S)
    {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "share_hook_missing_3s_beat",
            beats[0].at_s.to_string(),
        ));
    }
    validate_beat_ordering(beats, duration_s)
}

/// Validate `sim-scenario-v1` invariants (profile duration, ordered beats, matte pill, fps).
pub fn validate_scenario(sc: &SimScenarioV1) -> Result<(), ContractError> {
    if sc.page_id.is_empty() {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "empty_page_id",
            "<empty>",
        ));
    }
    if sc.fps == 0 || sc.fps > 120 {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "invalid_fps",
            sc.fps.to_string(),
        ));
    }
    let (min_s, max_s) = sc.profile.duration_bounds();
    if !sc.duration_s.is_finite() || sc.duration_s < min_s || sc.duration_s > max_s {
        return Err(ContractError::new(
            "sim-scenario-v1",
            "profile_duration_out_of_bounds",
            sc.duration_s.to_string(),
        ));
    }
    validate_matte_pill(&sc.matte_pill)?;
    validate_beats(&sc.beats, sc.duration_s, sc.profile)
}

/// Apply a beat's parameter and camera changes, if it has any, through an exported state.
fn apply_beat<P: SimProduct>(product: &mut P, beat: &Beat) -> Result<(), ContractError> {
    if beat.param_changes.is_empty() && beat.camera_target.is_none() {
        return Ok(());
    }
    let mut st = product.export_state();
    for (k, v) in &beat.param_changes {
        st.params.insert(k.clone(), *v);
    }
    if let Some(cam) = &beat.camera_target {
        st.camera = Some(cam.clone());
    }
    product.import_state(&st)
}

/// Execute `scenario` deterministically on `product`, returning receipts at every beat boundary.
pub fn run_scenario<P: SimProduct>(
    product: &mut P,
    scenario: &SimScenarioV1,
) -> Result<Vec<BeatReceipt>, ContractError> {
    validate_scenario(scenario)?;
    product.import_state(&scenario.initial_state)?;

    let dt = 1.0 / f64::from(scenario.fps);
    let mut current_frame: u64 = 0;
    let mut receipts = Vec::with_capacity(scenario.beats.len());

    for (idx, beat) in scenario.beats.iter().enumerate() {
        let target_frame = (beat.at_s * f64::from(scenario.fps)).round() as u64;
        while current_frame < target_frame {
            product.step_tick(dt);
            current_frame += 1;
        }
        apply_beat(product, beat)?;
        let hash = product.state_hash();
        if beat.expected_hash.is_some_and(|expected| hash != expected) {
            return Err(ContractError::new(
                "sim-scenario-v1",
                "beat_hash_mismatch",
                format!("beat={idx} got={}", digest_hex(&hash)),
            ));
        }
        let checks_passed = product.checks().iter().all(|c| c.passed);
        receipts.push(BeatReceipt {
            beat_index: idx,
            at_ms: (beat.at_s * 1000.0).round() as u64,
            state_hash: hash,
            checks_passed,
        });
    }

    Ok(receipts)
}

/// Run `scenario` twice on two independent fresh instances and assert beat-boundary SHA-256 identity.
pub fn verify_deterministic_scenario<P: SimProduct, F: Fn() -> P>(
    factory: F,
    scenario: &SimScenarioV1,
) -> Result<Vec<BeatReceipt>, ContractError> {
    verify_deterministic_dyn(&factory, scenario)
}

fn verify_deterministic_dyn<P: SimProduct>(
    factory: &dyn Fn() -> P,
    scenario: &SimScenarioV1,
) -> Result<Vec<BeatReceipt>, ContractError> {
    let mut a = factory();
    let mut b = factory();
    let ra = run_scenario(&mut a, scenario)?;
    let rb = run_scenario(&mut b, scenario)?;
    for (x, y) in ra.iter().zip(rb.iter()) {
        if x.state_hash != y.state_hash {
            return Err(ContractError::new(
                "sim-scenario-v1",
                "nondeterministic_beat_hash",
                format!("beat={}", x.beat_index),
            ));
        }
    }
    Ok(ra)
}

#[cfg(test)]
mod scenario_bounds_beat_order_pins {
    use super::*;

    fn beat(at_s: f64) -> Beat {
        Beat {
            at_s,
            param_changes: BTreeMap::new(),
            commands: Vec::new(),
            camera_target: None,
            camera_ease_ms: 0,
            label_anchor: String::new(),
            narration: String::new(),
            expected_hash: None,
        }
    }

    #[test]
    fn duration_bounds_and_beat_order_pins() {
        assert_eq!(ScenarioProfile::ShareHook.duration_bounds(), (12.0, 15.0));
        assert_eq!(ScenarioProfile::Lecture.duration_bounds(), (60.0, 120.0));
        let err = |inv, obs| Err::<(), _>(ContractError::new("sim-scenario-v1", inv, obs));
        assert_eq!(
            validate_beat_ordering(&[beat(1.0), beat(1.0)], 15.0),
            err("beats_not_strictly_ordered", "1 >= 1")
        );
        assert_eq!(
            validate_beat_ordering(&[beat(-0.5)], 15.0),
            err("beat_time_out_of_range", "-0.5")
        );
        assert_eq!(
            validate_beat_ordering(&[beat(15.5)], 15.0),
            err("beat_time_out_of_range", "15.5")
        );
        assert_eq!(
            validate_beat_ordering(&[beat(0.0), beat(15.0)], 15.0),
            Ok(())
        );
    }
}

#[cfg(test)]
mod fps_cap_and_share_hook_duration_edge_pins {
    use super::*;

    fn scenario(fps: u32, duration_s: f64) -> SimScenarioV1 {
        SimScenarioV1 {
            page_id: "edge-page".into(),
            profile: ScenarioProfile::ShareHook,
            initial_state: SimStateV1::new("edge-page", "pr", 1),
            seed: 1,
            fps,
            duration_s,
            matte_pill: MattePillSpec::standard("example.com"),
            beats: vec![Beat {
                at_s: 1.0,
                param_changes: BTreeMap::new(),
                commands: Vec::new(),
                camera_target: None,
                camera_ease_ms: 0,
                label_anchor: String::new(),
                narration: String::new(),
                expected_hash: None,
            }],
        }
    }

    #[test]
    fn fps_120_and_119_accepted() {
        assert!(validate_scenario(&scenario(120, 13.5)).is_ok());
        assert!(validate_scenario(&scenario(119, 13.5)).is_ok());
    }

    #[test]
    fn fps_121_refused() {
        assert!(validate_scenario(&scenario(121, 13.5)).is_err());
    }

    #[test]
    fn share_hook_min_12_accepted_and_11_4_refused() {
        assert!(validate_scenario(&scenario(30, 12.0)).is_ok());
        assert!(validate_scenario(&scenario(30, 11.4)).is_err());
    }

    #[test]
    fn share_hook_max_15_accepted_and_15_75_refused() {
        assert!(validate_scenario(&scenario(30, 15.0)).is_ok());
        assert!(validate_scenario(&scenario(30, 15.75)).is_err());
    }
}
