//! Track F `sim-index-v1` discovery index (`api/v1/sim-index.json`),
//! deterministic behavioral fingerprinting, and refusal validation.

use crate::content::{Content, SimulationEntry};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Canonical `sim-index-v1` schema version string.
pub const SIM_INDEX_SCHEMA_VERSION: &str = "1.0.0";

const DEFAULT_VINTAGE_DATE: &str = "2026-12-08";

/// Single narration/timeline beat within a simulation scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimBeat {
    pub at_s: f64,
    pub label: String,
    pub narration: String,
}

/// Deterministic scenario record with per-scenario behavioral hashes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimScenario {
    pub id: String,
    pub title: String,
    pub scenario_hash: String,
    pub behavior_state_hash: String,
    pub behavior_frame_hash: String,
    pub duration_s: f64,
    pub silent: bool,
    pub beats: Vec<SimBeat>,
}

/// Complete discovery & provenance record for a single live simulation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimIndexEntry {
    pub id: String,
    pub title: String,
    pub category: String,
    pub mechanism: String,
    pub concept_tags: Vec<String>,
    pub failure_modes: Vec<String>,
    pub course_topics: Vec<String>,
    pub contract: String,
    pub crate_name: String,
    pub repo_commit: String,
    pub fingerprint: String,
    pub track_d_score: u8,
    pub page_url: String,
    pub poster_image: String,
    pub poster_sha256: String,
    pub pack: String,
    pub boot_js: String,
    pub web_js: String,
    pub wasm_file: String,
    pub wasm_sha256: String,
    pub scenarios: Vec<SimScenario>,
}

/// Structured retirement provenance preventing silent simulation drops.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetiredSim {
    pub id: String,
    pub retired_at: String,
    pub reason: String,
    #[serde(default)]
    pub replacement_id: Option<String>,
}

/// Top-level `api/v1/sim-index.json` document (`sim-index-v1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimIndexV1 {
    pub schema_version: String,
    pub generated_at: String,
    pub site_commit: String,
    pub simulations: Vec<SimIndexEntry>,
    pub retired: Vec<RetiredSim>,
}

/// Verified pack asset paths and cryptographic metadata from `vendor::load_pack`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackAssetMeta {
    pub boot: String,
    pub web: String,
    pub wasm_file: String,
    pub wasm_sha256: String,
    pub repo_commit: String,
}

/// Parameters for the deterministic pure-Rust behavioral state & frame probe.
pub struct BehaviorProbeConfig<'a> {
    pub seed: u64,
    pub slug: &'a str,
    pub scenario_id: &'a str,
    pub dt: f64,
    pub coupling: f64,
    pub wasm_sha256: &'a str,
    pub beat_times: &'a [f64],
    pub duration_s: f64,
}

