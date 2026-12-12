//! Shared provable simulation contracts for `interactive.paiml.com`:
//! - `sim-state-v1`: Canonical Preset-Delta codec, URL/file deflate-raw transport,
//!   streaming inflate bomb guard, parameter clamping, and non-autorun script isolation.
//! - `sim-product-v1`: `SimProduct` trait + `CommandCap` / `ManifestCap` / `Camera3dCap`.
//! - `sim-scenario-v1`: Ordered beat-driven deterministic scenario runner & profile checks.
//! - `sim-lab-v1`: Track E Coursera lab pack verifier & seed-varied quiz exporter.
//! - 2-part WebGL visual parity verifier.

#![forbid(unsafe_code)]

pub mod hash;
pub mod lab;
pub mod parity;
pub mod product;
pub mod scenario;
pub mod state;

pub use hash::{digest_hex, sha256, sha256_hex};
pub use lab::{
    export_coursera_markdown, validate_lab_pack, verify_lab_pack, yaml_escape, LabPackV1, LabTask,
    LabVerificationReport, SeededQuizItem, MAX_LAB_TASKS, MIN_LAB_TASKS,
};
pub use parity::{
    verify_visual_parity, ParityReport, RgbaFrame, TokenParity, GROUND_RGB, SOVEREIGN_TOKENS,
    TOKEN_MSAA_NOISE_FLOOR_PX,
};
pub use product::{
    Camera3dCap, CheckResult, CommandCap, CommandOutput, ControlSpec, ManifestCap, ManifestDiff,
    ProductMeta, SimProduct,
};
pub use scenario::{
    run_scenario, validate_scenario, verify_deterministic_scenario, Beat, BeatReceipt,
    MattePillSpec, ScenarioProfile, SimScenarioV1, SHARE_HOOK_OPENING_WINDOW_S,
};
pub use state::{
    base64url_decode, base64url_encode, decode_file, decode_url, deflate_raw, encode_url_or_file,
    format_canonical_f64, normalize_finite, streaming_inflate_capped, CameraState, ContractError,
    EncodedState, SimStateV1, FILE_MAGIC, MAX_FILE_ENCODED_BYTES, MAX_FILE_INFLATE_BYTES,
    MAX_URL_ENCODED_BYTES, MAX_URL_INFLATE_BYTES, SIM_STATE_SCHEMA_V1,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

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
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    fn decode_encoded(enc: EncodedState) -> SimStateV1 {
        match enc {
            EncodedState::Url(frag) => {
                assert!(frag.starts_with("#s="));
                assert!(frag.len() < MAX_URL_ENCODED_BYTES);
                decode_url(&frag).expect("decode url")
            }
            EncodedState::File(bytes) => {
                assert!(bytes.starts_with(FILE_MAGIC));
                decode_file(&bytes).expect("decode file")
            }
        }
    }

    #[test]
    fn sim_state_canonical_round_trip_and_neg_zero_normalization() {
        // Cover script: None / camera: None / patches: None serialization path
        let minimal = SimStateV1::new("min", "base", 0);
        assert!(minimal
            .to_canonical_json()
            .expect("min json")
            .contains("\"params\":{}"));

        let mut st = SimStateV1::new("webos-shell", "glass-hook", 42);
        st.params.insert("z_rate".into(), -0.0);
        st.params.insert("alpha".into(), 1.25);
        st.camera = Some(CameraState {
            pos: [-0.0, 4.5, 8.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov: 45.0,
        });
        let mut patches = BTreeMap::new();
        patches.insert("a".into(), "line1\nline2\t\"q\"\\\r\x01".into());
        patches.insert("b".into(), "ok".into());
        st.patches = Some(patches);
        st.script = Some("echo hi".into());
        st.script_armed = true; // Must reset to false on decode!

        let json = st.to_canonical_json().expect("canonical json");
        // Verify exact key ordering and -0.0 -> 0
        assert!(json.starts_with("{\"schema\":1,\"page_id\":\"webos-shell\",\"preset_id\":\"glass-hook\",\"seed\":42,\"params\":{\"alpha\":1.25,\"z_rate\":0}"));
        assert!(!json.contains("-0"));

        let decoded = SimStateV1::from_canonical_json(&json).expect("decode json");
        assert!(!decoded.script_armed);
        assert_eq!(decoded.params.get("z_rate"), Some(&0.0));
        assert!(!decoded.params["z_rate"].is_sign_negative());
        assert_eq!(decoded.patches, st.patches);
        assert_eq!(decoded.script.as_deref(), Some("echo hi"));
        assert_eq!(
            decoded.canonical_hash().expect("h1"),
            st.canonical_hash().expect("h2")
        );

        // URL round-trip
        let enc = encode_url_or_file(&st).expect("encode url");
        assert!(matches!(enc, EncodedState::Url(_)));
        let udec = decode_encoded(enc);
        assert!(!udec.script_armed);
        assert_eq!(udec.page_id, "webos-shell");
    }

    #[test]
    fn sim_state_url_overflows_to_file_and_clamps_params() {
        let mut st = SimStateV1::new("k8s-rack", "surge", 7);
        // Generate incompressible pseudo-random bytes so deflate exceeds 2000 B URL cap
        let mut big = String::new();
        let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..3200 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            big.push((b'A' + (x % 26) as u8) as char);
        }
        st.script = Some(big);
        st.params.insert("load".into(), 999.0);
        st.params.insert("neg".into(), -0.0);

        let specs = vec![
            ControlSpec {
                key: "load",
                label: "Load",
                min: 0.0,
                max: 10.0,
                step: 0.5,
                default: 1.0,
                unit: "x",
            },
            ControlSpec {
                key: "neg",
                label: "Neg",
                min: 0.0,
                max: 5.0,
                step: 1.0,
                default: 0.0,
                unit: "",
            },
            ControlSpec {
                key: "absent",
                label: "Absent",
                min: 0.0,
                max: 1.0,
                step: 0.1,
                default: 0.5,
                unit: "",
            },
        ];
        st.clamp_params(&specs);
        assert_eq!(st.params["load"], 10.0);
        assert_eq!(st.params["neg"], 0.0);

        let fenc = encode_url_or_file(&st).expect("encode file");
        assert!(matches!(fenc, EncodedState::File(_)));
        let fdec = decode_encoded(fenc);
        assert!(!fdec.script_armed);
        assert_eq!(fdec.page_id, "k8s-rack");
    }

    #[test]
    fn falsify_sim_state_refuses_nan_inf_unknown_fields_and_wrong_schema() {
        let mut bad = SimStateV1::new("p", "pr", 1);
        bad.params.insert("x".into(), f64::NAN);
        let err = bad.to_canonical_json().unwrap_err();
        assert!(err
            .to_string()
            .contains("contract: sim-state-v1 FAIL non_finite_float"));

        bad.params.insert("x".into(), f64::INFINITY);
        assert!(bad.to_canonical_json().is_err());

        let mut bad_schema = SimStateV1::new("p", "pr", 1);
        bad_schema.schema = 2;
        assert!(bad_schema
            .to_canonical_json()
            .unwrap_err()
            .to_string()
            .contains("unsupported_schema"));

        let empty_page = SimStateV1::new("", "pr", 1);
        assert!(empty_page.to_canonical_json().is_err());
        let empty_preset = SimStateV1::new("p", "", 1);
        assert!(empty_preset.to_canonical_json().is_err());

        let mut bad_fov = SimStateV1::new("p", "pr", 1);
        bad_fov.camera = Some(CameraState {
            pos: [0.0, 0.0, 5.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov: 180.0,
        });
        assert!(bad_fov.to_canonical_json().is_err());

        // Unknown top-level field
        let unk = r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"evil":1}"#;
        assert!(SimStateV1::from_canonical_json(unk)
            .unwrap_err()
            .to_string()
            .contains("unknown_field evil"));

        // Unknown version
        let v2 = r#"{"schema":2,"page_id":"p","preset_id":"pr","seed":1,"params":{}}"#;
        assert!(SimStateV1::from_canonical_json(v2)
            .unwrap_err()
            .to_string()
            .contains("unsupported_schema 2"));

        // Unknown camera field
        let bad_cam = r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0],"fov":45,"roll":1}}"#;
        assert!(SimStateV1::from_canonical_json(bad_cam)
            .unwrap_err()
            .to_string()
            .contains("unknown_camera_field roll"));

        // Duplicate fields & syntax errors
        for bad_json in [
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{}} trailing"#,
            r#"{"schema":1,"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{}}"#,
            r#"{"schema":1,"page_id":"p","page_id":"q","preset_id":"pr","seed":1,"params":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","preset_id":"q","seed":1,"params":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"seed":2,"params":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"params":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{"a":1,"a":2}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{"a":1e999}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{"a":abc}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{"a":}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{"a":1 x}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{"a":1} x}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"patches":{"a":"1","a":"2"}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"patches":{"a":"1"!}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"patches":{},"patches":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"script":"a","script":"b"}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0],"fov":45}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0],"target":[0,0,0],"up":[0,1,0],"fov":45}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0],"up":[0,1,0],"fov":45}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0],"fov":45,"fov":45}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0],"fov":45},"camera":{"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0],"fov":45}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1]}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0]}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1],"target":[0,0,0],"up":[0,1,0]}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1,"params":{},"camera":{"pos":[0,0,1]!}}"#,
            r#"{"schema":4294967296,"page_id":"p","preset_id":"pr","seed":1,"params":{}}"#,
            r#"{"schema":1,"page_id":"","preset_id":"pr","seed":1,"params":{}}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"","seed":1,"params":{}}"#,
            r#"{"schema":1}"#,
            r#"{"schema":1,"page_id":"p"}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr"}"#,
            r#"{"schema":1,"page_id":"p","preset_id":"pr","seed":1}"#,
            r#"{}"#,
            r#"[]"#,
            r#"{"schema":1!}"#,
            r#"{"schema":1,"page_id":"unterminated"#,
            r#"{"schema":1,"page_id":"bad\"#,
            r#"{"schema":1,"page_id":"bad\x"}"#,
            r#"{"schema":1,"page_id":"\u1"#,
            r#"{"schema":1,"page_id":"bad\uzzzz"}"#,
            r#"{"schema":1,"page_id":"bad\ud800"}"#,
        ] {
            assert!(
                SimStateV1::from_canonical_json(bad_json).is_err(),
                "expected error for {bad_json}"
            );
        }

        // Valid empty patches + slash escape + unicode escape
        let ok_esc = r#"{"schema":1,"page_id":"a\/b","preset_id":"p\u0041","seed":0,"params":{},"patches":{}}"#;
        let parsed = SimStateV1::from_canonical_json(ok_esc).expect("escaped ok");
        assert_eq!(parsed.page_id, "a/b");
        assert_eq!(parsed.preset_id, "pA");
    }

    #[test]
    fn falsify_inflate_bomb_guard_and_codec_errors() {
        // 128 KiB of zeros compresses to < 300 bytes -> URL bomb (> 64 KiB cap)
        let url_bomb = deflate_raw(&vec![b'A'; MAX_URL_INFLATE_BYTES + 8192]);
        assert!(url_bomb.len() < 400);
        let url_frag = format!("#s={}", base64url_encode(&url_bomb));
        let err = decode_url(&url_frag).unwrap_err();
        assert!(err.to_string().contains("inflate_limit_exceeded"));

        // 1.1 MiB of zeros compresses to < 2 KiB -> File bomb (> 1 MiB cap)
        let file_bomb = deflate_raw(&vec![b'B'; MAX_FILE_INFLATE_BYTES + 8192]);
        let mut fbytes = FILE_MAGIC.to_vec();
        fbytes.extend_from_slice(&file_bomb);
        let ferr = decode_file(&fbytes).unwrap_err();
        assert!(ferr.to_string().contains("inflate_limit_exceeded"));

        // Pre-decode input ceiling guards (zero-allocation rejection of 1 MB URL & >2 MiB file)
        let giant_url = format!("#s={}", "A".repeat(1024 * 1024));
        assert!(decode_url(&giant_url)
            .unwrap_err()
            .to_string()
            .contains("url_payload_too_large"));
        let giant_file = vec![0u8; MAX_FILE_ENCODED_BYTES + 1];
        assert!(decode_file(&giant_file)
            .unwrap_err()
            .to_string()
            .contains("file_payload_too_large"));

        // Corrupt / truncated deflate / bad prefix / bad base64url / bad utf8
        assert!(decode_url("no-prefix").is_err());
        assert!(decode_url("#s=a").is_err());
        assert!(decode_url("#s=!!!!").is_err());
        assert!(decode_url("#s=ab!").is_err());
        assert!(decode_url("#s=a!").is_err());
        assert!(decode_url("#s=AAAA").is_err());
        assert!(streaming_inflate_capped(&[], 64).is_err());
        assert!(decode_file(b"BADMAGIC").is_err());

        let non_utf8 = deflate_raw(&[0xff, 0xfe, 0xfd]);
        assert!(decode_url(&format!("#s={}", base64url_encode(&non_utf8))).is_err());
        let mut fnon = FILE_MAGIC.to_vec();
        fnon.extend_from_slice(&non_utf8);
        assert!(decode_file(&fnon).is_err());

        // Exercise base64url len % 3 == 0, 1, 2
        for sample in [b"".as_slice(), b"a", b"ab", b"abc", b"\xfb\xff\xfe"] {
            let e = base64url_encode(sample);
            let d = base64url_decode(&e).expect("b64 decode");
            assert_eq!(d, sample);
        }
    }

    struct DummySim {
        x: f64,
        cam: CameraState,
        nondeterministic: bool,
        salt: u64,
    }

    impl DummySim {
        fn new(nondeterministic: bool, salt: u64) -> Self {
            Self {
                x: 1.0,
                cam: CameraState {
                    pos: [0.0, 2.0, 5.0],
                    target: [0.0, 0.0, 0.0],
                    up: [0.0, 1.0, 0.0],
                    fov: 45.0,
                },
                nondeterministic,
                salt,
            }
        }
    }

    impl SimProduct for DummySim {
        fn meta(&self) -> ProductMeta {
            ProductMeta {
                page_id: "dummy",
                title: "Dummy",
                domain: "test",
                default_preset: "base",
            }
        }
        fn controls(&self) -> Vec<ControlSpec> {
            vec![ControlSpec {
                key: "x",
                label: "X",
                min: 0.0,
                max: 100.0,
                step: 1.0,
                default: 1.0,
                unit: "",
            }]
        }
        fn export_state(&self) -> SimStateV1 {
            let mut s = SimStateV1::new("dummy", "base", 1);
            s.params.insert("x".into(), self.x);
            s.camera = Some(self.cam.clone());
            s
        }
        fn import_state(&mut self, state: &SimStateV1) -> Result<(), ContractError> {
            if let Some(&v) = state.params.get("x") {
                self.x = normalize_finite(v)?;
            }
            if let Some(c) = &state.camera {
                self.cam = c.clone();
            }
            Ok(())
        }
        fn state_hash(&self) -> [u8; 32] {
            let extra = if self.nondeterministic { self.salt } else { 0 };
            sha256(format!("{:.6}:{extra}", self.x).as_bytes())
        }
        fn step_tick(&mut self, dt_s: f64) {
            self.x += dt_s;
        }
        fn checks(&self) -> Vec<CheckResult> {
            vec![CheckResult {
                id: "finite".into(),
                passed: self.x.is_finite(),
                detail: "ok".into(),
            }]
        }
    }

    #[test]
    fn scenario_runner_validates_profiles_beats_and_determinism() {
        let mut init = SimStateV1::new("dummy", "base", 1);
        init.params.insert("x".into(), 2.0);
        let mut b1_params = BTreeMap::new();
        b1_params.insert("x".into(), 10.0);

        let sc = SimScenarioV1 {
            page_id: "dummy".into(),
            profile: ScenarioProfile::ShareHook,
            initial_state: init.clone(),
            seed: 1,
            fps: 30,
            duration_s: 14.0,
            matte_pill: MattePillSpec::standard("interactive.paiml.com/dummy"),
            beats: vec![
                Beat {
                    at_s: 0.0,
                    param_changes: BTreeMap::new(),
                    commands: vec![],
                    camera_target: None,
                    camera_ease_ms: 0,
                    label_anchor: "start".into(),
                    narration: "in media res".into(),
                    expected_hash: None,
                },
                Beat {
                    at_s: 3.0,
                    param_changes: b1_params,
                    commands: vec![],
                    camera_target: Some(CameraState {
                        pos: [1.0, 2.0, 3.0],
                        target: [0.0, 0.0, 0.0],
                        up: [0.0, 1.0, 0.0],
                        fov: 45.0,
                    }),
                    camera_ease_ms: 300,
                    label_anchor: "shift".into(),
                    narration: "camera orbit".into(),
                    expected_hash: None,
                },
            ],
        };

        let mut d = DummySim::new(false, 0);
        assert_eq!(d.meta().page_id, "dummy");
        assert_eq!(d.controls().len(), 1);
        let receipts =
            verify_deterministic_scenario(|| DummySim::new(false, 0), &sc).expect("deterministic");
        assert_eq!(receipts.len(), 2);
        assert_eq!(receipts[0], receipts[0]);
        assert!(!format!("{receipts:?}").is_empty());
        assert!(receipts.iter().all(|r| r.checks_passed));

        // Cover run_scenario validation error & verify_deterministic_scenario second-run error
        let mut sc_bad_fps = sc.clone();
        sc_bad_fps.fps = 0;
        assert!(run_scenario(&mut d, &sc_bad_fps).is_err());

        let flip = std::cell::Cell::new(0u64);
        assert!(verify_deterministic_scenario(
            || {
                let n = flip.get() + 1;
                flip.set(n);
                DummySim::new(n == 2, n)
            },
            &SimScenarioV1 {
                beats: vec![Beat {
                    expected_hash: Some(receipts[0].state_hash),
                    ..sc.beats[0].clone()
                }],
                ..sc.clone()
            }
        )
        .is_err());

        // Cover beat with param_changes but camera_target: None, empty import_state, and NaN beat error
        let mut sc_no_cam = sc.clone();
        sc_no_cam.beats[1].camera_target = None;
        assert!(run_scenario(&mut d, &sc_no_cam).is_ok());
        let empty_st = SimStateV1::new("dummy", "base", 1);
        d.import_state(&empty_st).expect("empty import");
        let mut sc_nan = sc.clone();
        sc_nan.beats[1].param_changes.insert("x".into(), f64::NAN);
        assert!(run_scenario(&mut d, &sc_nan).is_err());

        // Cover beat with empty param_changes + Some(camera_target) & initial_state import error & invalid scenario via verify
        let mut sc_cam_only = sc.clone();
        sc_cam_only.beats[1].param_changes.clear();
        assert!(run_scenario(&mut d, &sc_cam_only).is_ok());

        let mut sc_bad_init = sc.clone();
        sc_bad_init
            .initial_state
            .params
            .insert("x".into(), f64::NAN);
        assert!(run_scenario(&mut d, &sc_bad_init).is_err());
        assert!(verify_deterministic_scenario(|| DummySim::new(false, 0), &sc_bad_init).is_err());

        // Expected hash match & mismatch falsifier
        let mut sc_ok = sc.clone();
        sc_ok.beats[1].expected_hash = Some(receipts[1].state_hash);
        assert!(run_scenario(&mut DummySim::new(false, 0), &sc_ok).is_ok());

        let mut sc_bad_hash = sc.clone();
        sc_bad_hash.beats[1].expected_hash = Some([0xff; 32]);
        assert!(run_scenario(&mut DummySim::new(false, 0), &sc_bad_hash).is_err());

        // Nondeterministic detector falsifier
        let counter = std::cell::Cell::new(0u64);
        assert!(verify_deterministic_scenario(
            || {
                let c = counter.get() + 1;
                counter.set(c);
                DummySim::new(true, c)
            },
            &sc
        )
        .is_err());

        // Lecture profile & validation falsifiers
        let mut lecture = sc.clone();
        lecture.profile = ScenarioProfile::Lecture;
        lecture.duration_s = 90.0;
        assert!(validate_scenario(&lecture).is_ok());

        let mut bad = sc.clone();
        bad.page_id = String::new();
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.fps = 0;
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.duration_s = 10.0; // ShareHook must be 12..=15
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.matte_pill.height_px = 32;
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.matte_pill.font_px_at_480 = 12;
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.matte_pill.url_text = String::new();
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.beats.clear();
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.beats[1].at_s = 20.0;
        assert!(validate_scenario(&bad).is_err());

        let mut bad = sc.clone();
        bad.beats[1].at_s = 0.0; // Not strictly ordered
        assert!(validate_scenario(&bad).is_err());

        // ShareHook missing a beat within 0..=3.0s fails
        let mut late_hook = sc.clone();
        late_hook.beats[0].at_s = 4.0;
        late_hook.beats[1].at_s = 8.0;
        assert!(validate_scenario(&late_hook)
            .unwrap_err()
            .to_string()
            .contains("share_hook_missing_3s_beat"));
    }

    fn draw_rect(frame: &mut RgbaFrame, x0: usize, y0: usize, w: usize, h: usize, rgb: [u8; 3]) {
        for y in y0..(y0 + h) {
            for x in x0..(x0 + w) {
                frame.set_pixel(x, y, rgb);
            }
        }
    }

    fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
        [
            (f64::from(a[0]) * (1.0 - t) + f64::from(b[0]) * t).round() as u8,
            (f64::from(a[1]) * (1.0 - t) + f64::from(b[1]) * t).round() as u8,
            (f64::from(a[2]) * (1.0 - t) + f64::from(b[2]) * t).round() as u8,
        ]
    }

    #[test]
    fn falsify_two_part_webgl_visual_parity() {
        let green = [0x6b, 0xd9, 0x68]; // #6bd968
        let amber = [0xff, 0xb0, 0x00]; // #ffb000
        let coral = [0xff, 0x5d, 0x3b]; // #ff5d3b
        let blue = [0x7c, 0xc4, 0xff]; // #7cc4ff

        // Reference scene: 30x30 green pod + thin 2px amber curve (40px wide) + 20x10 blue ribbon
        let mut reference = RgbaFrame::filled(96, 64, GROUND_RGB);
        draw_rect(&mut reference, 10, 16, 30, 30, green);
        draw_rect(&mut reference, 48, 28, 40, 2, amber);
        draw_rect(&mut reference, 50, 10, 20, 10, blue);

        // (a) 0.5px AA shift -> PASSES both foreground IoU >= 0.90 and per-token ratio/centroid
        let mut aa_shift = RgbaFrame::filled(96, 64, GROUND_RGB);
        let green_aa = blend_rgb(GROUND_RGB, green, 0.55);
        let amber_aa = blend_rgb(GROUND_RGB, amber, 0.55);
        let blue_aa = blend_rgb(GROUND_RGB, blue, 0.55);
        draw_rect(&mut aa_shift, 10, 16, 1, 30, green_aa);
        draw_rect(&mut aa_shift, 11, 16, 29, 30, green);
        draw_rect(&mut aa_shift, 40, 16, 1, 30, green_aa);
        draw_rect(&mut aa_shift, 48, 28, 1, 2, amber_aa);
        draw_rect(&mut aa_shift, 49, 28, 39, 2, amber);
        draw_rect(&mut aa_shift, 88, 28, 1, 2, amber_aa);
        draw_rect(&mut aa_shift, 50, 10, 1, 10, blue_aa);
        draw_rect(&mut aa_shift, 51, 10, 19, 10, blue);
        draw_rect(&mut aa_shift, 70, 10, 1, 10, blue_aa);
        let rep_aa = verify_visual_parity(&reference, &aa_shift).expect("aa report");
        assert!(rep_aa.passed, "0.5px AA shift must pass: {rep_aa:?}");

        // (a2) < 4 px MSAA corner noise of an otherwise-absent token (#ebe7dd) still passes
        let mut aa_noise = reference.clone();
        aa_noise.set_pixel(0, 0, [0xeb, 0xe7, 0xdd]);
        aa_noise.set_pixel(1, 0, [0xeb, 0xe7, 0xdd]);
        let rep_noise = verify_visual_parity(&reference, &aa_noise).expect("noise report");
        assert!(
            rep_noise.passed,
            "2 stray MSAA pixels must pass noise floor"
        );

        // (b) 10px shift -> FAILS
        let mut shift10 = RgbaFrame::filled(96, 64, GROUND_RGB);
        draw_rect(&mut shift10, 20, 16, 30, 30, green);
        draw_rect(&mut shift10, 58, 28, 40, 2, amber);
        draw_rect(&mut shift10, 60, 10, 20, 10, blue);
        let rep_10 = verify_visual_parity(&reference, &shift10).expect("10px report");
        assert!(!rep_10.passed, "10px shift must fail: {rep_10:?}");

        // (c) Deleted thin amber curve -> FAILS even when foreground IoU stays >= 0.90!
        let mut no_amber = RgbaFrame::filled(96, 64, GROUND_RGB);
        draw_rect(&mut no_amber, 10, 16, 30, 30, green);
        draw_rect(&mut no_amber, 50, 10, 20, 10, blue);
        let rep_no_amber = verify_visual_parity(&reference, &no_amber).expect("no amber report");
        assert!(rep_no_amber.iou_passed, "silhouette IoU stayed high");
        assert!(!rep_no_amber.passed, "deleted amber curve MUST fail Part 2");

        // (d) Healthy #6bd968 -> OOMKill #ff5d3b swap -> FAILS despite 1.00 foreground IoU!
        let mut oom_swap = RgbaFrame::filled(96, 64, GROUND_RGB);
        draw_rect(&mut oom_swap, 10, 16, 30, 30, coral);
        draw_rect(&mut oom_swap, 48, 28, 40, 2, amber);
        draw_rect(&mut oom_swap, 50, 10, 20, 10, blue);
        let rep_oom = verify_visual_parity(&reference, &oom_swap).expect("oom swap report");
        assert!(rep_oom.iou_passed, "identical silhouette has IoU 1.0");
        assert!(!rep_oom.passed, "green -> coral OOMKill swap MUST fail");

        // Edge cases: blank frames fail (anti-vacuity), dimension/buffer errors
        let blank = RgbaFrame::filled(16, 16, GROUND_RGB);
        let rep_blank = verify_visual_parity(&blank, &blank).expect("blank report");
        assert!(!rep_blank.passed);

        let empty = RgbaFrame::filled(0, 0, GROUND_RGB);
        assert!(verify_visual_parity(&empty, &empty).is_err());
        let diff_sz = RgbaFrame::filled(8, 8, GROUND_RGB);
        assert!(verify_visual_parity(&blank, &diff_sz).is_err());
        let bad_buf = RgbaFrame {
            width: 4,
            height: 4,
            rgba: vec![0; 4],
        };
        assert!(verify_visual_parity(&bad_buf, &bad_buf).is_err());
    }

    struct LabTestSim {
        a: f64,
        b: f64,
        c: f64,
        omit_check_c: bool,
        constant_hash: bool,
    }

    impl LabTestSim {
        fn new() -> Self {
            Self {
                a: 0.0,
                b: 0.0,
                c: 0.0,
                omit_check_c: false,
                constant_hash: false,
            }
        }
    }

    impl SimProduct for LabTestSim {
        fn meta(&self) -> ProductMeta {
            ProductMeta {
                page_id: "lab-test",
                title: "Lab Test Sim",
                domain: "test",
                default_preset: "starter",
            }
        }

        fn controls(&self) -> Vec<ControlSpec> {
            vec![
                ControlSpec {
                    key: "a",
                    label: "A",
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    default: 0.0,
                    unit: "u",
                },
                ControlSpec {
                    key: "b",
                    label: "B",
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    default: 0.0,
                    unit: "u",
                },
                ControlSpec {
                    key: "c",
                    label: "C",
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    default: 0.0,
                    unit: "u",
                },
            ]
        }

        fn export_state(&self) -> SimStateV1 {
            let mut s = SimStateV1::new("lab-test", "starter", 1);
            s.params.insert("a".into(), self.a);
            s.params.insert("b".into(), self.b);
            s.params.insert("c".into(), self.c);
            s
        }

        fn import_state(&mut self, state: &SimStateV1) -> Result<(), ContractError> {
            if let Some(&v) = state.params.get("a") {
                self.a = v;
            }
            if let Some(&v) = state.params.get("b") {
                self.b = v;
            }
            if let Some(&v) = state.params.get("c") {
                self.c = v;
            }
            Ok(())
        }

        fn state_hash(&self) -> [u8; 32] {
            if self.constant_hash {
                return sha256(b"constant");
            }
            sha256(format!("{}:{}:{}", self.a, self.b, self.c).as_bytes())
        }

        fn step_tick(&mut self, _dt_s: f64) {}

        fn checks(&self) -> Vec<CheckResult> {
            let mut out = vec![
                CheckResult {
                    id: "chk-a".into(),
                    passed: self.a >= 5.0,
                    detail: format!("a={}", self.a),
                },
                CheckResult {
                    id: "chk-b".into(),
                    passed: self.b >= 5.0,
                    detail: format!("b={}", self.b),
                },
            ];
            if !self.omit_check_c {
                out.push(CheckResult {
                    id: "chk-c".into(),
                    passed: self.c >= 5.0,
                    detail: format!("c={}", self.c),
                });
            }
            out
        }
    }

    fn sample_lab_pack() -> LabPackV1 {
        let mut starter = SimStateV1::new("lab-test", "broken", 101);
        starter.params.insert("a".into(), 1.0);
        starter.params.insert("b".into(), 1.0);
        starter.params.insert("c".into(), 1.0);

        let mut solution = SimStateV1::new("lab-test", "fixed", 101);
        solution.params.insert("a".into(), 8.0);
        solution.params.insert("b".into(), 8.0);
        solution.params.insert("c".into(), 8.0);

        LabPackV1 {
            id: "lab-01".into(),
            page_id: "lab-test".into(),
            route_slug: "lab-test-route".into(),
            title: "Track E Calibration Lab".into(),
            learning_objective: "Fix all three failing invariants from starter to solution.".into(),
            starter_state: starter,
            solution_state: solution,
            tasks: vec![
                LabTask {
                    id: "task-1".into(),
                    prompt: "Raise A >= 5".into(),
                    hint: "Set a=8".into(),
                    check_id: "chk-a".into(),
                },
                LabTask {
                    id: "task-2".into(),
                    prompt: "Raise B >= 5".into(),
                    hint: "Set b=8".into(),
                    check_id: "chk-b".into(),
                },
                LabTask {
                    id: "task-3".into(),
                    prompt: "Raise C >= 5".into(),
                    hint: "Set c=8".into(),
                    check_id: "chk-c".into(),
                },
            ],
            quiz_bank: vec![SeededQuizItem {
                id: "q1".into(),
                seed: 101,
                question: "Under seed 101, what is the fixed metric sum?".into(),
                expected_value: 24.0,
                tolerance: 0.1,
                unit: "units".into(),
                explanation: "8 + 8 + 8 = 24 units.".into(),
            }],
        }
    }

    #[test]
    fn lab_pack_verifies_starter_fail_and_solution_pass_and_exports_coursera_md() {
        let pack = sample_lab_pack();
        let mut s_sim = LabTestSim::new();
        let mut f_sim = LabTestSim::new();
        let rep = verify_lab_pack(&pack, &mut s_sim, &mut f_sim).expect("valid lab pack");
        assert!(rep.passed);
        assert_eq!(rep.lab_id, "lab-01");
        assert_eq!(rep.starter_failed_checks, vec!["chk-a", "chk-b", "chk-c"]);
        assert_eq!(rep.solution_passed_checks, vec!["chk-a", "chk-b", "chk-c"]);
        assert_ne!(rep.starter_hash, rep.solution_hash);

        let md = export_coursera_markdown(&pack, "https://interactive.paiml.com/")
            .expect("coursera markdown");
        assert!(md.contains("# Track E Calibration Lab"));
        assert!(md.contains("https://interactive.paiml.com/simulations/lab-test-route/#s="));
        assert!(md.contains("quiz_bank:"));
        assert!(md.contains("expected_value: 24.0000"));
        assert_eq!(yaml_escape("a\\b\"c\nd\re"), "a\\\\b\\\"c\\nd\\re");

        // Large starter state overflows URL -> emits .paimlsim attachment fallback cleanly
        let mut big = pack.clone();
        let mut script = String::with_capacity(8000);
        for i in 0..1000u32 {
            script.push_str(&format!("{:08x}", i.wrapping_mul(2_654_435_761u32)));
        }
        big.starter_state.script = Some(script);
        let big_md =
            export_coursera_markdown(&big, "https://interactive.paiml.com").expect("file fallback");
        assert!(big_md.contains(".paimlsim"));
        assert!(big_md.contains("sha256:"));

        // Cover LabTestSim unused trait methods & empty import_state so host test coverage stays 100%
        assert_eq!(s_sim.meta().page_id, "lab-test");
        assert_eq!(s_sim.controls().len(), 3);
        assert_eq!(s_sim.export_state().page_id, "lab-test");
        s_sim
            .import_state(&SimStateV1::new("lab-test", "empty", 1))
            .expect("empty import");
    }

    #[test]
    fn lab_pack_falsifiers_refuse_invalid_packs_and_vacuous_checks() {
        let base = sample_lab_pack();

        // Empty required metadata
        let mut bad = base.clone();
        bad.id = " ".into();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.page_id.clear();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.title.clear();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.learning_objective.clear();
        assert!(validate_lab_pack(&bad).is_err());

        // Page ID mismatch
        let mut bad = base.clone();
        bad.starter_state.page_id = "other".into();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.solution_state.page_id = "other".into();
        assert!(validate_lab_pack(&bad).is_err());

        // Task count bounds (<3 or >5)
        let mut bad = base.clone();
        bad.tasks.pop();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        for i in 4..=6 {
            bad.tasks.push(LabTask {
                id: format!("task-{i}"),
                prompt: "p".into(),
                hint: "h".into(),
                check_id: format!("chk-{i}"),
            });
        }
        assert!(validate_lab_pack(&bad).is_err());

        // Duplicate task ID & duplicate check ID
        let mut bad = base.clone();
        bad.tasks[1].id = bad.tasks[0].id.clone();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.tasks[1].check_id = bad.tasks[0].check_id.clone();
        assert!(validate_lab_pack(&bad).is_err());

        // Quiz bank validation: empty, duplicate id, NaN expected, negative tolerance, completion_code
        let mut bad = base.clone();
        bad.quiz_bank.clear();
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.quiz_bank.push(base.quiz_bank[0].clone());
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.quiz_bank[0].expected_value = f64::NAN;
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.quiz_bank[0].tolerance = -0.1;
        assert!(validate_lab_pack(&bad).is_err());
        let mut bad = base.clone();
        bad.quiz_bank[0].question = "Enter the completion code shown at the end".into();
        assert!(validate_lab_pack(&bad).is_err());

        // Empty, non-http(s) (javascript:), whitespace, and paren base_url refused on export
        assert!(export_coursera_markdown(&base, "   ").is_err());
        assert!(export_coursera_markdown(&base, "javascript:alert(1)").is_err());
        assert!(export_coursera_markdown(&base, "https://").is_err());
        assert!(export_coursera_markdown(&base, "https://example.com/bad(url)").is_err());
        assert!(export_coursera_markdown(&base, "http://example.com with space").is_err());

        // Invalid route_slug refused (uppercase, slash, leading dash, javascript:)
        for bad_slug in ["", "Bad-Slug", "a/b", "-lead", "trail-", "javascript:1"] {
            let mut bad = base.clone();
            bad.route_slug = bad_slug.into();
            assert!(
                validate_lab_pack(&bad).is_err(),
                "expected invalid route_slug: {bad_slug}"
            );
        }

        // Starter check unexpectedly passes -> REFUSED
        let mut starter_passes = base.clone();
        starter_passes.starter_state.params.insert("a".into(), 9.0);
        let err = verify_lab_pack(
            &starter_passes,
            &mut LabTestSim::new(),
            &mut LabTestSim::new(),
        )
        .expect_err("starter pass must fail");
        assert!(err
            .to_string()
            .contains("starter_check_unexpectedly_passed"));

        // Solution check fails -> REFUSED
        let mut sol_fails = base.clone();
        sol_fails.solution_state.params.insert("b".into(), 0.0);
        let err = verify_lab_pack(&sol_fails, &mut LabTestSim::new(), &mut LabTestSim::new())
            .expect_err("solution fail must fail");
        assert!(err.to_string().contains("solution_check_failed"));

        // Missing check_id on starter or solution -> REFUSED
        let mut missing_starter = LabTestSim::new();
        missing_starter.omit_check_c = true;
        let err = verify_lab_pack(&base, &mut missing_starter, &mut LabTestSim::new())
            .expect_err("missing starter check");
        assert!(err.to_string().contains("starter_missing_check_id"));

        let mut missing_sol = LabTestSim::new();
        missing_sol.omit_check_c = true;
        let err = verify_lab_pack(&base, &mut LabTestSim::new(), &mut missing_sol)
            .expect_err("missing solution check");
        assert!(err.to_string().contains("solution_missing_check_id"));

        // Identical starter & solution hash -> REFUSED
        let mut const_s = LabTestSim::new();
        const_s.constant_hash = true;
        let mut const_f = LabTestSim::new();
        const_f.constant_hash = true;
        let err = verify_lab_pack(&base, &mut const_s, &mut const_f)
            .expect_err("identical hashes must fail");
        assert!(err
            .to_string()
            .contains("identical_starter_and_solution_hash"));
    }
}

#[cfg(test)]
mod lab_task_count_upper_bound {
    use super::*;

    #[test]
    fn lab_pack_with_exactly_five_tasks_is_accepted() {
        let tasks: Vec<LabTask> = (1..=5)
            .map(|n| LabTask {
                id: format!("task-{n}"),
                prompt: "p".into(),
                hint: "h".into(),
                check_id: format!("chk-{n}"),
            })
            .collect();
        let pack = LabPackV1 {
            id: "lab-05".into(),
            page_id: "lab-test".into(),
            route_slug: "lab-test-route".into(),
            title: "Five Task Lab".into(),
            learning_objective: "Accept five tasks.".into(),
            starter_state: SimStateV1::new("lab-test", "broken", 101),
            solution_state: SimStateV1::new("lab-test", "fixed", 101),
            tasks,
            quiz_bank: vec![SeededQuizItem {
                id: "q1".into(),
                seed: 101,
                question: "Under seed 101, what is the value?".into(),
                expected_value: 24.0,
                tolerance: 0.1,
                unit: "units".into(),
                explanation: "Five tasks pass.".into(),
            }],
        };
        assert_eq!(pack.tasks.len(), 5);
        assert!(validate_lab_pack(&pack).is_ok());
    }
}
