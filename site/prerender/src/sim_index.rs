//! Track F `sim-index-v1` discovery index (`api/v1/sim-index.json`):
//! provenance-labelled behavioral fingerprints, controlled taxonomy, and the no-silent-drop ledger.
//!
//! Every value in the index is computed from the shipped artefact, read from a hash-checked
//! file, taken from the build stamp (real commit and committer time), or carries a label that
//! says what it is. Nothing is invented.

use crate::content::{Content, SimulationEntry};
use crate::stamp::BuildStamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Canonical `sim-index-v1` schema version string.
pub const SIM_INDEX_SCHEMA_VERSION: &str = "1.0.0";

/// Fingerprint provenance label: `behavior_state_hash` was computed by a NATIVE build of the
/// simulation crate that lives in this repository (`crates/<pack>-web`), at the beat boundaries
/// of the scenario. It is a hash of simulation state, not a hash of the shipped wasm bytes.
/// The committed lock is recomputed from the crate by a unit test and refused on mismatch.
pub const FINGERPRINT_SOURCE_NATIVE: &str = "crate-native-state-v1";

/// Fingerprint provenance label for vendored prebuilt packs whose source is not in this
/// repository: `behavior_state_hash` is the pack wasm sha256, i.e. a build identity, NOT a
/// behavioral measurement.
pub const FINGERPRINT_SOURCE_LEGACY: &str = "pack-wasm-legacy";

/// Allowed Track F difficulty levels.
pub const DIFFICULTY_LEVELS: &[&str] = &["intro", "practitioner", "production"];

/// Lowest `track_d_score` the catalog heuristic can produce (every factor is at least 3).
pub const TRACK_D_SCORE_MIN: u8 = 27;

/// Highest `track_d_score` the catalog heuristic can produce (every factor is at most 5).
pub const TRACK_D_SCORE_MAX: u8 = 125;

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

/// Keyword to concept-tag table. A keyword matches only as WHOLE TOKENS (runs of ASCII
/// letters and digits) of the slug, title or equation label, never as a substring.
const KEYWORD_CONCEPT_TAGS: &[(&str, &str)] = &[
    ("kepler", "n-body-dynamics"),
    ("keplerian", "n-body-dynamics"),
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
    ("sir", "epidemiology"),
    ("seir", "epidemiology"),
    ("pkpd", "pharmacokinetics"),
    ("enzyme", "enzyme-kinetics"),
    ("docking", "molecular-docking"),
    ("reactor", "nuclear-kinetics"),
    ("battery", "energy-storage"),
    ("boids", "swarm-intelligence"),
    ("load-balancer", "cloud-reliability"),
    ("agent", "agentic-systems"),
    ("agentic", "agentic-systems"),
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

/// Single narration/timeline beat within a simulation scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimBeat {
    pub at_s: f64,
    pub label: String,
    pub narration: String,
}

/// Deterministic scenario record. `scenario_hash` is recomputed from the beats by the gate;
/// `behavior_state_hash` means what the simulation's `fingerprint_source` says it means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimScenario {
    pub id: String,
    pub title: String,
    pub scenario_hash: String,
    pub behavior_state_hash: String,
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
///
/// `site_commit` is the real git commit the site was built from and `generated_at` is that
/// commit's committer time (both come from the build stamp). `content_digest` is a SHA-256 over
/// the simulation records, so a content change is visible even when the commit is not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimIndexV1 {
    pub schema_version: String,
    pub generated_at: String,
    pub site_commit: String,
    pub content_digest: String,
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

/// Committed per-scenario `behavior_state_hash`, recomputed from the native crate by a unit test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedScenarioFingerprint {
    pub scenario_hash: String,
    pub behavior_state_hash: String,
}

/// Map of `sim_id -> scenario_id -> LockedScenarioFingerprint`.
pub type FingerprintLockMap = BTreeMap<String, BTreeMap<String, LockedScenarioFingerprint>>;

/// Every simulation id ever published (sorted, committed) plus structured retirements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedLedger {
    pub published: BTreeSet<String>,
    pub retired: Vec<RetiredSim>,
}