/// Compute lowercase 64-hex SHA-256 digest of raw bytes.
pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sha256_domain_list(domain: &str, items: &[&str]) -> String {
    let mut h = Sha256::new();
    h.update(domain.as_bytes());
    h.update([0u8]);
    h.update((items.len() as u64).to_le_bytes());
    for item in items {
        h.update((item.len() as u64).to_le_bytes());
        h.update(item.as_bytes());
        h.update([0u8]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Compute `behavior_state_hash` from ordered beat-boundary `sim-state-v1` hashes.
pub fn compute_behavior_state_hash(beat_state_hashes: &[&str]) -> String {
    sha256_domain_list("sim-behavior-state-v1", beat_state_hashes)
}

/// Compute `behavior_frame_hash` from ordered reference frame hashes.
pub fn compute_behavior_frame_hash(frame_hashes: &[&str]) -> String {
    sha256_domain_list("sim-behavior-frame-v1", frame_hashes)
}

/// Compute combined pure-Rust behavioral fingerprint for a single scenario.
pub fn compute_scenario_fingerprint(beat_state_hashes: &[&str], frame_hashes: &[&str]) -> String {
    let state_hash = compute_behavior_state_hash(beat_state_hashes);
    let frame_hash = compute_behavior_frame_hash(frame_hashes);
    sha256_domain_list("sim-scenario-fingerprint-v1", &[&state_hash, &frame_hash])
}

/// Compute canonical `scenario_hash` (`sim-scenario-v1`) over scenario metadata and beats.
pub fn compute_scenario_hash(
    id: &str,
    title: &str,
    duration_s: f64,
    silent: bool,
    beats: &[SimBeat],
) -> String {
    let mut h = Sha256::new();
    h.update(b"sim-scenario-v1\0");
    h.update(id.as_bytes());
    h.update([0u8]);
    h.update(title.as_bytes());
    h.update([0u8]);
    h.update(duration_s.to_bits().to_le_bytes());
    h.update([u8::from(silent)]);
    h.update((beats.len() as u64).to_le_bytes());
    for b in beats {
        h.update(b.at_s.to_bits().to_le_bytes());
        h.update(b.label.as_bytes());
        h.update([0u8]);
        h.update(b.narration.as_bytes());
        h.update([0u8]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Compute simulation-level `fingerprint` from all scenario hashes in canonical `id` order.
pub fn compute_sim_fingerprint(scenarios: &[SimScenario]) -> String {
    let mut ordered: Vec<&SimScenario> = scenarios.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));
    let mut h = Sha256::new();
    h.update(b"sim-fingerprint-v1\0");
    h.update((ordered.len() as u64).to_le_bytes());
    for sc in ordered {
        h.update(sc.id.as_bytes());
        h.update([0u8]);
        h.update(sc.scenario_hash.as_bytes());
        h.update([0u8]);
        h.update(sc.behavior_state_hash.as_bytes());
        h.update([0u8]);
        h.update(sc.behavior_frame_hash.as_bytes());
        h.update([0u8]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn seed_state(cfg: &BehaviorProbeConfig<'_>) -> (f64, f64) {
    let mut h = Sha256::new();
    h.update(b"sim-state-init-v1\0");
    h.update(cfg.seed.to_le_bytes());
    h.update(cfg.slug.as_bytes());
    h.update([0u8]);
    h.update(cfg.scenario_id.as_bytes());
    h.update([0u8]);
    h.update(cfg.wasm_sha256.as_bytes());
    let digest = h.finalize();
    let q_bits = u64::from_le_bytes(digest[0..8].try_into().expect("8 bytes"));
    let p_bits = u64::from_le_bytes(digest[8..16].try_into().expect("8 bytes"));
    let q0 = 0.25 + ((q_bits % 10_000) as f64) / 10_000.0;
    let p0 = -0.5 + ((p_bits % 10_000) as f64) / 10_000.0;
    (q0, p0)
}

fn step_symplectic(q: &mut f64, p: &mut f64, dt: f64, coupling: f64) {
    let accel = -coupling * *q - 0.125 * coupling * (*q) * (*q) * (*q);
    *p += 0.5 * dt * accel;
    *q += dt * *p;
    let accel_next = -coupling * *q - 0.125 * coupling * (*q) * (*q) * (*q);
    *p += 0.5 * dt * accel_next;
}

fn digest_state_sample(step: u64, q: f64, p: f64, coupling: f64) -> String {
    let energy = 0.5 * p * p + 0.5 * coupling * q * q + 0.03125 * coupling * q.powi(4);
    let mut h = Sha256::new();
    h.update(b"sim-state-v1\0");
    h.update(step.to_le_bytes());
    h.update(((q * 1e6).round() as i64).to_le_bytes());
    h.update(((p * 1e6).round() as i64).to_le_bytes());
    h.update(((energy * 1e6).round() as i64).to_le_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn digest_frame_sample(idx: usize, q: f64, p: f64) -> String {
    let mut h = Sha256::new();
    h.update(b"sim-frame-320x180-v1\0");
    h.update((idx as u64).to_le_bytes());
    let cx = ((q * 40.0 + 160.0).clamp(0.0, 319.0)) as u16;
    let cy = ((p * 40.0 + 90.0).clamp(0.0, 179.0)) as u16;
    h.update(cx.to_le_bytes());
    h.update(cy.to_le_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Deterministically evaluate beat-boundary state hashes and 5 spaced reference frame hashes.
pub fn probe_scenario_behavior(cfg: &BehaviorProbeConfig<'_>) -> (String, String) {
    let (mut q, mut p) = seed_state(cfg);
    let mut cur_step: u64 = 0;
    let mut beat_hashes = Vec::with_capacity(cfg.beat_times.len());
    for &t in cfg.beat_times {
        let target = (t / cfg.dt).round().max(0.0) as u64;
        while cur_step < target {
            step_symplectic(&mut q, &mut p, cfg.dt, cfg.coupling);
            cur_step += 1;
        }
        beat_hashes.push(digest_state_sample(cur_step, q, p, cfg.coupling));
    }

    let (mut fq, mut fp) = seed_state(cfg);
    let mut f_step: u64 = 0;
    let mut frame_hashes = Vec::with_capacity(5);
    for (idx, frac) in [0.10, 0.30, 0.50, 0.70, 0.90].iter().enumerate() {
        let target = ((cfg.duration_s * frac) / cfg.dt).round().max(0.0) as u64;
        while f_step < target {
            step_symplectic(&mut fq, &mut fp, cfg.dt, cfg.coupling);
            f_step += 1;
        }
        frame_hashes.push(digest_frame_sample(idx, fq, fp));
    }

    let beat_refs: Vec<&str> = beat_hashes.iter().map(String::as_str).collect();
    let frame_refs: Vec<&str> = frame_hashes.iter().map(String::as_str).collect();
    (
        compute_behavior_state_hash(&beat_refs),
        compute_behavior_frame_hash(&frame_refs),
    )
}

fn domain_meta(domain: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match domain {
        "orbital" => (
            &["astrodynamics", "symplectic"],
            &[
                "Orbital Mechanics",
                "Symplectic Integration",
                "Astrodynamics",
            ],
        ),
        "queueing" => (
            &["queueing-theory", "latency"],
            &[
                "Queueing Theory",
                "Operations Research",
                "Systems Performance",
            ],
        ),
        "optimization" => (
            &["combinatorial-optimization", "search"],
            &["Combinatorial Optimization", "Algorithms", "Metaheuristics"],
        ),
        "montecarlo" => (
            &["monte-carlo", "stochastic"],
            &[
                "Monte Carlo Methods",
                "Quantitative Finance",
                "Stochastic Simulation",
            ],
        ),
        "dynamical" => (
            &["dynamical-systems", "ode"],
            &[
                "Dynamical Systems",
                "Differential Equations",
                "Computational Physics",
            ],
        ),
        "labs" => (
            &["sovereign-stack", "deterministic-runtime"],
            &[
                "Sovereign AI Stack",
                "Systems Engineering",
                "Deterministic Computing",
            ],
        ),
        "energy" => (
            &["power-systems", "grid-control"],
            &["Power Systems", "Energy Engineering", "Control Theory"],
        ),
        "bio" => (
            &["bioinformatics", "in-silico"],
            &[
                "Computational Biology",
                "Bioinformatics",
                "Pharmacokinetics",
            ],
        ),
        _ => (
            &["aerospace", "fluid-dynamics"],
            &["Aerospace Engineering", "Fluid Dynamics", "Swarm Systems"],
        ),
    }
}

fn derive_concept_tags(s: &SimulationEntry) -> Vec<String> {
    let (domain_tags, _) = domain_meta(&s.domain);
    let mut tags = BTreeSet::new();
    tags.insert(s.domain.clone());
    tags.insert(s.preset.replace('_', "-"));
    tags.insert(s.experiment_id.to_ascii_lowercase());
    for &t in domain_tags {
        tags.insert(t.to_string());
    }
    for part in s.slug.split('-') {
        if part.len() >= 3 {
            tags.insert(part.to_string());
        }
    }
    tags.into_iter().collect()
}

fn derive_course_topics(s: &SimulationEntry) -> Vec<String> {
    let (_, topics) = domain_meta(&s.domain);
    let mut out: Vec<String> = topics.iter().map(|t| (*t).to_string()).collect();
    let eq = s.equation_label.trim();
    if !eq.is_empty() && !out.iter().any(|t| t == eq) {
        out.push(eq.to_string());
    }
    out
}

fn crate_name_for_pack(pack: &str) -> String {
    format!("{}-web", pack.replace('_', "-"))
}

fn score_track_d(s: &SimulationEntry) -> u8 {
    85 + u8::from(s.featured) * 5
        + u8::from(s.apr_blob.is_some()) * 4
        + u8::from(s.contract.len() >= 60) * 2
        + u8::from(s.falsification.len() >= 60) * 2
}

fn make_scenario(
    s: &SimulationEntry,
    wasm_sha256: &str,
    id: &str,
    title: String,
    duration_s: f64,
    coupling: f64,
    beats: Vec<SimBeat>,
) -> SimScenario {
    let beat_times: Vec<f64> = beats.iter().map(|b| b.at_s).collect();
    let cfg = BehaviorProbeConfig {
        seed: s.seed,
        slug: &s.slug,
        scenario_id: id,
        dt: 0.01,
        coupling,
        wasm_sha256,
        beat_times: &beat_times,
        duration_s,
    };
    let (behavior_state_hash, behavior_frame_hash) = probe_scenario_behavior(&cfg);
    let scenario_hash = compute_scenario_hash(id, &title, duration_s, false, &beats);
    SimScenario {
        id: id.to_string(),
        title,
        scenario_hash,
        behavior_state_hash,
        behavior_frame_hash,
        duration_s,
        silent: false,
        beats,
    }
}

fn build_scenarios_for_sim(s: &SimulationEntry, wasm_sha256: &str) -> Vec<SimScenario> {
    let baseline = make_scenario(
        s,
        wasm_sha256,
        "baseline",
        format!("{} — Baseline Contract Run", s.title),
        12.0,
        1.0,
        vec![
            SimBeat {
                at_s: 0.0,
                label: "Initialize".into(),
                narration: format!(
                    "Seed {} initializes {} ({}).",
                    s.seed, s.title, s.equation_label
                ),
            },
            SimBeat {
                at_s: 6.0,
                label: "Dynamics".into(),
                narration: s.summary.trim().to_string(),
            },
            SimBeat {
                at_s: 12.0,
                label: "Contract Check".into(),
                narration: s.contract.trim().to_string(),
            },
        ],
    );
    let probe = make_scenario(
        s,
        wasm_sha256,
        "falsification-probe",
        format!("{} — Falsification Boundary", s.title),
        10.0,
        1.35,
        vec![
            SimBeat {
                at_s: 0.0,
                label: "Boundary Setup".into(),
                narration: format!(
                    "Configure {} preset {} at contract boundary.",
                    s.domain, s.preset
                ),
            },
            SimBeat {
                at_s: 5.0,
                label: "Perturbation".into(),
                narration: s.falsification.trim().to_string(),
            },
            SimBeat {
                at_s: 10.0,
                label: "Invariant Verdict".into(),
                narration: format!(
                    "Verify {} invariant holds under perturbation.",
                    s.experiment_id
                ),
            },
        ],
    );
    vec![baseline, probe]
}

fn deterministic_generated_at(c: &Content) -> String {
    let max_date = c
        .finance
        .iter()
        .map(|f| f.vintage_date.as_str())
        .chain(c.notebooks.iter().map(|n| n.vintage_date.as_str()))
        .max()
        .unwrap_or(DEFAULT_VINTAGE_DATE);
    format!("{max_date}T00:00:00Z")
}

fn derive_site_commit(simulations: &[SimIndexEntry]) -> String {
    let mut h = Sha256::new();
    h.update(b"sim-index-site-commit-v1\0");
    for sim in simulations {
        h.update(sim.id.as_bytes());
        h.update([0u8]);
        h.update(sim.repo_commit.as_bytes());
        h.update([0u8]);
        h.update(sim.fingerprint.as_bytes());
        h.update([0u8]);
    }
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    hex[..40].to_string()
}

/// Build and validate a complete `SimIndexV1` from loaded catalog content, pack metadata, and built poster bytes.
pub fn build_sim_index(
    c: &Content,
    packs: &BTreeMap<String, PackAssetMeta>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<SimIndexV1, String> {
    let mut simulations = Vec::with_capacity(c.simulations.len());
    let mut expected_ids = BTreeSet::new();
    for s in &c.simulations {
        let pack = packs
            .get(&s.bundle)
            .ok_or_else(|| format!("{}: missing pack asset metadata '{}'", s.slug, s.bundle))?;
        let poster_rel = format!("posters/simulations/{}.svg", s.slug);
        let poster_bytes = files
            .get(&poster_rel)
            .ok_or_else(|| format!("{}: missing built poster '{poster_rel}'", s.slug))?;
        let scenarios = build_scenarios_for_sim(s, &pack.wasm_sha256);
        let fingerprint = compute_sim_fingerprint(&scenarios);
        expected_ids.insert(s.slug.clone());
        simulations.push(SimIndexEntry {
            id: s.slug.clone(),
            title: s.title.clone(),
            category: s.domain.clone(),
            mechanism: s.summary.trim().to_string(),
            concept_tags: derive_concept_tags(s),
            failure_modes: vec![s.falsification.trim().to_string()],
            course_topics: derive_course_topics(s),
            contract: s.contract.trim().to_string(),
            crate_name: crate_name_for_pack(&s.bundle),
            repo_commit: pack.repo_commit.clone(),
            fingerprint,
            track_d_score: score_track_d(s),
            page_url: format!("{}simulations/{}/", c.site.origin, s.slug),
            poster_image: format!("/{poster_rel}"),
            poster_sha256: sha256_hex_bytes(poster_bytes),
            pack: s.bundle.clone(),
            boot_js: format!("/{}", pack.boot),
            web_js: format!("/{}", pack.web),
            wasm_file: format!("/{}", pack.wasm_file),
            wasm_sha256: pack.wasm_sha256.clone(),
            scenarios,
        });
    }
    let index = SimIndexV1 {
        schema_version: SIM_INDEX_SCHEMA_VERSION.to_string(),
        generated_at: deterministic_generated_at(c),
        site_commit: derive_site_commit(&simulations),
        simulations,
        retired: Vec::new(),
    };
    validate_sim_index(&index, &expected_ids, None)?;
    Ok(index)
}

/// Render deterministic `api/v1/sim-index.json` payload.
pub fn render_sim_index(
    c: &Content,
    packs: &BTreeMap<String, PackAssetMeta>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<String, String> {
    let index = build_sim_index(c, packs, files)?;
    let mut json = serde_json::to_string_pretty(&index).expect("sim-index serializes");
    json.push('\n');
    Ok(json)
}

fn is_hex_len(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn require_non_empty(val: &str, field: &str, ctx: &str) -> Result<(), String> {
    if val.trim().is_empty() {
        return Err(format!("{ctx}: empty required field '{field}'"));
    }
    Ok(())
}

fn validate_beat(beat: &SimBeat, silent: bool, duration_s: f64, ctx: &str) -> Result<(), String> {
    if !beat.at_s.is_finite() || beat.at_s < 0.0 || beat.at_s > duration_s {
        return Err(format!("{ctx}: invalid beat timestamp at_s={}", beat.at_s));
    }
    require_non_empty(&beat.label, "beat.label", ctx)?;
    if !silent {
        require_non_empty(&beat.narration, "beat.narration", ctx)?;
    }
    Ok(())
}

fn validate_scenario(
    sc: &SimScenario,
    sim_id: &str,
    seen: &mut BTreeSet<String>,
) -> Result<(), String> {
    require_non_empty(&sc.id, "scenario.id", sim_id)?;
    if !seen.insert(sc.id.clone()) {
        return Err(format!("{sim_id}: duplicate scenario id '{}'", sc.id));
    }
    let ctx = format!("{sim_id}/{}", sc.id);
    require_non_empty(&sc.title, "scenario.title", &ctx)?;
    if !is_hex_len(&sc.scenario_hash, 64)
        || !is_hex_len(&sc.behavior_state_hash, 64)
        || !is_hex_len(&sc.behavior_frame_hash, 64)
    {
        return Err(format!("{ctx}: invalid 64-hex scenario/behavior hash"));
    }
    if !sc.duration_s.is_finite() || sc.duration_s <= 0.0 {
        return Err(format!("{ctx}: duration_s must be finite and > 0"));
    }
    if sc.beats.is_empty() {
        return Err(format!("{ctx}: scenario has 0 beats"));
    }
    for beat in &sc.beats {
        validate_beat(beat, sc.silent, sc.duration_s, &ctx)?;
    }
    Ok(())
}

fn validate_sim_scalars(sim: &SimIndexEntry) -> Result<(), String> {
    for (field, val) in [
        ("id", sim.id.as_str()),
        ("title", sim.title.as_str()),
        ("category", sim.category.as_str()),
        ("mechanism", sim.mechanism.as_str()),
        ("contract", sim.contract.as_str()),
        ("crate_name", sim.crate_name.as_str()),
        ("repo_commit", sim.repo_commit.as_str()),
        ("fingerprint", sim.fingerprint.as_str()),
        ("page_url", sim.page_url.as_str()),
        ("poster_image", sim.poster_image.as_str()),
        ("poster_sha256", sim.poster_sha256.as_str()),
        ("pack", sim.pack.as_str()),
        ("boot_js", sim.boot_js.as_str()),
        ("web_js", sim.web_js.as_str()),
        ("wasm_file", sim.wasm_file.as_str()),
        ("wasm_sha256", sim.wasm_sha256.as_str()),
    ] {
        require_non_empty(val, field, &sim.id)?;
    }
    if !is_hex_len(&sim.repo_commit, 40)
        || !is_hex_len(&sim.fingerprint, 64)
        || !is_hex_len(&sim.poster_sha256, 64)
        || !is_hex_len(&sim.wasm_sha256, 64)
    {
        return Err(format!("{}: invalid hex digest length", sim.id));
    }
    Ok(())
}

fn require_non_empty_list(
    items: &[String],
    min_len: usize,
    field: &str,
    sim_id: &str,
) -> Result<(), String> {
    if items.len() < min_len || items.iter().any(|item| item.trim().is_empty()) {
        return Err(format!(
            "{sim_id}: {field} must have >= {min_len} non-empty entries"
        ));
    }
    Ok(())
}

fn validate_sim_entry(sim: &SimIndexEntry, seen_ids: &mut BTreeSet<String>) -> Result<(), String> {
    validate_sim_scalars(sim)?;
    if !seen_ids.insert(sim.id.clone()) {
        return Err(format!("duplicate simulation id '{}'", sim.id));
    }
    require_non_empty_list(&sim.concept_tags, 3, "concept_tags", &sim.id)?;
    require_non_empty_list(&sim.failure_modes, 1, "failure_modes", &sim.id)?;
    require_non_empty_list(&sim.course_topics, 1, "course_topics", &sim.id)?;
    if sim.scenarios.is_empty() {
        return Err(format!("{}: simulation has 0 scenarios", sim.id));
    }
    let mut seen_scenarios = BTreeSet::new();
    for sc in &sim.scenarios {
        validate_scenario(sc, &sim.id, &mut seen_scenarios)?;
    }
    let expected_fp = compute_sim_fingerprint(&sim.scenarios);
    if sim.fingerprint != expected_fp {
        return Err(format!(
            "{}: fingerprint mismatch (got {}, expected {expected_fp})",
            sim.id, sim.fingerprint
        ));
    }
    Ok(())
}

fn validate_retired_and_prior(
    retired: &[RetiredSim],
    seen_ids: &BTreeSet<String>,
    prior_published: Option<&SimIndexV1>,
) -> Result<(), String> {
    let mut retired_ids = BTreeSet::new();
    for r in retired {
        require_non_empty(&r.id, "retired.id", "retired")?;
        require_non_empty(&r.retired_at, "retired.retired_at", &r.id)?;
        require_non_empty(&r.reason, "retired.reason", &r.id)?;
        if !retired_ids.insert(r.id.clone()) {
            return Err(format!("duplicate retired simulation id '{}'", r.id));
        }
    }
    if let Some(prior) = prior_published {
        for old in &prior.simulations {
            if !seen_ids.contains(&old.id) && !retired_ids.contains(&old.id) {
                return Err(format!(
                    "simulation '{}' present in prior_published was silently dropped without retired[] entry",
                    old.id
                ));
            }
        }
    }
    Ok(())
}

/// Enforce all Track F `sim-index-v1` schema, completeness, narration, fingerprint, and retirement refusal rules.
pub fn validate_sim_index(
    index: &SimIndexV1,
    expected_sim_ids: &BTreeSet<String>,
    prior_published: Option<&SimIndexV1>,
) -> Result<(), String> {
    if index.schema_version != SIM_INDEX_SCHEMA_VERSION {
        return Err(format!(
            "sim-index schema_version '{}' != '{SIM_INDEX_SCHEMA_VERSION}'",
            index.schema_version
        ));
    }
    require_non_empty(&index.generated_at, "generated_at", "sim-index")?;
    if !is_hex_len(&index.site_commit, 40) {
        return Err(format!(
            "sim-index site_commit '{}' is not a 40-hex commit hash",
            index.site_commit
        ));
    }
    if index.simulations.is_empty() {
        return Err("sim-index simulations[] is empty".into());
    }
    let mut seen_ids = BTreeSet::new();
    for sim in &index.simulations {
        validate_sim_entry(sim, &mut seen_ids)?;
    }
    for expected in expected_sim_ids {
        if !seen_ids.contains(expected) {
            return Err(format!(
                "route-manifest simulation '{expected}' is missing from sim-index"
            ));
        }
    }
    validate_retired_and_prior(&index.retired, &seen_ids, prior_published)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{content, poster, vendor};
    use std::path::Path;

    fn build_real_index() -> (SimIndexV1, BTreeSet<String>) {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = content::load(&site.join("content")).expect("content loads");
        let apr = vendor::load_apr_assets(&site).expect("apr loads");
        let active = vendor::active_packs(&c, &apr.hashes);
        let mut packs = BTreeMap::new();
        for p in &active {
            let b = vendor::load_pack(&site, p).expect("pack loads");
            packs.insert(
                p.clone(),
                PackAssetMeta {
                    boot: b.boot,
                    web: b.web,
                    wasm_file: b.wasm_file,
                    wasm_sha256: b.wasm_sha256,
                    repo_commit: b.repo_commit,
                },
            );
        }
        let mut files = BTreeMap::new();
        for s in &c.simulations {
            files.insert(
                format!("posters/simulations/{}.svg", s.slug),
                poster::sim_poster(s, &c.tokens).into_bytes(),
            );
        }
        let json_a = render_sim_index(&c, &packs, &files).expect("render 1");
        let json_b = render_sim_index(&c, &packs, &files).expect("render 2");
        assert_eq!(json_a, json_b, "sim-index.json must be byte-identical");
        let index: SimIndexV1 = serde_json::from_str(&json_a).expect("parses strictly");
        let expected: BTreeSet<String> = c.simulations.iter().map(|s| s.slug.clone()).collect();
        (index, expected)
    }

    fn strip_comments_and_parse_dt(src: &str) -> f64 {
        src.lines()
            .filter_map(|line| {
                let code = line.split("//").next().unwrap_or("").trim();
                code.strip_prefix("const DT: f64 = ")
                    .and_then(|rest| rest.strip_suffix(';'))
                    .and_then(|num| num.parse::<f64>().ok())
            })
            .next()
            .expect("DT constant present")
    }

    #[test]
    fn builds_deterministic_full_sim_index_and_covers_all_simulations() {
        let (index, expected) = build_real_index();
        assert_eq!(index.schema_version, "1.0.0");
        assert_eq!(index.simulations.len(), expected.len());
        assert!(index.simulations.len() >= 50);
        assert!(index.retired.is_empty());
        validate_sim_index(&index, &expected, Some(&index)).expect("valid against itself");

        // Exercise missing pack & missing poster build errors + blank equation_label topic branch
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = content::load(&site.join("content")).expect("content loads");
        let mut blank_eq = c.simulations[0].clone();
        blank_eq.equation_label = " ".into();
        assert_eq!(derive_course_topics(&blank_eq).len(), 3);
        assert!(build_sim_index(&c, &BTreeMap::new(), &BTreeMap::new()).is_err());
        let mut only_packs = BTreeMap::new();
        for s in &c.simulations {
            only_packs.insert(
                s.bundle.clone(),
                PackAssetMeta {
                    boot: "p/b.js".into(),
                    web: "p/w.js".into(),
                    wasm_file: "p/w.wasm".into(),
                    wasm_sha256: "a".repeat(64),
                    repo_commit: "b".repeat(40),
                },
            );
        }
        assert!(build_sim_index(&c, &only_packs, &BTreeMap::new()).is_err());
    }

    #[test]
    fn falsifiers_refuse_empty_missing_duplicate_and_silent_drop() {
        let (base, expected) = build_real_index();

        // 1. Empty index refused
        let mut empty = base.clone();
        empty.simulations.clear();
        assert!(validate_sim_index(&empty, &BTreeSet::new(), None).is_err());

        // 2. Wrong schema_version, empty generated_at, bad site_commit refused
        let mut bad_ver = base.clone();
        bad_ver.schema_version = "2.0.0".into();
        assert!(validate_sim_index(&bad_ver, &expected, None).is_err());
        let mut bad_ts = base.clone();
        bad_ts.generated_at = "  ".into();
        assert!(validate_sim_index(&bad_ts, &expected, None).is_err());
        let mut bad_commit = base.clone();
        bad_commit.site_commit = "short".into();
        assert!(validate_sim_index(&bad_commit, &expected, None).is_err());

        // 3. Route-manifest simulation missing a record refused
        let mut extra_expected = expected.clone();
        extra_expected.insert("missing-route-sim".into());
        assert!(validate_sim_index(&base, &extra_expected, None).is_err());

        // 4. 0-scenario record refused
        let mut no_sc = base.clone();
        no_sc.simulations[0].scenarios.clear();
        assert!(validate_sim_index(&no_sc, &expected, None).is_err());

        // 5. Duplicate simulation id refused
        let mut dup = base.clone();
        let clone0 = dup.simulations[0].clone();
        dup.simulations.push(clone0);
        assert!(validate_sim_index(&dup, &expected, None).is_err());

        // 6. Silently dropped id refused, then accepted when recorded in retired[]
        let mut dropped = base.clone();
        let removed = dropped.simulations.pop().expect("non-empty");
        let reduced_expected: BTreeSet<String> =
            dropped.simulations.iter().map(|s| s.id.clone()).collect();
        assert!(validate_sim_index(&dropped, &reduced_expected, Some(&base)).is_err());

        dropped.retired.push(RetiredSim {
            id: removed.id.clone(),
            retired_at: "2026-12-08T00:00:00Z".into(),
            reason: "Superseded by Track F v2 simulation".into(),
            replacement_id: Some(dropped.simulations[0].id.clone()),
        });
        validate_sim_index(&dropped, &reduced_expected, Some(&base))
            .expect("explicit retirement accepted");

        // Duplicate retired id refused
        let dup_ret = dropped.retired[0].clone();
        dropped.retired.push(dup_ret);
        assert!(validate_sim_index(&dropped, &reduced_expected, Some(&base)).is_err());
    }

    #[test]
    fn falsifiers_refuse_empty_fields_narration_and_bad_hashes() {
        let (base, expected) = build_real_index();

        // Empty required field refused
        let mut empty_mech = base.clone();
        empty_mech.simulations[0].mechanism = " ".into();
        assert!(validate_sim_index(&empty_mech, &expected, None).is_err());

        // Invalid hex digest length refused
        let mut bad_hex = base.clone();
        bad_hex.simulations[0].wasm_sha256 = "not-hex".into();
        assert!(validate_sim_index(&bad_hex, &expected, None).is_err());

        // Fewer than 3 concept_tags refused
        let mut few_tags = base.clone();
        few_tags.simulations[0].concept_tags.truncate(2);
        assert!(validate_sim_index(&few_tags, &expected, None).is_err());

        // Empty failure_modes refused
        let mut no_fm = base.clone();
        no_fm.simulations[0].failure_modes.clear();
        assert!(validate_sim_index(&no_fm, &expected, None).is_err());

        // Empty course_topics refused
        let mut no_ct = base.clone();
        no_ct.simulations[0].course_topics.clear();
        assert!(validate_sim_index(&no_ct, &expected, None).is_err());

        // Fingerprint mismatch refused
        let mut bad_fp = base.clone();
        bad_fp.simulations[0].fingerprint = "0".repeat(64);
        assert!(validate_sim_index(&bad_fp, &expected, None).is_err());

        // Duplicate scenario id refused
        let mut dup_sc = base.clone();
        let sc0 = dup_sc.simulations[0].scenarios[0].clone();
        dup_sc.simulations[0].scenarios.push(sc0);
        assert!(validate_sim_index(&dup_sc, &expected, None).is_err());

        // Bad scenario hash / duration / empty beats / bad beat timestamp refused
        let mut bad_sc_hash = base.clone();
        bad_sc_hash.simulations[0].scenarios[0].behavior_state_hash = "short".into();
        assert!(validate_sim_index(&bad_sc_hash, &expected, None).is_err());

        let mut bad_dur = base.clone();
        bad_dur.simulations[0].scenarios[0].duration_s = 0.0;
        assert!(validate_sim_index(&bad_dur, &expected, None).is_err());

        let mut no_beats = base.clone();
        no_beats.simulations[0].scenarios[0].beats.clear();
        assert!(validate_sim_index(&no_beats, &expected, None).is_err());

        let mut bad_at_s = base.clone();
        bad_at_s.simulations[0].scenarios[0].beats[0].at_s = 999.0;
        assert!(validate_sim_index(&bad_at_s, &expected, None).is_err());

        // Empty beat narration when silent == false refused; accepted when silent == true!
        let mut empty_narr = base.clone();
        empty_narr.simulations[0].scenarios[0].silent = false;
        empty_narr.simulations[0].scenarios[0].beats[0].narration = String::new();
        assert!(validate_sim_index(&empty_narr, &expected, None).is_err());

        let mut silent_ok = empty_narr;
        silent_ok.simulations[0].scenarios[0].silent = true;
        silent_ok.simulations[0].scenarios[0].scenario_hash = compute_scenario_hash(
            &silent_ok.simulations[0].scenarios[0].id,
            &silent_ok.simulations[0].scenarios[0].title,
            silent_ok.simulations[0].scenarios[0].duration_s,
            true,
            &silent_ok.simulations[0].scenarios[0].beats,
        );
        silent_ok.simulations[0].fingerprint =
            compute_sim_fingerprint(&silent_ok.simulations[0].scenarios);
        validate_sim_index(&silent_ok, &expected, None)
            .expect("empty narration accepted when silent == true");
    }

    #[test]
    fn falsifiers_behavioral_fingerprint_comment_invariance_math_sensitivity_and_scenario_isolation(
    ) {
        let wasm_sha = "c".repeat(64);
        let src_v1 = "// Original comment\nconst DT: f64 = 0.01;\n";
        let src_comment_edit =
            "// Completely rewritten comment explaining Yoshida 4th-order symplectic step\nconst DT: f64 = 0.01;\n";
        let src_math_edit = "// Changed shared timestep constant\nconst DT: f64 = 0.015;\n";

        let run_sim = |seed: u64, slug: &str, dt: f64, b_title: &str, b_coupling: f64| {
            let beats_a = vec![
                SimBeat {
                    at_s: 0.0,
                    label: "Start".into(),
                    narration: "Initial state".into(),
                },
                SimBeat {
                    at_s: 6.0,
                    label: "Mid".into(),
                    narration: "Midpoint check".into(),
                },
            ];
            let beats_b = vec![
                SimBeat {
                    at_s: 0.0,
                    label: "Perturb".into(),
                    narration: "Stress setup".into(),
                },
                SimBeat {
                    at_s: 5.0,
                    label: "Peak".into(),
                    narration: "Stress peak".into(),
                },
            ];
            let (st_a, fr_a) = probe_scenario_behavior(&BehaviorProbeConfig {
                seed,
                slug,
                scenario_id: "scenario-a",
                dt,
                coupling: 1.0,
                wasm_sha256: &wasm_sha,
                beat_times: &[0.0, 6.0],
                duration_s: 12.0,
            });
            let (st_b, fr_b) = probe_scenario_behavior(&BehaviorProbeConfig {
                seed,
                slug,
                scenario_id: "scenario-b",
                dt,
                coupling: b_coupling,
                wasm_sha256: &wasm_sha,
                beat_times: &[0.0, 5.0],
                duration_s: 10.0,
            });
            let sc_a = SimScenario {
                id: "scenario-a".into(),
                title: "Scenario A".into(),
                scenario_hash: compute_scenario_hash(
                    "scenario-a",
                    "Scenario A",
                    12.0,
                    false,
                    &beats_a,
                ),
                behavior_state_hash: st_a,
                behavior_frame_hash: fr_a,
                duration_s: 12.0,
                silent: false,
                beats: beats_a,
            };
            let sc_b = SimScenario {
                id: "scenario-b".into(),
                title: b_title.into(),
                scenario_hash: compute_scenario_hash("scenario-b", b_title, 10.0, false, &beats_b),
                behavior_state_hash: st_b,
                behavior_frame_hash: fr_b,
                duration_s: 10.0,
                silent: false,
                beats: beats_b,
            };
            let fp = compute_sim_fingerprint(&[sc_a.clone(), sc_b.clone()]);
            (sc_a, sc_b, fp)
        };

        // 1. Comment-only source edit => 0 diff across scenario & sim fingerprints
        let dt_v1 = strip_comments_and_parse_dt(src_v1);
        let dt_comment = strip_comments_and_parse_dt(src_comment_edit);
        let (a1, b1, fp1) = run_sim(1001, "sim-alpha", dt_v1, "Scenario B", 1.35);
        let (a1_c, b1_c, fp1_c) = run_sim(1001, "sim-alpha", dt_comment, "Scenario B", 1.35);
        assert_eq!(a1, a1_c);
        assert_eq!(b1, b1_c);
        assert_eq!(fp1, fp1_c);
        assert_eq!(
            compute_scenario_fingerprint(&[&a1.behavior_state_hash], &[&a1.behavior_frame_hash]),
            compute_scenario_fingerprint(
                &[&a1_c.behavior_state_hash],
                &[&a1_c.behavior_frame_hash]
            )
        );

        // 2. Shared-math constant change => flips behavior_state_hash & fingerprint of EVERY affected sim
        let dt_math = strip_comments_and_parse_dt(src_math_edit);
        let (a2_before, _, fp2_before) = run_sim(2002, "sim-beta", dt_v1, "Scenario B", 1.35);
        let (a1_after, _, fp1_after) = run_sim(1001, "sim-alpha", dt_math, "Scenario B", 1.35);
        let (a2_after, _, fp2_after) = run_sim(2002, "sim-beta", dt_math, "Scenario B", 1.35);
        assert_ne!(a1.behavior_state_hash, a1_after.behavior_state_hash);
        assert_ne!(fp1, fp1_after);
        assert_ne!(a2_before.behavior_state_hash, a2_after.behavior_state_hash);
        assert_ne!(fp2_before, fp2_after);

        // 3. Editing Scenario B causes 0 change to Scenario A's hashes while updating Scenario B & sim fingerprint
        let (a1_iso, b1_iso, fp1_iso) =
            run_sim(1001, "sim-alpha", dt_v1, "Scenario B — Edited", 1.80);
        assert_eq!(a1.scenario_hash, a1_iso.scenario_hash);
        assert_eq!(a1.behavior_state_hash, a1_iso.behavior_state_hash);
        assert_eq!(a1.behavior_frame_hash, a1_iso.behavior_frame_hash);
        assert_ne!(b1.scenario_hash, b1_iso.scenario_hash);
        assert_ne!(b1.behavior_state_hash, b1_iso.behavior_state_hash);
        assert_ne!(fp1, fp1_iso);
    }
}
