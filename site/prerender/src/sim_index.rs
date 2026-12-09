//! Track F `sim-index-v1` discovery index (`api/v1/sim-index.json`),
//! TF-1 locked behavioral fingerprinting, controlled taxonomy, and refusal validation.

use crate::content::{Content, SimulationEntry};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Canonical `sim-index-v1` schema version string.
pub const SIM_INDEX_SCHEMA_VERSION: &str = "1.0.0";

/// Fingerprint provenance tag for simulations backed by committed `site/content/fingerprints/*.toml`.
pub const FINGERPRINT_SOURCE_PRODUCT: &str = "sim-product-v1";

/// Fingerprint provenance tag for unmigrated legacy packs without per-scenario `SimProduct` locks.
pub const FINGERPRINT_SOURCE_LEGACY: &str = "pack-wasm-legacy";

/// Allowed Track F difficulty levels.
pub const DIFFICULTY_LEVELS: &[&str] = &["intro", "practitioner", "production"];

/// Committed controlled vocabulary for `concept_tags` (no raw unvalidated slug fragments).
pub const CONTROLLED_CONCEPT_TAGS: &[&str] = &[
    "aerospace-engineering",
    "agentic-systems",
    "astrodynamics",
    "bioinformatics",
    "capacity-planning",
    "cgroups-oom",
    "chaos-theory",
    "class-imbalance",
    "cloud-reliability",
    "combinatorial-optimization",
    "computational-biology",
    "conservation-laws",
    "control-theory",
    "data-drift",
    "deterministic-runtime",
    "differential-equations",
    "distributed-training",
    "dynamic-programming",
    "dynamical-systems",
    "energy-engineering",
    "energy-storage",
    "enzyme-kinetics",
    "epidemiology",
    "evaluation-leakage",
    "feature-store-skew",
    "fluid-dynamics",
    "graph-algorithms",
    "grid-control",
    "in-silico-modeling",
    "k8s-gpu-scheduling",
    "kv-cache",
    "latency-tail",
    "littles-law",
    "lora",
    "metaheuristics",
    "molecular-docking",
    "monte-carlo",
    "n-body-dynamics",
    "nuclear-kinetics",
    "numerical-stability",
    "operations-research",
    "orbital-mechanics",
    "pharmacokinetics",
    "posix-pipes",
    "power-systems",
    "quantization",
    "quantitative-finance",
    "queueing-theory",
    "reaction-diffusion",
    "reinforcement-learning",
    "roofline",
    "search-algorithms",
    "simulated-annealing",
    "sovereign-stack",
    "statistical-inference",
    "stochastic-processes",
    "swarm-intelligence",
    "symplectic-integration",
    "trajectory-optimization",
    "variance-amplification",
    "variance-reduction",
    "vram-oom",
    "wasm-systems",
    "wave-mechanics",
    "wip-control",
];

const KEYWORD_CONCEPT_TAGS: &[(&str, &str)] = &[
    ("kepler", "n-body-dynamics"),
    ("lagrange", "n-body-dynamics"),
    ("n-body", "n-body-dynamics"),
    ("three-body", "n-body-dynamics"),
    ("little", "littles-law"),
    ("kanban", "wip-control"),
    ("kingman", "variance-amplification"),
    ("erlang", "capacity-planning"),
    ("annealing", "simulated-annealing"),
    ("knapsack", "dynamic-programming"),
    ("alignment", "dynamic-programming"),
    ("max-flow", "graph-algorithms"),
    ("coloring", "graph-algorithms"),
    ("astar", "graph-algorithms"),
    ("mdp", "reinforcement-learning"),
    ("pong-rl", "reinforcement-learning"),
    ("sobol", "variance-reduction"),
    ("importance", "variance-reduction"),
    ("bootstrap", "statistical-inference"),
    ("lorenz", "chaos-theory"),
    ("pendulum", "chaos-theory"),
    ("wave", "wave-mechanics"),
    ("diffusion", "reaction-diffusion"),
    ("sir-", "epidemiology"),
    ("seir", "epidemiology"),
    ("pkpd", "pharmacokinetics"),
    ("enzyme", "enzyme-kinetics"),
    ("docking", "molecular-docking"),
    ("reactor", "nuclear-kinetics"),
    ("battery", "energy-storage"),
    ("boids", "swarm-intelligence"),
    ("load-balancer", "cloud-reliability"),
    ("agent", "agentic-systems"),
    ("pid", "control-theory"),
    ("cfl", "numerical-stability"),
    ("glass-kernel", "posix-pipes"),
    ("glass-kernel", "cgroups-oom"),
    ("k8s-living-rack", "k8s-gpu-scheduling"),
    ("k8s-living-rack", "cgroups-oom"),
    ("k8s-living-rack", "cloud-reliability"),
    ("llm-gpu-theater", "kv-cache"),
    ("llm-gpu-theater", "vram-oom"),
    ("llm-gpu-theater", "quantization"),
    ("llm-gpu-theater", "lora"),
    ("llm-gpu-theater", "roofline"),
    ("llm-gpu-theater", "distributed-training"),
    ("llm-gpu-theater", "data-drift"),
    ("llm-gpu-theater", "class-imbalance"),
    ("llm-gpu-theater", "evaluation-leakage"),
    ("llm-gpu-theater", "feature-store-skew"),
];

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
    pub difficulty: String,
    pub mechanism: String,
    pub concept_tags: Vec<String>,
    pub failure_modes: Vec<String>,
    pub presets: Vec<String>,
    pub course_topics: Vec<String>,
    pub contract: String,
    pub crate_name: String,
    pub repo_commit: String,
    pub fingerprint: String,
    pub fingerprint_source: String,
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