/// Everything besides the catalog and built files that the index is computed from.
pub struct SimIndexInputs<'a> {
    pub packs: &'a BTreeMap<String, PackAssetMeta>,
    pub locks: &'a FingerprintLockMap,
    pub ledger: &'a PublishedLedger,
    pub stamp: &'a BuildStamp,
}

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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishedIdsFile {
    ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetiredFile {
    retired: Vec<RetiredSim>,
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

/// Compute `behavior_state_hash` from ordered beat-boundary simulation-state hashes.
pub fn compute_behavior_state_hash(beat_state_hashes: &[&str]) -> String {
    sha256_domain_list("sim-behavior-state-v1", beat_state_hashes)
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
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Compute `content_digest`: SHA-256 over every simulation id, repo commit and fingerprint.
pub fn compute_content_digest(simulations: &[SimIndexEntry]) -> String {
    let mut h = Sha256::new();
    h.update(b"sim-index-content-digest-v1\0");
    for sim in simulations {
        h.update(sim.id.as_bytes());
        h.update([0u8]);
        h.update(sim.repo_commit.as_bytes());
        h.update([0u8]);
        h.update(sim.fingerprint.as_bytes());
        h.update([0u8]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Compute Track D heuristic score as the product `share_pull * teach_value * build_cost`.
///
/// Each factor is clamped to `3..=5`, so the score lies in `27..=125`. The factors are
/// derived from catalog flags by `score_track_d`; the score is a heuristic, not a measurement.
pub fn compute_track_d_score(share_pull: u8, teach_value: u8, build_cost: u8) -> u8 {
    share_pull.clamp(3, 5) * teach_value.clamp(3, 5) * build_cost.clamp(3, 5)
}

fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let raw = fs::read_to_string(path).map_err(path_io_err(path))?;
    toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))
}

fn insert_locked_scenario(
    path: &Path,
    sim_id: &str,
    sc: LockedScenarioToml,
    sim_map: &mut BTreeMap<String, LockedScenarioFingerprint>,
) -> Result<(), String> {
    require_non_empty(&sc.id, "scenario.id", sim_id)?;
    if !is_hex_len(&sc.scenario_hash, 64) || !is_hex_len(&sc.behavior_state_hash, 64) {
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
    let doc: FingerprintLockFile = read_toml(path)?;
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

/// Load optional committed `content_dir/fingerprints/*.toml` lock files.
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

/// Load the committed ledger `content_dir/sim-index/{published-ids,retired}.toml`.
///
/// `published-ids.toml` lists every simulation id ever published, strictly sorted and unique.
/// `retired.toml` carries the structured retirement records copied into `retired[]`.
pub fn load_published_ledger(content_dir: &Path) -> Result<PublishedLedger, String> {
    let dir = content_dir.join("sim-index");
    let ids_path = dir.join("published-ids.toml");
    let ids: PublishedIdsFile = read_toml(&ids_path)?;
    if ids.ids.is_empty() {
        return Err(format!("{}: ids[] is empty", ids_path.display()));
    }
    for id in &ids.ids {
        require_non_empty(id, "ids[]", &ids_path.display().to_string())?;
    }
    for pair in ids.ids.windows(2) {
        if pair[0] >= pair[1] {
            return Err(format!(
                "{}: ids must be strictly sorted and unique ('{}' then '{}')",
                ids_path.display(),
                pair[0],
                pair[1]
            ));
        }
    }
    let retired: RetiredFile = read_toml(&dir.join("retired.toml"))?;
    Ok(PublishedLedger {
        published: ids.ids.into_iter().collect(),
        retired: retired.retired,
    })
}

/// A domain's base concept tags and course topics, in that order.
type DomainMeta = (&'static [&'static str], &'static [&'static str]);

const DOMAIN_META: &[(&str, DomainMeta)] = &[
    (
        "orbital",
        (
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
    ),
    (
        "queueing",
        (
            &["queueing-theory", "latency-tail", "operations-research"],
            &[
                "Queueing Theory",
                "Operations Research",
                "Systems Performance",
            ],
        ),
    ),
    (
        "optimization",
        (
            &[
                "combinatorial-optimization",
                "search-algorithms",
                "metaheuristics",
            ],
            &["Combinatorial Optimization", "Algorithms", "Metaheuristics"],
        ),
    ),
    (
        "montecarlo",
        (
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
    ),
    (
        "dynamical",
        (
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
    ),
    (
        "labs",
        (
            &["sovereign-stack", "deterministic-runtime", "wasm-systems"],
            &[
                "Sovereign AI Stack",
                "Systems Engineering",
                "Deterministic Computing",
            ],
        ),
    ),
    (
        "energy",
        (
            &["power-systems", "grid-control", "energy-engineering"],
            &["Power Systems", "Energy Engineering", "Control Theory"],
        ),
    ),
    (
        "bio",
        (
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
    ),
];

/// Used for every domain that is not in `DOMAIN_META`.
const DEFAULT_DOMAIN_META: DomainMeta = (
    &[
        "aerospace-engineering",
        "fluid-dynamics",
        "trajectory-optimization",
    ],
    &["Aerospace Engineering", "Fluid Dynamics", "Swarm Systems"],
);

fn domain_meta(domain: &str) -> DomainMeta {
    DOMAIN_META
        .iter()
        .find(|(name, _)| *name == domain)
        .map_or(DEFAULT_DOMAIN_META, |(_, meta)| *meta)
}

/// Split text into lowercase tokens: maximal runs of ASCII letters and digits.
fn word_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// True when `needle` occurs as a contiguous run of WHOLE tokens in `hay`.
fn contains_token_run(hay: &[String], needle: &[String]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn derive_concept_tags(s: &SimulationEntry) -> Vec<String> {
    let (domain_tags, _) = domain_meta(&s.domain);
    let mut tags = BTreeSet::new();
    for &t in domain_tags {
        tags.insert(t.to_string());
    }
    let fields = [
        word_tokens(&s.slug),
        word_tokens(&s.title),
        word_tokens(&s.equation_label),
    ];
    for &(needle, tag) in KEYWORD_CONCEPT_TAGS {
        let needle = word_tokens(needle);
        if fields.iter().any(|hay| contains_token_run(hay, &needle)) {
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

/// Derive the crate name from the shipped wasm file name (`<crate_name>_bg.<hash>.wasm`).
fn crate_name_from_wasm_file(wasm_file: &str) -> Result<String, String> {
    let name = wasm_file.rsplit('/').next().unwrap_or(wasm_file);
    let stem = name.split('.').next().unwrap_or(name);
    stem.strip_suffix("_bg")
        .filter(|crate_stem| !crate_stem.is_empty())
        .map(|crate_stem| crate_stem.replace('_', "-"))
        .ok_or_else(|| format!("cannot derive crate name from wasm file '{wasm_file}'"))
}

/// Track D heuristic: three factors in `3..=5` computed from catalog flags and text length.
/// This is NOT a measurement of share pull, teaching value or build cost.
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

/// The committed behavior state hash for one scenario, refused when the lock has no entry for it
/// or was taken from a different scenario definition.
fn locked_behavior_state_hash(
    slug: &str,
    locks: &BTreeMap<String, LockedScenarioFingerprint>,
    scenario_id: &str,
    scenario_hash: &str,
) -> Result<String, String> {
    let locked = locks.get(scenario_id).ok_or_else(|| {
        format!("{slug}: committed fingerprint lock missing scenario '{scenario_id}'")
    })?;
    if locked.scenario_hash != scenario_hash {
        return Err(format!(
            "{slug}/{scenario_id}: committed scenario_hash '{}' disagrees with canonical '{scenario_hash}'",
            locked.scenario_hash
        ));
    }
    Ok(locked.behavior_state_hash.clone())
}

fn resolve_scenarios_for_sim(
    s: &SimulationEntry,
    wasm_sha256: &str,
    sim_locks: Option<&BTreeMap<String, LockedScenarioFingerprint>>,
) -> Result<(Vec<SimScenario>, &'static str), String> {
    let templates = scenario_templates_for_sim(s);
    let source = if sim_locks.is_some() {
        FINGERPRINT_SOURCE_NATIVE
    } else {
        FINGERPRINT_SOURCE_LEGACY
    };
    for locked_id in sim_locks.into_iter().flat_map(BTreeMap::keys) {
        if !templates.iter().any(|t| t.id == locked_id) {
            return Err(format!(
                "{}: committed fingerprint lock names unknown scenario '{locked_id}'",
                s.slug
            ));
        }
    }
    let mut scenarios = Vec::with_capacity(templates.len());
    for tpl in templates {
        let scenario_hash =
            compute_scenario_hash(tpl.id, &tpl.title, tpl.duration_s, false, &tpl.beats);
        let behavior_state_hash = match sim_locks {
            Some(locks) => locked_behavior_state_hash(&s.slug, locks, tpl.id, &scenario_hash)?,
            None => wasm_sha256.to_string(),
        };
        scenarios.push(SimScenario {
            id: tpl.id.to_string(),
            title: tpl.title,
            scenario_hash,
            behavior_state_hash,
            duration_s: tpl.duration_s,
            silent: false,
            beats: tpl.beats,
        });
    }
    Ok((scenarios, source))
}

/// Build and validate a complete `SimIndexV1` from loaded catalog content, pack metadata,
/// built poster bytes, committed fingerprint locks, the published-ids ledger and the build stamp.
pub fn build_sim_index(
    c: &Content,
    inputs: &SimIndexInputs<'_>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<SimIndexV1, String> {
    let expected_ids: BTreeSet<String> = c.simulations.iter().map(|s| s.slug.clone()).collect();
    for locked_id in inputs.locks.keys() {
        if !expected_ids.contains(locked_id) {
            return Err(format!(
                "committed fingerprint lock names '{locked_id}', which is not in the simulation catalog"
            ));
        }
    }
    let mut simulations = Vec::with_capacity(c.simulations.len());
    for s in &c.simulations {
        let pack = inputs
            .packs
            .get(&s.bundle)
            .ok_or_else(|| format!("{}: missing pack asset metadata '{}'", s.slug, s.bundle))?;
        let poster_rel = format!("posters/simulations/{}.png", s.slug);
        let poster_bytes = files
            .get(&poster_rel)
            .ok_or_else(|| format!("{}: missing built poster '{poster_rel}'", s.slug))?;
        let (scenarios, fingerprint_source) =
            resolve_scenarios_for_sim(s, &pack.wasm_sha256, inputs.locks.get(&s.slug))?;
        let fingerprint = compute_sim_fingerprint(&scenarios);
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
            crate_name: crate_name_from_wasm_file(&pack.wasm_file)?,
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
        generated_at: inputs.stamp.time().to_string(),
        site_commit: inputs.stamp.commit().to_string(),
        content_digest: compute_content_digest(&simulations),
        simulations,
        retired: inputs.ledger.retired.clone(),
    };
    validate_sim_index(&index, &expected_ids, &inputs.ledger.published)?;
    Ok(index)
}

/// Render deterministic `api/v1/sim-index.json` payload.
pub fn render_sim_index(
    c: &Content,
    inputs: &SimIndexInputs<'_>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<String, String> {
    let index = build_sim_index(c, inputs, files)?;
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
    if !is_hex_len(&sc.scenario_hash, 64) || !is_hex_len(&sc.behavior_state_hash, 64) {
        return Err(format!("{ctx}: invalid 64-hex scenario/behavior hash"));
    }
    if fingerprint_source == FINGERPRINT_SOURCE_NATIVE && sc.behavior_state_hash == wasm_sha256 {
        return Err(format!(
            "{ctx}: {FINGERPRINT_SOURCE_NATIVE} state hash must not equal pack wasm_sha256"
        ));
    }
    if fingerprint_source == FINGERPRINT_SOURCE_LEGACY && sc.behavior_state_hash != wasm_sha256 {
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
    let canonical = compute_scenario_hash(&sc.id, &sc.title, sc.duration_s, sc.silent, &sc.beats);
    if sc.scenario_hash != canonical {
        return Err(format!(
            "{ctx}: scenario_hash '{}' is not recomputed from the beats (expected {canonical})",
            sc.scenario_hash
        ));
    }
    Ok(())
}

fn validate_sim_required_fields(sim: &SimIndexEntry) -> Result<(), String> {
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
    Ok(())
}

fn validate_sim_scalars(sim: &SimIndexEntry) -> Result<(), String> {
    validate_sim_required_fields(sim)?;
    if !DIFFICULTY_LEVELS.contains(&sim.difficulty.as_str()) {
        return Err(format!(
            "{}: invalid difficulty '{}' (expected intro|practitioner|production)",
            sim.id, sim.difficulty
        ));
    }
    if sim.fingerprint_source != FINGERPRINT_SOURCE_NATIVE
        && sim.fingerprint_source != FINGERPRINT_SOURCE_LEGACY
    {
        return Err(format!(
            "{}: invalid fingerprint_source '{}'",
            sim.id, sim.fingerprint_source
        ));
    }
    if !(TRACK_D_SCORE_MIN..=TRACK_D_SCORE_MAX).contains(&sim.track_d_score) {
        return Err(format!(
            "{}: track_d_score {} outside the heuristic's range {TRACK_D_SCORE_MIN}..={TRACK_D_SCORE_MAX}",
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

fn validate_retired_entry(
    r: &RetiredSim,
    seen_ids: &BTreeSet<String>,
    published: &BTreeSet<String>,
) -> Result<(), String> {
    require_non_empty(&r.id, "retired.id", "retired")?;
    require_non_empty(&r.retired_at, "retired.retired_at", &r.id)?;
    require_non_empty(&r.reason, "retired.reason", &r.id)?;
    if seen_ids.contains(&r.id) {
        return Err(format!(
            "retired[] names '{}', which is still a live simulation",
            r.id
        ));
    }
    if !published.contains(&r.id) {
        return Err(format!(
            "retired[] names '{}', which is not in published-ids",
            r.id
        ));
    }
    if let Some(rep) = &r.replacement_id {
        if !seen_ids.contains(rep) {
            return Err(format!(
                "retired '{}' names replacement_id '{rep}', which is not a live simulation",
                r.id
            ));
        }
    }
    Ok(())
}

/// No silent drop, in both directions: every published id is live or retired, and every live id
/// is recorded in the published-ids ledger.
fn validate_ledger(
    retired: &[RetiredSim],
    seen_ids: &BTreeSet<String>,
    published: &BTreeSet<String>,
) -> Result<(), String> {
    let mut retired_ids = BTreeSet::new();
    for r in retired {
        validate_retired_entry(r, seen_ids, published)?;
        if !retired_ids.insert(r.id.clone()) {
            return Err(format!("duplicate retired simulation id '{}'", r.id));
        }
    }
    for id in published {
        if !seen_ids.contains(id) && !retired_ids.contains(id) {
            return Err(format!(
                "published simulation '{id}' is in neither simulations[] nor retired[] (silent drop)"
            ));
        }
    }
    for id in seen_ids {
        if !published.contains(id) {
            return Err(format!(
                "simulation '{id}' is live but missing from published-ids"
            ));
        }
    }
    Ok(())
}

/// Enforce all Track F `sim-index-v1` schema, taxonomy, narration, fingerprint, stamp and
/// no-silent-drop refusal rules against the committed `published` ledger.
pub fn validate_sim_index(
    index: &SimIndexV1,
    expected_sim_ids: &BTreeSet<String>,
    published: &BTreeSet<String>,
) -> Result<(), String> {
    if index.schema_version != SIM_INDEX_SCHEMA_VERSION {
        return Err(format!(
            "sim-index schema_version '{}' != '{SIM_INDEX_SCHEMA_VERSION}'",
            index.schema_version
        ));
    }
    BuildStamp::new(&index.site_commit, &index.generated_at)
        .map_err(|e| format!("sim-index {e}"))?;
    if index.simulations.is_empty() {
        return Err("sim-index simulations[] is empty".into());
    }
    let mut seen_ids = BTreeSet::new();
    for sim in &index.simulations {
        validate_sim_entry(sim, &mut seen_ids)?;
    }
    let digest = compute_content_digest(&index.simulations);
    if index.content_digest != digest {
        return Err(format!(
            "sim-index content_digest '{}' != recomputed '{digest}'",
            index.content_digest
        ));
    }
    for expected in expected_sim_ids {
        if !seen_ids.contains(expected) {
            return Err(format!(
                "route-manifest simulation '{expected}' is missing from sim-index"
            ));
        }
    }
    validate_ledger(&index.retired, &seen_ids, published)
}

#[cfg(test)]
mod tests;