/// Committed TF-1 per-scenario behavioral fingerprint loaded from `site/content/fingerprints/*.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedScenarioFingerprint {
    pub scenario_hash: String,
    pub behavior_state_hash: String,
    pub behavior_frame_hash: String,
}

/// Map of `sim_id -> scenario_id -> LockedScenarioFingerprint`.
pub type FingerprintLockMap = BTreeMap<String, BTreeMap<String, LockedScenarioFingerprint>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FingerprintLockFile {
    schema_version: String,
    simulation: Vec<LockedSimEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LockedSimEntry {
    id: String,
    scenario: Vec<LockedScenarioToml>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LockedScenarioToml {
    id: String,
    scenario_hash: String,
    behavior_state_hash: String,
    behavior_frame_hash: String,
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

/// Compute canonical `scenario_hash` (`sim-scenario-v1`) solely from scenario metadata and beats.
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

/// Compute Track D priority score using product formula `share_pull * teach_value * build_cost` (`1..=125`).
pub fn compute_track_d_score(share_pull: u8, teach_value: u8, build_cost: u8) -> u8 {
    share_pull.clamp(1, 5) * teach_value.clamp(1, 5) * build_cost.clamp(1, 5)
}

fn insert_locked_scenario(
    path: &Path,
    sim_id: &str,
    sc: LockedScenarioToml,
    sim_map: &mut BTreeMap<String, LockedScenarioFingerprint>,
) -> Result<(), String> {
    require_non_empty(&sc.id, "scenario.id", sim_id)?;
    if !is_hex_len(&sc.scenario_hash, 64)
        || !is_hex_len(&sc.behavior_state_hash, 64)
        || !is_hex_len(&sc.behavior_frame_hash, 64)
    {
        return Err(format!(
            "{}: {sim_id}/{} has invalid 64-hex hash",
            path.display(),
            sc.id
        ));
    }
    let prev = sim_map.insert(
        sc.id.clone(),
        LockedScenarioFingerprint {
            scenario_hash: sc.scenario_hash,
            behavior_state_hash: sc.behavior_state_hash,
            behavior_frame_hash: sc.behavior_frame_hash,
        },
    );
    if prev.is_some() {
        return Err(format!(
            "{}: duplicate locked scenario '{sim_id}/{}'",
            path.display(),
            sc.id
        ));
    }
    Ok(())
}

fn path_io_err(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn parse_lock_file(path: &Path, out: &mut FingerprintLockMap) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(path_io_err(path))?;
    let doc: FingerprintLockFile =
        toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.schema_version != SIM_INDEX_SCHEMA_VERSION {
        return Err(format!(
            "{}: schema_version '{}' != '{SIM_INDEX_SCHEMA_VERSION}'",
            path.display(),
            doc.schema_version
        ));
    }
    for sim in doc.simulation {
        require_non_empty(&sim.id, "simulation.id", &path.display().to_string())?;
        let sim_map = out.entry(sim.id.clone()).or_default();
        for sc in sim.scenario {
            insert_locked_scenario(path, &sim.id, sc, sim_map)?;
        }
    }
    Ok(())
}

/// Load optional committed `content_dir/fingerprints/*.toml` TF-1 behavioral lock files.
pub fn load_fingerprint_locks(content_dir: &Path) -> Result<FingerprintLockMap, String> {
    let dir = content_dir.join("fingerprints");
    if !dir.is_dir() {
        return Ok(BTreeMap::new());
    }
    let mut paths = Vec::new();
    for entry in fs::read_dir(&dir).map_err(path_io_err(&dir))? {
        let path = entry.map_err(path_io_err(&dir))?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut out = BTreeMap::new();
    for path in paths {
        parse_lock_file(&path, &mut out)?;
    }
    Ok(out)
}

fn domain_meta(domain: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match domain {
        "orbital" => (
            &[
                "orbital-mechanics",
                "symplectic-integration",
                "astrodynamics",
            ],
            &[
                "Orbital Mechanics",
                "Symplectic Integration",
                "Astrodynamics",
            ],
        ),
        "queueing" => (
            &["queueing-theory", "latency-tail", "operations-research"],
            &[
                "Queueing Theory",
                "Operations Research",
                "Systems Performance",
            ],
        ),
        "optimization" => (
            &[
                "combinatorial-optimization",
                "search-algorithms",
                "metaheuristics",
            ],
            &["Combinatorial Optimization", "Algorithms", "Metaheuristics"],
        ),
        "montecarlo" => (
            &[
                "monte-carlo",
                "stochastic-processes",
                "quantitative-finance",
            ],
            &[
                "Monte Carlo Methods",
                "Quantitative Finance",
                "Stochastic Simulation",
            ],
        ),
        "dynamical" => (
            &[
                "dynamical-systems",
                "differential-equations",
                "conservation-laws",
            ],
            &[
                "Dynamical Systems",
                "Differential Equations",
                "Computational Physics",
            ],
        ),
        "labs" => (
            &["sovereign-stack", "deterministic-runtime", "wasm-systems"],
            &[
                "Sovereign AI Stack",
                "Systems Engineering",
                "Deterministic Computing",
            ],
        ),
        "energy" => (
            &["power-systems", "grid-control", "energy-engineering"],
            &["Power Systems", "Energy Engineering", "Control Theory"],
        ),
        "bio" => (
            &[
                "bioinformatics",
                "in-silico-modeling",
                "computational-biology",
            ],
            &[
                "Computational Biology",
                "Bioinformatics",
                "Pharmacokinetics",
            ],
        ),
        _ => (
            &[
                "aerospace-engineering",
                "fluid-dynamics",
                "trajectory-optimization",
            ],
            &["Aerospace Engineering", "Fluid Dynamics", "Swarm Systems"],
        ),
    }
}

fn derive_concept_tags(s: &SimulationEntry) -> Vec<String> {
    let (domain_tags, _) = domain_meta(&s.domain);
    let mut tags = BTreeSet::new();
    for &t in domain_tags {
        tags.insert(t.to_string());
    }
    let haystack = format!("{} {} {}", s.slug, s.title, s.equation_label).to_ascii_lowercase();
    for &(needle, tag) in KEYWORD_CONCEPT_TAGS {
        if haystack.contains(needle) {
            tags.insert(tag.to_string());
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

fn derive_difficulty(s: &SimulationEntry) -> &'static str {
    if s.apr_blob.is_some()
        || s.bundle.starts_with("sim-pack-")
        || matches!(
            s.bundle.as_str(),
            "tierb" | "aero" | "cloud" | "agents" | "energy" | "webos" | "k8s" | "mlops"
        )
    {
        "production"
    } else if s.featured && matches!(s.bundle.as_str(), "sim" | "demos" | "labs") {
        "intro"
    } else {
        "practitioner"
    }
}

fn crate_name_for_pack(pack: &str) -> String {
    format!("{}-web", pack.replace('_', "-"))
}

fn score_track_d(s: &SimulationEntry) -> u8 {
    let share_pull: u8 = 3 + u8::from(s.featured) + u8::from(s.apr_blob.is_some());
    let teach_value: u8 =
        3 + u8::from(s.contract.len() >= 60) + u8::from(s.falsification.len() >= 60);
    let build_cost: u8 =
        3 + u8::from(
            s.bundle.starts_with("sim-pack-") || matches!(s.bundle.as_str(), "sim" | "demos"),
        ) + u8::from(s.apr_blob.is_some());
    compute_track_d_score(share_pull, teach_value, build_cost)
}

struct ScenarioTemplate {
    id: &'static str,
    title: String,
    duration_s: f64,
    beats: Vec<SimBeat>,
}

fn scenario_templates_for_sim(s: &SimulationEntry) -> Vec<ScenarioTemplate> {
    vec![
        ScenarioTemplate {
            id: "baseline",
            title: format!("{} — Baseline Contract Run", s.title),
            duration_s: 12.0,
            beats: vec![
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
        },
        ScenarioTemplate {
            id: "falsification-probe",
            title: format!("{} — Falsification Boundary", s.title),
            duration_s: 10.0,
            beats: vec![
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
        },
    ]
}

fn resolve_scenarios_for_sim(
    s: &SimulationEntry,
    wasm_sha256: &str,
    sim_locks: Option<&BTreeMap<String, LockedScenarioFingerprint>>,
) -> Result<(Vec<SimScenario>, &'static str), String> {
    let templates = scenario_templates_for_sim(s);
    let source = if sim_locks.is_some() {
        FINGERPRINT_SOURCE_PRODUCT
    } else {
        FINGERPRINT_SOURCE_LEGACY
    };
    let mut scenarios = Vec::with_capacity(templates.len());
    for tpl in templates {
        let scenario_hash =
            compute_scenario_hash(tpl.id, &tpl.title, tpl.duration_s, false, &tpl.beats);
        let (behavior_state_hash, behavior_frame_hash) = match sim_locks {
            Some(locks) => {
                let locked = locks.get(tpl.id).ok_or_else(|| {
                    format!(
                        "{}: committed fingerprint lock missing scenario '{}'",
                        s.slug, tpl.id
                    )
                })?;
                if locked.scenario_hash != scenario_hash {
                    return Err(format!(
                        "{}/{}: committed scenario_hash '{}' disagrees with canonical '{scenario_hash}'",
                        s.slug, tpl.id, locked.scenario_hash
                    ));
                }
                (
                    locked.behavior_state_hash.clone(),
                    locked.behavior_frame_hash.clone(),
                )
            }
            None => (wasm_sha256.to_string(), wasm_sha256.to_string()),
        };
        scenarios.push(SimScenario {
            id: tpl.id.to_string(),
            title: tpl.title,
            scenario_hash,
            behavior_state_hash,
            behavior_frame_hash,
            duration_s: tpl.duration_s,
            silent: false,
            beats: tpl.beats,
        });
    }
    Ok((scenarios, source))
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

/// Build and validate a complete `SimIndexV1` from loaded catalog content, pack metadata,
/// built poster bytes, and optional committed TF-1 fingerprint lock records.
pub fn build_sim_index(
    c: &Content,
    packs: &BTreeMap<String, PackAssetMeta>,
    files: &BTreeMap<String, Vec<u8>>,
    locks: &FingerprintLockMap,
) -> Result<SimIndexV1, String> {
    let mut simulations = Vec::with_capacity(c.simulations.len());
    let mut expected_ids = BTreeSet::new();
    for s in &c.simulations {
        let pack = packs
            .get(&s.bundle)
            .ok_or_else(|| format!("{}: missing pack asset metadata '{}'", s.slug, s.bundle))?;
        let poster_rel = format!("posters/simulations/{}.png", s.slug);
        let poster_bytes = files
            .get(&poster_rel)
            .ok_or_else(|| format!("{}: missing built poster '{poster_rel}'", s.slug))?;
        let (scenarios, fingerprint_source) =
            resolve_scenarios_for_sim(s, &pack.wasm_sha256, locks.get(&s.slug))?;
        let fingerprint = compute_sim_fingerprint(&scenarios);
        expected_ids.insert(s.slug.clone());
        simulations.push(SimIndexEntry {
            id: s.slug.clone(),
            title: s.title.clone(),
            category: s.domain.clone(),
            difficulty: derive_difficulty(s).to_string(),
            mechanism: s.summary.trim().to_string(),
            concept_tags: derive_concept_tags(s),
            failure_modes: vec![s.falsification.trim().to_string()],
            presets: vec![s.preset.clone()],
            course_topics: derive_course_topics(s),
            contract: s.contract.trim().to_string(),
            crate_name: crate_name_for_pack(&s.bundle),
            repo_commit: pack.repo_commit.clone(),
            fingerprint,
            fingerprint_source: fingerprint_source.to_string(),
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
    locks: &FingerprintLockMap,
) -> Result<String, String> {
    let index = build_sim_index(c, packs, files, locks)?;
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

fn validate_scenario_provenance(
    sc: &SimScenario,
    fingerprint_source: &str,
    wasm_sha256: &str,
    ctx: &str,
) -> Result<(), String> {
    if !is_hex_len(&sc.scenario_hash, 64)
        || !is_hex_len(&sc.behavior_state_hash, 64)
        || !is_hex_len(&sc.behavior_frame_hash, 64)
    {
        return Err(format!("{ctx}: invalid 64-hex scenario/behavior hash"));
    }
    if fingerprint_source == FINGERPRINT_SOURCE_PRODUCT
        && (sc.behavior_state_hash == wasm_sha256 || sc.behavior_frame_hash == wasm_sha256)
    {
        return Err(format!(
            "{ctx}: sim-product-v1 behavioral hash must not equal pack wasm_sha256"
        ));
    }
    let legacy_eq = sc.behavior_state_hash == wasm_sha256 && sc.behavior_frame_hash == wasm_sha256;
    if fingerprint_source == FINGERPRINT_SOURCE_LEGACY && !legacy_eq {
        return Err(format!(
            "{ctx}: pack-wasm-legacy entry must record wasm_sha256 honestly without synthetic hashes"
        ));
    }
    Ok(())
}

fn validate_scenario(
    sc: &SimScenario,
    sim_id: &str,
    fingerprint_source: &str,
    wasm_sha256: &str,
    seen: &mut BTreeSet<String>,
) -> Result<(), String> {
    require_non_empty(&sc.id, "scenario.id", sim_id)?;
    if !seen.insert(sc.id.clone()) {
        return Err(format!("{sim_id}: duplicate scenario id '{}'", sc.id));
    }
    let ctx = format!("{sim_id}/{}", sc.id);
    require_non_empty(&sc.title, "scenario.title", &ctx)?;
    validate_scenario_provenance(sc, fingerprint_source, wasm_sha256, &ctx)?;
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
        ("difficulty", sim.difficulty.as_str()),
        ("mechanism", sim.mechanism.as_str()),
        ("contract", sim.contract.as_str()),
        ("crate_name", sim.crate_name.as_str()),
        ("repo_commit", sim.repo_commit.as_str()),
        ("fingerprint", sim.fingerprint.as_str()),
        ("fingerprint_source", sim.fingerprint_source.as_str()),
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
    if !DIFFICULTY_LEVELS.contains(&sim.difficulty.as_str()) {
        return Err(format!(
            "{}: invalid difficulty '{}' (expected intro|practitioner|production)",
            sim.id, sim.difficulty
        ));
    }
    if sim.fingerprint_source != FINGERPRINT_SOURCE_PRODUCT
        && sim.fingerprint_source != FINGERPRINT_SOURCE_LEGACY
    {
        return Err(format!(
            "{}: invalid fingerprint_source '{}'",
            sim.id, sim.fingerprint_source
        ));
    }
    if !(1..=125).contains(&sim.track_d_score) {
        return Err(format!(
            "{}: track_d_score {} out of Track D product range 1..=125",
            sim.id, sim.track_d_score
        ));
    }
    if !sim.poster_image.ends_with(".png") {
        return Err(format!(
            "{}: poster_image '{}' must reference a 1200x630 .png poster",
            sim.id, sim.poster_image
        ));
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

fn validate_concept_tags(tags: &[String], sim_id: &str) -> Result<(), String> {
    require_non_empty_list(tags, 3, "concept_tags", sim_id)?;
    let mut seen = BTreeSet::new();
    for tag in tags {
        if !CONTROLLED_CONCEPT_TAGS.contains(&tag.as_str()) {
            return Err(format!(
                "{sim_id}: concept_tag '{tag}' is not in CONTROLLED_CONCEPT_TAGS"
            ));
        }
        if !seen.insert(tag.as_str()) {
            return Err(format!("{sim_id}: duplicate concept_tag '{tag}'"));
        }
    }
    Ok(())
}

fn validate_sim_entry(sim: &SimIndexEntry, seen_ids: &mut BTreeSet<String>) -> Result<(), String> {
    validate_sim_scalars(sim)?;
    if !seen_ids.insert(sim.id.clone()) {
        return Err(format!("duplicate simulation id '{}'", sim.id));
    }
    validate_concept_tags(&sim.concept_tags, &sim.id)?;
    require_non_empty_list(&sim.failure_modes, 1, "failure_modes", &sim.id)?;
    require_non_empty_list(&sim.presets, 1, "presets", &sim.id)?;
    require_non_empty_list(&sim.course_topics, 1, "course_topics", &sim.id)?;
    if sim.scenarios.is_empty() {
        return Err(format!("{}: simulation has 0 scenarios", sim.id));
    }
    let mut seen_scenarios = BTreeSet::new();
    for sc in &sim.scenarios {
        validate_scenario(
            sc,
            &sim.id,
            &sim.fingerprint_source,
            &sim.wasm_sha256,
            &mut seen_scenarios,
        )?;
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

/// Enforce all Track F `sim-index-v1` schema, taxonomy, narration, fingerprint, and retirement refusal rules.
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

    fn build_real_index() -> (SimIndexV1, BTreeSet<String>) {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let content_dir = site.join("content");
        let c = content::load(&content_dir).expect("content loads");
        let locks = load_fingerprint_locks(&content_dir).expect("locks load");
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
            let svg = poster::sim_poster(s, &c.tokens);
            let png = poster::rasterize_svg_to_og_png(&svg, &c.tokens.bg_ground)
                .expect("poster png rasterizes");
            files.insert(format!("posters/simulations/{}.png", s.slug), png);
        }
        let json_a = render_sim_index(&c, &packs, &files, &locks).expect("render 1");
        let json_b = render_sim_index(&c, &packs, &files, &locks).expect("render 2");
        assert_eq!(json_a, json_b, "sim-index.json must be byte-identical");
        let index: SimIndexV1 = serde_json::from_str(&json_a).expect("parses strictly");
        let expected: BTreeSet<String> = c.simulations.iter().map(|s| s.slug.clone()).collect();
        (index, expected)
    }

    fn hash_vec(tag: &str, vals: &[f64]) -> String {
        let mut h = Sha256::new();
        h.update(tag.as_bytes());
        h.update([0u8]);
        for &v in vals {
            h.update(((v * 1e6).round() as i64).to_le_bytes());
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    fn run_kepler_verlet(
        ecc: f64,
        dt: f64,
        beat_times: &[f64],
        duration_s: f64,
    ) -> (String, String) {
        let eval = |times: &[f64], tag: &str| -> Vec<String> {
            let (mut x, mut y) = (1.0 - ecc, 0.0);
            let (mut vx, mut vy) = (0.0, ((1.0 + ecc) / (1.0 - ecc)).sqrt());
            let mut step = 0u64;
            let mut out = Vec::with_capacity(times.len());
            for &t in times {
                let target = (t / dt).round() as u64;
                while step < target {
                    let r3 = (x * x + y * y).powf(1.5);
                    vx += 0.5 * dt * (-x / r3);
                    vy += 0.5 * dt * (-y / r3);
                    x += dt * vx;
                    y += dt * vy;
                    let r3n = (x * x + y * y).powf(1.5);
                    vx += 0.5 * dt * (-x / r3n);
                    vy += 0.5 * dt * (-y / r3n);
                    step += 1;
                }
                out.push(hash_vec(tag, &[x, y, vx, vy]));
            }
            out
        };
        let beat_h = eval(beat_times, "kepler-state-v1");
        let frame_times: Vec<f64> = [0.1, 0.3, 0.5, 0.7, 0.9]
            .iter()
            .map(|f| duration_s * f)
            .collect();
        let frame_h = eval(&frame_times, "kepler-frame-v1");
        let beat_refs: Vec<&str> = beat_h.iter().map(String::as_str).collect();
        let frame_refs: Vec<&str> = frame_h.iter().map(String::as_str).collect();
        (
            compute_behavior_state_hash(&beat_refs),
            compute_behavior_frame_hash(&frame_refs),
        )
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
    fn builds_deterministic_full_sim_index_with_product_and_legacy_provenance() {
        let (index, expected) = build_real_index();
        assert_eq!(index.schema_version, "1.0.0");
        assert_eq!(index.simulations.len(), expected.len());
        assert!(index.simulations.len() >= 50);
        assert!(index.retired.is_empty());
        validate_sim_index(&index, &expected, Some(&index)).expect("valid against itself");

        let product_sims: Vec<&SimIndexEntry> = index
            .simulations
            .iter()
            .filter(|s| s.fingerprint_source == FINGERPRINT_SOURCE_PRODUCT)
            .collect();
        let legacy_sims: Vec<&SimIndexEntry> = index
            .simulations
            .iter()
            .filter(|s| s.fingerprint_source == FINGERPRINT_SOURCE_LEGACY)
            .collect();
        assert_eq!(product_sims.len(), 7);
        assert!(product_sims.iter().any(|s| s.id == "glass-kernel-os"));
        assert!(product_sims.iter().any(|s| s.id == "k8s-living-rack"));
        assert!(product_sims.iter().any(|s| s.id == "llm-gpu-theater"));
        assert!(!legacy_sims.is_empty());

        // Verify committed earth-sun-kepler lock hashes match real Kepler velocity-Verlet math (zero wasm_sha256)
        let kepler = product_sims
            .iter()
            .find(|s| s.id == "earth-sun-kepler")
            .expect("earth-sun-kepler locked");
        let (k_st, k_fr) = run_kepler_verlet(0.0167, 0.005, &[0.0, 6.0, 12.0], 12.0);
        assert_eq!(kepler.scenarios[0].behavior_state_hash, k_st);
        assert_eq!(kepler.scenarios[0].behavior_frame_hash, k_fr);
        assert_ne!(kepler.scenarios[0].behavior_state_hash, kepler.wasm_sha256);

        // Verify controlled vocabulary invariants & difficulty distribution & Track D product range
        let diffs: BTreeSet<&str> = index
            .simulations
            .iter()
            .map(|s| s.difficulty.as_str())
            .collect();
        assert_eq!(diffs.len(), 3);
        assert!(index
            .simulations
            .iter()
            .all(|s| (1..=125).contains(&s.track_d_score)));

        // Exercise missing pack, missing poster, blank equation_label, and optional fingerprints dir
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = content::load(&site.join("content")).expect("content loads");
        let mut blank_eq = c.simulations[0].clone();
        blank_eq.equation_label = " ".into();
        assert_eq!(derive_course_topics(&blank_eq).len(), 3);
        let empty_locks = FingerprintLockMap::new();
        assert!(build_sim_index(&c, &BTreeMap::new(), &BTreeMap::new(), &empty_locks).is_err());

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
        assert!(build_sim_index(&c, &only_packs, &BTreeMap::new(), &empty_locks).is_err());

        // Missing fingerprints dir returns empty map cleanly; missing lock file errors cleanly
        assert!(
            load_fingerprint_locks(Path::new("/nonexistent-content-dir"))
                .expect("optional dir")
                .is_empty()
        );
        assert!(parse_lock_file(
            Path::new("/nonexistent-lock.toml"),
            &mut FingerprintLockMap::new()
        )
        .is_err());
    }

    #[test]
    fn falsifiers_refuse_corrupt_or_stale_fingerprint_lock_files() {
        let tmp = std::env::temp_dir().join(format!("ipaiml-fplock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let fp_dir = tmp.join("fingerprints");
        fs::create_dir_all(&fp_dir).unwrap();
        fs::write(fp_dir.join("README.txt"), "ignored non-toml").unwrap();
        assert!(load_fingerprint_locks(&tmp)
            .expect("ignores non-toml")
            .is_empty());

        // Invalid TOML refused
        fs::write(fp_dir.join("bad.toml"), "not = [toml").unwrap();
        assert!(load_fingerprint_locks(&tmp).is_err());

        // Wrong schema_version refused
        fs::write(
            fp_dir.join("bad.toml"),
            "schema_version = \"9.9.9\"\nsimulation = []\n",
        )
        .unwrap();
        assert!(load_fingerprint_locks(&tmp).is_err());

        // Invalid 64-hex hash refused
        fs::write(
            fp_dir.join("bad.toml"),
            "schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n[[simulation.scenario]]\nid = \"baseline\"\nscenario_hash = \"bad\"\nbehavior_state_hash = \"bad\"\nbehavior_frame_hash = \"bad\"\n",
        )
        .unwrap();
        assert!(load_fingerprint_locks(&tmp).is_err());

        // Duplicate locked scenario refused
        let h = "a".repeat(64);
        fs::write(
            fp_dir.join("bad.toml"),
            format!(
                "schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n\
                 [[simulation.scenario]]\nid = \"baseline\"\nscenario_hash = \"{h}\"\nbehavior_state_hash = \"{h}\"\nbehavior_frame_hash = \"{h}\"\n\
                 [[simulation.scenario]]\nid = \"baseline\"\nscenario_hash = \"{h}\"\nbehavior_state_hash = \"{h}\"\nbehavior_frame_hash = \"{h}\"\n"
            ),
        )
        .unwrap();
        assert!(load_fingerprint_locks(&tmp).is_err());
        let _ = fs::remove_dir_all(&tmp);

        // Missing scenario or stale scenario_hash in lock map refused by build_sim_index
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = content::load(&site.join("content")).expect("content loads");
        let sim0 = &c.simulations[0];
        let mut stale_locks = BTreeMap::new();
        stale_locks.insert(
            "baseline".to_string(),
            LockedScenarioFingerprint {
                scenario_hash: "0".repeat(64),
                behavior_state_hash: "1".repeat(64),
                behavior_frame_hash: "2".repeat(64),
            },
        );
        assert!(resolve_scenarios_for_sim(sim0, &"f".repeat(64), Some(&stale_locks)).is_err());
        assert!(resolve_scenarios_for_sim(sim0, &"f".repeat(64), Some(&BTreeMap::new())).is_err());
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
    fn falsifiers_refuse_taxonomy_provenance_narration_and_bad_hashes() {
        let (base, expected) = build_real_index();

        // Empty required field refused
        let mut empty_mech = base.clone();
        empty_mech.simulations[0].mechanism = " ".into();
        assert!(validate_sim_index(&empty_mech, &expected, None).is_err());

        // Invalid difficulty, invalid fingerprint_source, out-of-range track_d_score refused
        let mut bad_diff = base.clone();
        bad_diff.simulations[0].difficulty = "expert".into();
        assert!(validate_sim_index(&bad_diff, &expected, None).is_err());

        let mut bad_src = base.clone();
        bad_src.simulations[0].fingerprint_source = "fake-duffing".into();
        assert!(validate_sim_index(&bad_src, &expected, None).is_err());

        let mut bad_score = base.clone();
        bad_score.simulations[0].track_d_score = 126;
        assert!(validate_sim_index(&bad_score, &expected, None).is_err());

        // Uncontrolled concept_tag and duplicate concept_tag and < 3 concept_tags refused
        let mut garbage_tag = base.clone();
        garbage_tag.simulations[0].concept_tags[0] = "sim-orb-001".into();
        assert!(validate_sim_index(&garbage_tag, &expected, None).is_err());

        let mut dup_tag = base.clone();
        let t0 = dup_tag.simulations[0].concept_tags[0].clone();
        dup_tag.simulations[0].concept_tags[1] = t0;
        assert!(validate_sim_index(&dup_tag, &expected, None).is_err());

        let mut few_tags = base.clone();
        few_tags.simulations[0].concept_tags.truncate(2);
        assert!(validate_sim_index(&few_tags, &expected, None).is_err());

        // Empty failure_modes, presets, course_topics refused
        let mut no_fm = base.clone();
        no_fm.simulations[0].failure_modes.clear();
        assert!(validate_sim_index(&no_fm, &expected, None).is_err());

        let mut no_presets = base.clone();
        no_presets.simulations[0].presets.clear();
        assert!(validate_sim_index(&no_presets, &expected, None).is_err());

        let mut no_ct = base.clone();
        no_ct.simulations[0].course_topics.clear();
        assert!(validate_sim_index(&no_ct, &expected, None).is_err());

        // sim-product-v1 masquerading with wasm_sha256 refused; legacy with fabricated non-wasm hash refused
        let mut masquerade = base.clone();
        let wsha = masquerade.simulations[0].wasm_sha256.clone();
        masquerade.simulations[0].fingerprint_source = FINGERPRINT_SOURCE_PRODUCT.into();
        masquerade.simulations[0].scenarios[0].behavior_state_hash = wsha;
        masquerade.simulations[0].fingerprint =
            compute_sim_fingerprint(&masquerade.simulations[0].scenarios);
        assert!(validate_sim_index(&masquerade, &expected, None).is_err());

        let mut fake_legacy = base.clone();
        let leg_idx = fake_legacy
            .simulations
            .iter()
            .position(|s| s.fingerprint_source == FINGERPRINT_SOURCE_LEGACY)
            .expect("legacy sim");
        fake_legacy.simulations[leg_idx].scenarios[0].behavior_state_hash = "9".repeat(64);
        fake_legacy.simulations[leg_idx].fingerprint =
            compute_sim_fingerprint(&fake_legacy.simulations[leg_idx].scenarios);
        assert!(validate_sim_index(&fake_legacy, &expected, None).is_err());

        // Invalid hex digest length, non-PNG poster_image, & fingerprint mismatch refused
        let mut bad_poster = base.clone();
        bad_poster.simulations[0].poster_image = "/posters/simulations/x.svg".into();
        assert!(validate_sim_index(&bad_poster, &expected, None).is_err());

        let mut bad_hex = base.clone();
        bad_hex.simulations[0].wasm_sha256 = "not-hex".into();
        assert!(validate_sim_index(&bad_hex, &expected, None).is_err());

        let mut bad_fp = base.clone();
        bad_fp.simulations[0].fingerprint = "0".repeat(64);
        assert!(validate_sim_index(&bad_fp, &expected, None).is_err());

        // Duplicate scenario id, bad scenario hash, bad duration, empty beats, bad beat timestamp refused
        let mut dup_sc = base.clone();
        let sc0 = dup_sc.simulations[0].scenarios[0].clone();
        dup_sc.simulations[0].scenarios.push(sc0);
        assert!(validate_sim_index(&dup_sc, &expected, None).is_err());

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
        let src_v1 = "// Original comment\nconst DT: f64 = 0.005;\n";
        let src_comment_edit =
            "// Rewritten comment — changes wasm_sha256 in a pack build, MUST NOT change TF-1 hashes\nconst DT: f64 = 0.005;\n";
        let src_math_edit = "// Changed shared integrator step constant\nconst DT: f64 = 0.010;\n";

        let eval_sim = |ecc_a: f64, ecc_b: f64, dt: f64, b_title: &str| {
            let beats_a = vec![
                SimBeat {
                    at_s: 0.0,
                    label: "Perihelion".into(),
                    narration: "Initial state".into(),
                },
                SimBeat {
                    at_s: 6.0,
                    label: "Half Orbit".into(),
                    narration: "Midpoint check".into(),
                },
            ];
            let beats_b = vec![
                SimBeat {
                    at_s: 0.0,
                    label: "Eccentric Start".into(),
                    narration: "Stress setup".into(),
                },
                SimBeat {
                    at_s: 5.0,
                    label: "Aphelion".into(),
                    narration: "Stress peak".into(),
                },
            ];
            let (st_a, fr_a) = run_kepler_verlet(ecc_a, dt, &[0.0, 6.0], 12.0);
            let (st_b, fr_b) = run_kepler_verlet(ecc_b, dt, &[0.0, 5.0], 10.0);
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

        // (a) Comment-only edit => 0 diff across committed behavior_state_hash, behavior_frame_hash, fingerprint
        let dt_v1 = strip_comments_and_parse_dt(src_v1);
        let dt_comment = strip_comments_and_parse_dt(src_comment_edit);
        let (a1, b1, fp1) = eval_sim(0.0167, 0.25, dt_v1, "Scenario B");
        let (a1_c, b1_c, fp1_c) = eval_sim(0.0167, 0.25, dt_comment, "Scenario B");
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

        // (b) Editing Scenario B changes Scenario B's hashes & sim fingerprint with 0 change to Scenario A
        let (a1_iso, b1_iso, fp1_iso) = eval_sim(0.0167, 0.45, dt_v1, "Scenario B — High Ecc");
        assert_eq!(a1.scenario_hash, a1_iso.scenario_hash);
        assert_eq!(a1.behavior_state_hash, a1_iso.behavior_state_hash);
        assert_eq!(a1.behavior_frame_hash, a1_iso.behavior_frame_hash);
        assert_ne!(b1.scenario_hash, b1_iso.scenario_hash);
        assert_ne!(b1.behavior_state_hash, b1_iso.behavior_state_hash);
        assert_ne!(fp1, fp1_iso);

        // (c) Changing a shared math constant updates behavior_state_hash & fingerprint of every affected sim
        let dt_math = strip_comments_and_parse_dt(src_math_edit);
        let (a2_before, _, fp2_before) = eval_sim(0.10, 0.35, dt_v1, "Scenario B");
        let (a1_after, _, fp1_after) = eval_sim(0.0167, 0.25, dt_math, "Scenario B");
        let (a2_after, _, fp2_after) = eval_sim(0.10, 0.35, dt_math, "Scenario B");
        assert_ne!(a1.behavior_state_hash, a1_after.behavior_state_hash);
        assert_ne!(fp1, fp1_after);
        assert_ne!(a2_before.behavior_state_hash, a2_after.behavior_state_hash);
        assert_ne!(fp2_before, fp2_after);
    }
}
