//! Content model and TOML loader for interactive.paiml.com.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const MODEL_FAMILIES: &[(&str, &str)] = &[
    ("linear", "Linear & Generalized Models"),
    ("trees", "Trees & Ensembles"),
    ("clustering", "Clustering & Manifold"),
    ("neural", "Neural & Transformer"),
    ("timeseries", "Time Series & Signal"),
    ("bayesian", "Probabilistic & Bayesian"),
    ("nlp", "NLP & Shell ML"),
];

pub const SIM_DOMAINS: &[(&str, &str)] = &[
    ("orbital", "Orbital & Astrodynamics"),
    ("queueing", "Queueing & Operations Research"),
    ("optimization", "Combinatorial Optimization"),
    ("montecarlo", "Monte Carlo & Quantitative Finance"),
    ("dynamical", "Dynamical Systems & Physics"),
    ("labs", "Sovereign Stack Interactive Labs"),
    ("energy", "Energy & Power Systems"),
    ("bio", "Bioinformatics & Drug Discovery"),
    ("aero", "Aerospace, Swarms & Fluid Dynamics"),
];

pub const SOLUTION_TOOLS: &[(&str, &str, &str)] = &[
    (
        "bashrs",
        "bashrs",
        "bashrs — POSIX Shell Transpiler & Linter",
    ),
    ("pmat", "pmat", "pmat — Popperian Quality & Complexity"),
    (
        "pv",
        "aprender-contracts",
        "pv (aprender-contracts) — Provable Contracts & SHACL",
    ),
    ("depyler", "depyler", "depyler — Python-to-Rust Transpiler"),
    (
        "xpile",
        "xpile",
        "xpile — Multi-Language Verified Lift to Rust",
    ),
    (
        "forjar",
        "forjar",
        "forjar — Declarative Sovereign Stack Fabric",
    ),
];

pub const CHEATSHEET_CATEGORIES: &[(&str, &str)] = &[
    ("claude-code", "Claude Code Workflows"),
    ("dbc", "Design by Contract (DbC)"),
    ("sovereign-stack", "Sovereign AI Stack"),
];

pub const GAME_CATEGORIES: &[(&str, &str)] = &[
    ("games2d", "Classic 2D Arcade Games"),
    ("classic3d", "Three-Dimensional WebGL2 Vector Classics"),
    ("dracula3d", "First-Person 3D Arcade Games"),
];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    pub bg_ground: String,
    pub bg_surface: String,
    pub bg_elev: String,
    pub border_subtle: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub accent: String,
    pub accent_ink: String,
    pub green: String,
    pub blue: String,
    pub coral: String,
}

impl Tokens {
    /// Return all 12 allowed hex palette values in lowercase.
    pub fn palette(&self) -> Vec<String> {
        vec![
            self.bg_ground.to_ascii_lowercase(),
            self.bg_surface.to_ascii_lowercase(),
            self.bg_elev.to_ascii_lowercase(),
            self.border_subtle.to_ascii_lowercase(),
            self.text_primary.to_ascii_lowercase(),
            self.text_secondary.to_ascii_lowercase(),
            self.text_muted.to_ascii_lowercase(),
            self.accent.to_ascii_lowercase(),
            self.accent_ink.to_ascii_lowercase(),
            self.green.to_ascii_lowercase(),
            self.blue.to_ascii_lowercase(),
            self.coral.to_ascii_lowercase(),
        ]
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectEntry {
    pub slug: String,
    pub name: String,
    pub tagline: String,
    pub url: String,
    pub summary: String,
    pub badge: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteMeta {
    pub origin: String,
    pub site_name: String,
    pub title: String,
    pub description: String,
    pub hero_eyebrow: String,
    pub hero_heading: String,
    pub hero_lede: String,
    pub models_intro: String,
    pub sims_intro: String,
    pub crosslink_courses_url: String,
    pub crosslink_courses_label: String,
    pub crosslink_sims_url: String,
    pub crosslink_sims_label: String,
    pub github_org_url: String,
    pub project: Vec<ProjectEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelEntry {
    pub slug: String,
    pub model_id: String,
    pub title: String,
    pub family: String,
    pub format: String,
    pub params: String,
    pub featured: bool,
    pub summary: String,
    pub cli_run: String,
    pub contract: String,
    pub equation_label: String,
    pub equation_mathml: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelsFile {
    model: Vec<ModelEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationEntry {
    pub slug: String,
    pub experiment_id: String,
    pub title: String,
    pub domain: String,
    pub bundle: String,
    pub preset: String,
    pub seed: u64,
    pub featured: bool,
    pub summary: String,
    pub emc_ref: String,
    pub contract: String,
    pub falsification: String,
    pub equation_label: String,
    pub equation_mathml: String,
    #[serde(default)]
    pub apr_blob: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SimulationsFile {
    simulation: Vec<SimulationEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolutionEntry {
    pub slug: String,
    pub solution_id: String,
    pub tool: String,
    pub title: String,
    pub summary: String,
    pub featured: bool,
    pub before_code: String,
    pub benchmark_delta: String,
    pub source_code: String,
    pub contract_yaml: String,
    pub command: String,
    pub result_output: String,
    pub receipt_version: String,
    pub repo_url: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SolutionsFile {
    solution: Vec<SolutionEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheatSheetRow {
    pub cmd: String,
    pub desc: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheatSheetPanel {
    pub heading: String,
    pub badge: String,
    pub rows: Vec<CheatSheetRow>,
    #[serde(default)]
    pub snippet: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheatSheetEntry {
    pub slug: String,
    pub sheet_id: String,
    pub title: String,
    pub category: String,
    pub summary: String,
    pub featured: bool,
    pub sheet_url: String,
    pub contract_toml: String,
    pub verified_code: String,
    pub command: String,
    pub result_output: String,
    pub receipt_version: String,
    pub panels: Vec<CheatSheetPanel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheatSheetsFile {
    cheatsheet: Vec<CheatSheetEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptLockEntry {
    pub slug: String,
    pub kind: String,
    pub tool: String,
    pub tool_version: String,
    pub exit_code: i32,
    pub content_sha256: String,
    pub cli_output_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiptsLockFile {
    #[allow(dead_code)]
    schema_version: String,
    receipt: Vec<ReceiptLockEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MathEntry {
    pub slug: String,
    pub math_id: String,
    pub title: String,
    pub citation: String,
    pub upstream_url: String,
    pub bundle: String,
    pub preset: String,
    pub seed: u64,
    pub featured: bool,
    pub summary: String,
    pub equation_label: String,
    pub equation_mathml: String,
    pub proof_tree: Vec<String>,
    pub proof_excerpt: String,
    pub contract: String,
    pub contract_yaml: String,
    pub invariant_code: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameControl {
    pub key: String,
    pub action: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameEntry {
    pub slug: String,
    pub game_id: String,
    pub title: String,
    #[serde(default)]
    pub era: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub emc_ref: String,
    pub bundle: String,
    pub preset: String,
    pub seed: u64,
    pub featured: bool,
    pub summary: String,
    pub course_url: String,
    pub course_label: String,
    pub contract: String,
    pub falsification: String,
    pub equation_label: String,
    pub equation_mathml: String,
    #[serde(default)]
    pub apr_blob: Option<String>,
    pub controls: Vec<GameControl>,
}

impl GameEntry {
    pub fn is_3d(&self) -> bool {
        self.bundle == "games3d" || self.bundle.starts_with("arcade3d")
    }

    pub fn category_key(&self) -> &str {
        if self.is_3d() {
            "classic3d"
        } else {
            &self.category
        }
    }

    pub fn era_label(&self) -> &str {
        if self.era.is_empty() {
            "Classic 2D Vector"
        } else {
            &self.era
        }
    }

    pub fn genre_label(&self) -> &str {
        if self.genre.is_empty() {
            &self.category
        } else {
            &self.genre
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GamesFile {
    game: Vec<GameEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MathFile {
    math: Vec<MathEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameStudioEntry {
    pub studio_id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub equation_label: String,
    pub equation_mathml: String,
    pub contract: String,
    pub contract_yaml: String,
    pub seed: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BacklogItem {
    pub hour: String,
    pub kind: String,
    pub pack: String,
    pub slug: String,
    pub title: String,
    pub renderer: String,
    pub contract: String,
    pub live_edit_recovery: String,
    pub apr_blob: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParetoBacklog {
    pub schema_version: String,
    pub wave: String,
    pub item: Vec<BacklogItem>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalEntry {
    pub slug: String,
    pub title: String,
    pub tool: String,
    pub command: String,
    pub exit_code: i32,
    pub sha256: String,
    pub output: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapsLensEntry {
    pub id: u8,
    pub slug: String,
    pub agency: String,
    pub dataset_id: String,
    pub raw_url: String,
    pub retrieved_at: String,
    pub license_spdx: String,
    pub cpi_base_year: u16,
    pub spatial_resolution: String,
    pub aggregation_mode: String,
    pub scale: String,
    pub palette: String,
    pub source_table_sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapsDatasetLock {
    pub schema_version: u32,
    pub atlas_route: String,
    pub series_mode: String,
    pub projection: String,
    pub alaska_inset_linear_scale: f64,
    pub alaska_inset_area_scale: f64,
    pub jurisdiction_count: u32,
    pub year_range: [u16; 2],
    pub cpi_base_year: u16,
    pub fips_crosswalk_vintage: String,
    pub source_table_path: String,
    pub source_table_sha256: String,
    pub wasm_sha256: String,
    pub bundle_sha256: String,
    pub lens: Vec<MapsLensEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinanceCitation {
    pub label: String,
    pub url: String,
    pub license: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinanceEntry {
    pub slug: String,
    pub finance_id: String,
    pub preset: String,
    pub bundle: String,
    pub seed: u64,
    pub featured: bool,
    pub title: String,
    pub summary: String,
    pub equation_label: String,
    pub equation_mathml: String,
    pub default_spec: String,
    pub contract: String,
    pub falsification: String,
    pub vintage_date: String,
    pub license_spdx: String,
    pub dataset_sha256: String,
    pub disclaimer: String,
    pub citations: Vec<FinanceCitation>,
}

impl FinanceEntry {
    /// The data's vintage as shown to readers. A page with made-up inputs (CC0) has no data to
    /// date, so its authoring date isn't shown as one.
    pub fn vintage_label(&self) -> &str {
        if self.license_spdx == "CC0-1.0" {
            "None (illustrative values)"
        } else {
            &self.vintage_date
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TerminalsFile {
    terminal: Vec<TerminalEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinanceFile {
    finance: Vec<FinanceEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotebookCitation {
    pub label: String,
    pub url: String,
    pub license: String,
}

/// One parameter control a notebook row carries (`[[notebook.param_control]]`).
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum NotebookParamControl {
    Range {
        key: String,
        label: String,
        min: String,
        max: String,
        step: String,
        val: String,
    },
    Select {
        key: String,
        label: String,
        options: Vec<(String, String)>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotebookEntry {
    #[serde(default)]
    pub param_control: Vec<NotebookParamControl>,
    pub slug: String,
    pub notebook_id: String,
    pub domain: String,
    pub preset: String,
    pub bundle: String,
    pub seed: u64,
    pub featured: bool,
    pub title: String,
    pub summary: String,
    pub equation_label: String,
    pub equation_mathml: String,
    pub default_spec: String,
    pub contract: String,
    pub falsification: String,
    pub reference_vector: String,
    pub vintage_date: String,
    pub license_spdx: String,
    pub dataset_id: String,
    pub dataset_sha256: String,
    pub sibling_route: String,
    pub sibling_label: String,
    pub prose_cells: Vec<String>,
    pub citations: Vec<NotebookCitation>,
}

/// HTML valid floating-point number: optional "-", digits, optional "." digits, optional exponent.
fn is_html_float(s: &str) -> bool {
    let t = s.strip_prefix('-').unwrap_or(s);
    let (num, exp) = t
        .split_once(['e', 'E'])
        .map_or((t, None), |(n, e)| (n, Some(e)));
    let (int, frac) = num
        .split_once('.')
        .map_or((num, None), |(i, f)| (i, Some(f)));
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit());
    (digits(int) || (int.is_empty() && frac.is_some()))
        && frac.is_none_or(digits)
        && exp.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)))
}

/// Range bounds, step and val must be HTML floats that parse finite, step > 0, min <= max, val in range.
fn check_range(
    slug: &str,
    key: &str,
    min: &str,
    max: &str,
    step: &str,
    val: &str,
) -> Result<(), String> {
    let bound = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && is_html_float(s))
            .ok_or_else(|| format!("{slug}: control '{key}' bound '{s}' is not a finite number"))
    };
    let (lo, hi, v) = (bound(min)?, bound(max)?, bound(val)?);
    if bound(step)? <= 0.0 {
        return Err(format!("{slug}: control '{key}' step {step} must be > 0"));
    }
    if lo > hi {
        return Err(format!("{slug}: control '{key}' has min {min} > max {max}"));
    }
    if v < lo || v > hi {
        return Err(format!(
            "{slug}: control '{key}' has val {val} outside [{min}, {max}]"
        ));
    }
    Ok(())
}

/// Reject parameter controls that would emit duplicate or empty input ids, or a bad range.
pub fn validate_param_controls(n: &NotebookEntry) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for (i, c) in n.param_control.iter().enumerate() {
        let key = match c {
            NotebookParamControl::Range {
                key,
                min,
                max,
                step,
                val,
                ..
            } => {
                check_range(&n.slug, key, min, max, step, val)?;
                key
            }
            NotebookParamControl::Select { key, .. } => key,
        };
        if key.is_empty() {
            return Err(format!(
                "{}: parameter control #{i} has an empty key",
                n.slug
            ));
        }
        if !keys.insert(key.as_str()) {
            return Err(format!("{}: duplicate parameter key '{key}'", n.slug));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotebooksFile {
    notebook: Vec<NotebookEntry>,
}

/// Standalone singleton product routes included in `sitemap.xml`
/// (`/games/studio/` and `/maps/us-economic-atlas/`).
pub const SINGLETON_PRODUCT_COUNT: usize = 2;

#[derive(Clone, Debug)]
pub struct Content {
    pub tokens: Tokens,
    pub site: SiteMeta,
    pub models: Vec<ModelEntry>,
    pub simulations: Vec<SimulationEntry>,
    pub solutions: Vec<SolutionEntry>,
    pub cheatsheets: Vec<CheatSheetEntry>,
    pub math: Vec<MathEntry>,
    pub games: Vec<GameEntry>,
    pub terminals: Vec<TerminalEntry>,
    pub finance: Vec<FinanceEntry>,
    pub notebooks: Vec<NotebookEntry>,
    pub game_studio: GameStudioEntry,
    pub maps_atlas: MapsDatasetLock,
    pub receipts: BTreeMap<String, ReceiptLockEntry>,
}

impl Content {
    /// Exact count of canonical product URLs emitted into `sitemap.xml`
    /// (all catalog collections plus `/games/studio/` and `/maps/us-economic-atlas/`).
    pub fn product_count(&self) -> usize {
        self.models.len()
            + self.simulations.len()
            + self.solutions.len()
            + self.cheatsheets.len()
            + self.math.len()
            + self.games.len()
            + self.terminals.len()
            + self.finance.len()
            + self.notebooks.len()
            + SINGLETON_PRODUCT_COUNT
    }
}

fn fmt_err<T, E: std::fmt::Display>(path: &Path, res: Result<T, E>) -> Result<T, String> {
    res.map_err(|e| format!("{}: {e}", path.display()))
}

fn read_toml<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let text = fmt_err(path, fs::read_to_string(path))?;
    fmt_err(path, toml::from_str(&text))
}

fn validate_slug(slug: &str, ctx: &str) -> Result<(), String> {
    let ok = !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !ok {
        return Err(format!("{ctx}: invalid slug '{slug}'"));
    }
    Ok(())
}

fn is_valid_pack_slug(pack: &str) -> bool {
    !pack.is_empty()
        && pack.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && pack
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub fn is_finance_pack(bundle: &str) -> bool {
    bundle.starts_with("finance-pack-") && is_valid_pack_slug(bundle)
}

pub fn is_notebook_pack(bundle: &str) -> bool {
    bundle.starts_with("nb-pack-") && is_valid_pack_slug(bundle)
}

fn is_valid_sim_bundle(bundle: &str) -> bool {
    matches!(
        bundle,
        "sim"
            | "demos"
            | "agents"
            | "cloud"
            | "energy"
            | "bio"
            | "aero"
            | "tierb"
            | "chaos"
            | "quant"
            | "opt"
            | "labs"
            | "webos"
            | "k8s"
            | "mlops"
    ) || ((bundle.starts_with("sim-pack-") || bundle.starts_with("sim3d-pack-"))
        && is_valid_pack_slug(bundle))
        || is_finance_pack(bundle)
}

fn is_valid_math_bundle(bundle: &str) -> bool {
    matches!(bundle, "math" | "math2")
        || (bundle.starts_with("math-pack-") && is_valid_pack_slug(bundle))
}

fn is_valid_game_bundle(bundle: &str) -> bool {
    matches!(bundle, "games2d" | "games3d" | "dracula3d")
        || ((bundle.starts_with("arcade-pack-") || bundle.starts_with("arcade3d-pack-"))
            && is_valid_pack_slug(bundle))
}

fn validate_mathml(mathml: &str, ctx: &str) -> Result<(), String> {
    let trimmed = mathml.trim();
    let lower = trimmed.to_ascii_lowercase();
    let wrapped = lower.starts_with("<math") && lower.ends_with("</math>");
    let forbidden = ["<script", "<iframe", "<style"]
        .iter()
        .any(|tag| lower.contains(tag));
    if !wrapped || forbidden {
        return Err(format!("{ctx}: invalid equation_mathml"));
    }
    Ok(())
}

fn validate_models(models: &[ModelEntry]) -> Result<(), String> {
    if models.len() < 55 {
        return Err(format!(
            "models catalog has {} entries, need >= 55",
            models.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for m in models {
        validate_slug(&m.slug, &m.model_id)?;
        validate_mathml(&m.equation_mathml, &m.model_id)?;
        if !slugs.insert(&m.slug) || !ids.insert(&m.model_id) {
            return Err(format!("duplicate model slug or id: {}", m.slug));
        }
        if !MODEL_FAMILIES.iter().any(|(k, _)| *k == m.family) {
            return Err(format!("{}: unknown model family '{}'", m.slug, m.family));
        }
    }
    Ok(())
}

fn validate_one_simulation(s: &SimulationEntry) -> Result<(), String> {
    validate_slug(&s.slug, &s.experiment_id)?;
    validate_mathml(&s.equation_mathml, &s.experiment_id)?;
    if !SIM_DOMAINS.iter().any(|(k, _)| *k == s.domain) {
        return Err(format!("{}: unknown sim domain '{}'", s.slug, s.domain));
    }
    if !is_valid_sim_bundle(&s.bundle) {
        return Err(format!("{}: invalid bundle '{}'", s.slug, s.bundle));
    }
    if s.seed == 0 {
        return Err(format!("{}: seed must be > 0", s.slug));
    }
    validate_apr_blob(s.apr_blob.as_deref(), &s.slug)
}

fn validate_simulations(sims: &[SimulationEntry]) -> Result<(), String> {
    if sims.len() < 68 {
        return Err(format!(
            "simulations catalog has {} entries, need >= 68",
            sims.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for s in sims {
        validate_one_simulation(s)?;
        if !slugs.insert(&s.slug) || !ids.insert(&s.experiment_id) {
            return Err(format!("duplicate simulation slug or id: {}", s.slug));
        }
    }
    Ok(())
}

fn validate_one_solution(s: &SolutionEntry) -> Result<(), String> {
    validate_slug(&s.slug, &s.solution_id)?;
    if !SOLUTION_TOOLS.iter().any(|(_, tool, _)| *tool == s.tool) {
        return Err(format!("{}: unknown solution tool '{}'", s.slug, s.tool));
    }
    if s.source_code.trim().is_empty()
        || s.contract_yaml.trim().is_empty()
        || s.before_code.trim().is_empty()
        || s.benchmark_delta.trim().is_empty()
    {
        return Err(format!("{}: empty required solution field", s.slug));
    }
    Ok(())
}

fn validate_solutions(sols: &[SolutionEntry]) -> Result<(), String> {
    if sols.len() < 24 {
        return Err(format!(
            "solutions catalog has {} entries, need >= 24",
            sols.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for s in sols {
        validate_one_solution(s)?;
        if !slugs.insert(&s.slug) || !ids.insert(&s.solution_id) {
            return Err(format!("duplicate solution slug or id: {}", s.slug));
        }
    }
    Ok(())
}

fn panel_fields_valid(p: &CheatSheetPanel) -> bool {
    !p.heading.trim().is_empty()
        && !p.badge.trim().is_empty()
        && !p.rows.is_empty()
        && p.rows
            .iter()
            .all(|r| !r.cmd.trim().is_empty() && !r.desc.trim().is_empty())
}

fn validate_cheatsheet_panels(slug: &str, panels: &[CheatSheetPanel]) -> Result<(), String> {
    if panels.len() < 4 {
        return Err(format!(
            "{slug}: cheatsheet has {} panels, need >= 4",
            panels.len()
        ));
    }
    let total_rows: usize = panels.iter().map(|p| p.rows.len()).sum();
    if total_rows < 12 {
        return Err(format!(
            "{slug}: cheatsheet has {total_rows} rows, need >= 12"
        ));
    }
    if !panels.iter().all(panel_fields_valid) {
        return Err(format!("{slug}: empty cheatsheet panel or row field"));
    }
    Ok(())
}

fn validate_one_cheatsheet(s: &CheatSheetEntry) -> Result<(), String> {
    validate_slug(&s.slug, &s.sheet_id)?;
    if !CHEATSHEET_CATEGORIES.iter().any(|(k, _)| *k == s.category) {
        return Err(format!("{}: unknown category '{}'", s.slug, s.category));
    }
    let non_empty = [
        &s.title,
        &s.summary,
        &s.command,
        &s.result_output,
        &s.receipt_version,
        &s.contract_toml,
        &s.verified_code,
    ]
    .iter()
    .all(|v| !v.trim().is_empty());
    if !non_empty {
        return Err(format!("{}: empty required cheatsheet field", s.slug));
    }
    if toml::from_str::<toml::Value>(&s.contract_toml).is_err() {
        return Err(format!("{}: contract_toml is not valid TOML", s.slug));
    }
    if !s
        .sheet_url
        .starts_with("https://github.com/paiml/cheatsheets/")
    {
        return Err(format!("{}: invalid sheet_url '{}'", s.slug, s.sheet_url));
    }
    validate_cheatsheet_panels(&s.slug, &s.panels)
}

fn validate_cheatsheets(sheets: &[CheatSheetEntry]) -> Result<(), String> {
    if sheets.len() < 10 {
        return Err(format!(
            "cheatsheets catalog has {} entries, need >= 10",
            sheets.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for s in sheets {
        validate_one_cheatsheet(s)?;
        if !slugs.insert(&s.slug) || !ids.insert(&s.sheet_id) {
            return Err(format!("duplicate cheatsheet slug or id: {}", s.slug));
        }
    }
    Ok(())
}

fn validate_receipts(
    receipts: &[ReceiptLockEntry],
    expected_count: usize,
) -> Result<BTreeMap<String, ReceiptLockEntry>, String> {
    let mut map = BTreeMap::new();
    for r in receipts {
        if map.insert(r.slug.clone(), r.clone()).is_some() {
            return Err(format!("receipts.lock.toml: duplicate slug '{}'", r.slug));
        }
    }
    if map.len() != expected_count {
        return Err(format!(
            "receipts.lock.toml: expected {expected_count} receipts, found {}",
            map.len()
        ));
    }
    Ok(map)
}

fn validate_one_math(m: &MathEntry) -> Result<(), String> {
    validate_slug(&m.slug, &m.math_id)?;
    validate_mathml(&m.equation_mathml, &m.math_id)?;
    let valid_bundle = is_valid_math_bundle(&m.bundle);
    let valid_tree = !m.proof_tree.is_empty() && m.proof_tree.iter().all(|s| !s.trim().is_empty());
    let valid_fields = !m.upstream_url.trim().is_empty()
        && !m.proof_excerpt.trim().is_empty()
        && !m.contract_yaml.trim().is_empty()
        && !m.invariant_code.trim().is_empty();
    if !valid_bundle || m.seed == 0 || !valid_tree || !valid_fields {
        return Err(format!("{}: invalid math entry metadata", m.slug));
    }
    Ok(())
}

fn validate_math(entries: &[MathEntry]) -> Result<(), String> {
    if entries.len() < 6 {
        return Err(format!(
            "math catalog has {} entries, need >= 6",
            entries.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for m in entries {
        validate_one_math(m)?;
        if !slugs.insert(&m.slug) || !ids.insert(&m.math_id) {
            return Err(format!("duplicate math slug or id: {}", m.slug));
        }
    }
    Ok(())
}

fn valid_game_category(g: &GameEntry) -> bool {
    if g.is_3d() {
        !g.era.trim().is_empty() && !g.genre.trim().is_empty()
    } else {
        GAME_CATEGORIES.iter().any(|(c, _)| *c == g.category) && !g.emc_ref.trim().is_empty()
    }
}

fn valid_game_text(g: &GameEntry) -> bool {
    !g.preset.trim().is_empty()
        && !g.summary.trim().is_empty()
        && !g.contract.trim().is_empty()
        && !g.falsification.trim().is_empty()
        && !g.course_label.trim().is_empty()
        && g.course_url.starts_with("https://noahgift.com/courses/")
}

fn validate_game_fields(g: &GameEntry) -> bool {
    let valid_controls = !g.controls.is_empty()
        && g.controls
            .iter()
            .all(|c| !c.key.trim().is_empty() && !c.action.trim().is_empty());
    valid_game_category(g)
        && is_valid_game_bundle(&g.bundle)
        && g.seed != 0
        && valid_controls
        && valid_game_text(g)
}

fn validate_apr_blob(apr_blob: Option<&str>, slug: &str) -> Result<(), String> {
    if let Some(blob) = apr_blob {
        let ok = blob.len() > 4
            && !blob.contains('/')
            && !blob.contains('\\')
            && !blob.contains("..")
            && blob.ends_with(".apr");
        if !ok {
            return Err(format!("{slug}: invalid apr_blob '{blob}'"));
        }
    }
    Ok(())
}

fn validate_one_game(g: &GameEntry) -> Result<(), String> {
    validate_slug(&g.slug, &g.game_id)?;
    validate_mathml(&g.equation_mathml, &g.game_id)?;
    if !validate_game_fields(g) {
        return Err(format!("{}: invalid game entry metadata", g.slug));
    }
    validate_apr_blob(g.apr_blob.as_deref(), &g.slug)
}

fn validate_games(entries: &[GameEntry]) -> Result<(), String> {
    if entries.len() < 11 {
        return Err(format!(
            "games catalog has {} entries, need >= 11",
            entries.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for g in entries {
        validate_one_game(g)?;
        if !slugs.insert(&g.slug) || !ids.insert(&g.game_id) {
            return Err(format!("duplicate game slug or id: {}", g.slug));
        }
    }
    Ok(())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn finance_citations_valid(cites: &[FinanceCitation]) -> bool {
    !cites.is_empty()
        && cites.iter().all(|c| {
            !c.label.trim().is_empty()
                && !c.license.trim().is_empty()
                && (c.url.is_empty() || c.url.starts_with("https://"))
        })
}

fn finance_fields_nonempty(f: &FinanceEntry) -> bool {
    [
        &f.preset,
        &f.title,
        &f.summary,
        &f.default_spec,
        &f.contract,
        &f.falsification,
        &f.vintage_date,
        &f.license_spdx,
        &f.disclaimer,
    ]
    .iter()
    .all(|s| !s.trim().is_empty())
}

fn validate_one_finance(f: &FinanceEntry) -> Result<(), String> {
    validate_slug(&f.slug, &f.finance_id)?;
    validate_mathml(&f.equation_mathml, &f.finance_id)?;
    let meta_ok = is_finance_pack(&f.bundle)
        && f.seed != 0
        && is_valid_sha256_hex(&f.dataset_sha256)
        && finance_citations_valid(&f.citations)
        && finance_fields_nonempty(f);
    if !meta_ok {
        return Err(format!("{}: invalid finance entry metadata", f.slug));
    }
    Ok(())
}

fn validate_finance(entries: &[FinanceEntry]) -> Result<(), String> {
    if entries.len() < 4 {
        return Err(format!(
            "finance catalog has {} entries, need >= 4",
            entries.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for f in entries {
        validate_one_finance(f)?;
        if !slugs.insert(&f.slug) || !ids.insert(&f.finance_id) {
            return Err(format!("duplicate finance slug or id: {}", f.slug));
        }
    }
    Ok(())
}

fn load_finance_dir(dir: &Path) -> Result<Vec<FinanceEntry>, String> {
    let mut paths: Vec<_> = fmt_err(dir, fs::read_dir(dir))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".toml") && !n.ends_with(".lock.toml"))
        })
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let file: FinanceFile = read_toml(&p)?;
        out.extend(file.finance);
    }
    validate_finance(&out)?;
    Ok(out)
}

fn notebook_citations_valid(cites: &[NotebookCitation]) -> bool {
    !cites.is_empty()
        && cites.iter().all(|c| {
            !c.label.trim().is_empty()
                && !c.license.trim().is_empty()
                && (c.url.is_empty() || c.url.starts_with("https://"))
        })
}

fn notebook_fields_nonempty(n: &NotebookEntry) -> bool {
    [
        &n.domain,
        &n.preset,
        &n.title,
        &n.summary,
        &n.default_spec,
        &n.contract,
        &n.falsification,
        &n.reference_vector,
        &n.vintage_date,
        &n.license_spdx,
        &n.dataset_id,
        &n.sibling_label,
    ]
    .iter()
    .all(|s| !s.trim().is_empty())
}

fn notebook_meta_ok(n: &NotebookEntry) -> bool {
    let sibling_ok =
        n.sibling_route.starts_with("/models/") || n.sibling_route.starts_with("/simulations/");
    let prose_ok = n.prose_cells.len() >= 3 && n.prose_cells.iter().all(|p| !p.trim().is_empty());
    [
        is_notebook_pack(&n.bundle),
        n.seed != 0,
        is_valid_sha256_hex(&n.dataset_sha256),
        notebook_citations_valid(&n.citations),
        notebook_fields_nonempty(n),
        sibling_ok,
        prose_ok,
    ]
    .into_iter()
    .all(|ok| ok)
}

fn validate_one_notebook(n: &NotebookEntry) -> Result<(), String> {
    validate_slug(&n.slug, &n.notebook_id)?;
    validate_mathml(&n.equation_mathml, &n.notebook_id)?;
    if !notebook_meta_ok(n) {
        return Err(format!("{}: invalid notebook entry metadata", n.slug));
    }
    Ok(())
}

fn validate_notebooks(entries: &[NotebookEntry]) -> Result<(), String> {
    if entries.len() < 2 {
        return Err(format!(
            "notebooks catalog has {} entries, need >= 2",
            entries.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for n in entries {
        validate_one_notebook(n)?;
        if !slugs.insert(&n.slug) || !ids.insert(&n.notebook_id) {
            return Err(format!("duplicate notebook slug or id: {}", n.slug));
        }
    }
    Ok(())
}

/// One dataset lock per notebook pack: `notebooks/locks/<pack>.lock.toml`.
#[derive(Deserialize)]
struct DatasetLockFile {
    #[serde(default)]
    datasets: Vec<DatasetLockId>,
    /// Every top-level key besides `datasets`, `schema_version` and `vintage_date`
    /// is refused, so a typo'd table cannot be dropped silently.
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
}

#[derive(Deserialize)]
struct DatasetLockId {
    id: String,
}

/// Dataset id -> the lock file that lists it, read from every `*.lock.toml` in `dir` in name order.
/// An id listed twice is refused, and the error names both files (or the one file).
/// A file name that is not UTF-8 is refused by path, not skipped.
pub fn load_dataset_locks(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut paths: Vec<(String, PathBuf)> = Vec::new();
    for entry in fmt_err(dir, fs::read_dir(dir))?.filter_map(Result::ok) {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(format!(
                "{}: dataset lock file name is not valid UTF-8",
                entry.path().to_string_lossy()
            ));
        };
        if name.ends_with(".lock.toml") {
            paths.push((name.to_string(), entry.path()));
        }
    }
    paths.sort();
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for (name, p) in paths {
        let file: DatasetLockFile = read_toml(&p)?;
        if let Some(key) = file
            .other
            .keys()
            .find(|k| !matches!(k.as_str(), "schema_version" | "vintage_date"))
        {
            return Err(format!("{name}: unknown top-level key '{key}'"));
        }
        for d in file.datasets {
            if let Some(first) = owner.get(&d.id) {
                return Err(if *first == name {
                    format!("dataset id '{}' is repeated within {name}", d.id)
                } else {
                    format!("duplicate dataset id '{}' in {first} and {name}", d.id)
                });
            }
            owner.insert(d.id, name.clone());
        }
    }
    Ok(owner)
}

pub fn load_notebooks_dir(dir: &Path) -> Result<Vec<NotebookEntry>, String> {
    let mut paths: Vec<_> = fmt_err(dir, fs::read_dir(dir))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".toml") && !n.ends_with(".lock.toml"))
        })
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let file: NotebooksFile = read_toml(&p)?;
        out.extend(file.notebook);
    }
    for n in &out {
        validate_param_controls(n)?;
    }
    validate_notebooks(&out)?;
    Ok(out)
}

fn validate_game_studio(g: &GameStudioEntry) -> Result<(), String> {
    validate_slug(&g.slug, &g.studio_id)?;
    validate_mathml(&g.equation_mathml, &g.studio_id)?;
    if g.title.trim().is_empty()
        || g.summary.trim().is_empty()
        || g.contract.trim().is_empty()
        || g.contract_yaml.trim().is_empty()
        || g.seed == 0
    {
        return Err(format!("{}: invalid game studio entry metadata", g.slug));
    }
    Ok(())
}

fn is_lower_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn validate_one_terminal(t: &TerminalEntry) -> Result<(), String> {
    validate_slug(&t.slug, &t.tool)?;
    let fields = [&t.title, &t.tool, &t.command, &t.output];
    if fields.iter().any(|v| v.trim().is_empty()) || !is_lower_hex64(&t.sha256) {
        return Err(format!("{}: invalid terminal entry metadata", t.slug));
    }
    if fields
        .iter()
        .any(|v| v.to_ascii_lowercase().contains("proven"))
    {
        return Err(format!("{}: forbidden substring 'proven'", t.slug));
    }
    Ok(())
}

fn validate_maps_atlas(m: &MapsDatasetLock) -> Result<(), String> {
    if m.atlas_route.trim().is_empty() || m.lens.len() != 8 {
        return Err("maps-datasets.lock.toml: invalid atlas metadata or lens count".into());
    }
    Ok(())
}

fn validate_terminals(entries: &[TerminalEntry]) -> Result<(), String> {
    if entries.len() < 5 {
        return Err(format!(
            "terminals catalog has {} entries, need >= 5",
            entries.len()
        ));
    }
    let mut slugs = BTreeSet::new();
    for t in entries {
        validate_one_terminal(t)?;
        if !slugs.insert(&t.slug) {
            return Err(format!("duplicate terminal slug: {}", t.slug));
        }
    }
    Ok(())
}

fn load_terminals(content_dir: &Path) -> Result<Vec<TerminalEntry>, String> {
    let dir = content_dir.join("terminals");
    let mut paths: Vec<_> = fmt_err(&dir, fs::read_dir(&dir))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    let mut terminals = Vec::new();
    for path in paths {
        let file: TerminalsFile = read_toml(&path)?;
        terminals.extend(file.terminal);
    }
    validate_terminals(&terminals)?;
    Ok(terminals)
}
fn interpolate_site_counts(site: &mut SiteMeta, counts: &[(&str, usize)]) {
    for field in [
        &mut site.description,
        &mut site.hero_lede,
        &mut site.models_intro,
        &mut site.sims_intro,
    ] {
        for &(token, value) in counts {
            if field.contains(token) {
                *field = field.replace(token, &value.to_string());
            }
        }
    }
}

fn validate_one_backlog_item<'a>(
    entry: &'a BacklogItem,
    slugs: &mut BTreeSet<&'a str>,
) -> Result<(), String> {
    validate_slug(&entry.slug, &entry.hour)?;
    if !slugs.insert(entry.slug.as_str()) {
        return Err(format!("duplicate backlog slug '{}'", entry.slug));
    }
    let valid_pack = match entry.kind.as_str() {
        "game" => is_valid_game_bundle(&entry.pack),
        "simulation" => is_valid_sim_bundle(&entry.pack),
        other => return Err(format!("{}: invalid backlog kind '{other}'", entry.slug)),
    };
    if !valid_pack {
        return Err(format!(
            "{}: invalid backlog pack '{}'",
            entry.slug, entry.pack
        ));
    }
    if !matches!(entry.renderer.as_str(), "canvas2d" | "webgl2")
        || entry.hour.trim().is_empty()
        || entry.title.trim().is_empty()
        || entry.contract.trim().is_empty()
        || entry.live_edit_recovery.trim().is_empty()
    {
        return Err(format!("{}: invalid backlog metadata", entry.slug));
    }
    Ok(())
}

/// Validate a parsed `ParetoBacklog` for slug uniqueness, valid packs, and 12+12 balance.
pub fn validate_backlog(backlog: &ParetoBacklog) -> Result<(), String> {
    if backlog.schema_version != "1.0" || backlog.wave.trim().is_empty() {
        return Err("pareto-backlog-100.toml: invalid header".into());
    }
    let mut slugs = BTreeSet::new();
    let (mut games, mut sims) = (0usize, 0usize);
    for entry in &backlog.item {
        validate_one_backlog_item(entry, &mut slugs)?;
        if entry.kind == "game" {
            games += 1;
        } else {
            sims += 1;
        }
    }
    if games != 12 || sims != 12 {
        return Err(format!(
            "pareto-backlog-100.toml: expected 12 games and 12 simulations, got {games}+{sims}"
        ));
    }
    Ok(())
}

/// Load and validate `pareto-backlog-100.toml` from `content_dir`.
pub fn load_backlog(content_dir: &Path) -> Result<ParetoBacklog, String> {
    let backlog: ParetoBacklog = read_toml(&content_dir.join("pareto-backlog-100.toml"))?;
    validate_backlog(&backlog)?;
    Ok(backlog)
}

/// Return backlog items not yet shipped in `c.games`/`c.simulations`, while enforcing
/// zero collisions with non-game/non-sim catalogs and matching `pack == bundle` for shipped items.
pub fn unshipped_backlog<'a>(
    c: &Content,
    backlog: &'a ParetoBacklog,
) -> Result<Vec<&'a BacklogItem>, String> {
    let mut non_wave_slugs = BTreeSet::new();
    non_wave_slugs.extend(c.models.iter().map(|m| m.slug.as_str()));
    non_wave_slugs.extend(c.solutions.iter().map(|s| s.slug.as_str()));
    non_wave_slugs.extend(c.cheatsheets.iter().map(|s| s.slug.as_str()));
    non_wave_slugs.extend(c.math.iter().map(|m| m.slug.as_str()));
    non_wave_slugs.extend(c.terminals.iter().map(|t| t.slug.as_str()));
    non_wave_slugs.extend(c.finance.iter().map(|f| f.slug.as_str()));
    non_wave_slugs.extend(c.notebooks.iter().map(|n| n.slug.as_str()));
    non_wave_slugs.insert(c.game_studio.slug.as_str());

    let mut unshipped = Vec::new();
    for item in &backlog.item {
        if non_wave_slugs.contains(item.slug.as_str()) {
            return Err(format!(
                "backlog slug '{}' collides with non-wave catalog",
                item.slug
            ));
        }
        let shipped_bundle = if item.kind == "game" {
            c.games
                .iter()
                .find(|g| g.slug == item.slug)
                .map(|g| g.bundle.as_str())
        } else {
            c.simulations
                .iter()
                .find(|s| s.slug == item.slug)
                .map(|s| s.bundle.as_str())
        };
        match shipped_bundle {
            Some(bundle) if bundle != item.pack => {
                return Err(format!(
                    "shipped backlog item '{}' uses bundle '{}', expected '{}'",
                    item.slug, bundle, item.pack
                ));
            }
            Some(_) => {}
            None => unshipped.push(item),
        }
    }
    Ok(unshipped)
}

/// Return all canonical slugs across the loaded content catalog.
pub fn catalog_slugs(c: &Content) -> BTreeSet<String> {
    let mut slugs = BTreeSet::new();
    slugs.extend(c.models.iter().map(|m| m.slug.clone()));
    slugs.extend(c.simulations.iter().map(|s| s.slug.clone()));
    slugs.extend(c.solutions.iter().map(|s| s.slug.clone()));
    slugs.extend(c.cheatsheets.iter().map(|s| s.slug.clone()));
    slugs.extend(c.math.iter().map(|m| m.slug.clone()));
    slugs.extend(c.games.iter().map(|g| g.slug.clone()));
    slugs.extend(c.terminals.iter().map(|t| t.slug.clone()));
    slugs.extend(c.finance.iter().map(|f| f.slug.clone()));
    slugs.extend(c.notebooks.iter().map(|n| n.slug.clone()));
    slugs.insert(c.game_studio.slug.clone());
    slugs
}

/// Load and validate all content TOML catalogs without validating `receipts.lock.toml`.
pub fn load_catalog(content_dir: &Path) -> Result<Content, String> {
    let tokens: Tokens = read_toml(&content_dir.join("tokens.toml"))?;
    let site: SiteMeta = read_toml(&content_dir.join("site.toml"))?;
    let mut models = Vec::new();
    for (family, _) in MODEL_FAMILIES {
        let file: ModelsFile =
            read_toml(&content_dir.join("models").join(format!("{family}.toml")))?;
        models.extend(file.model);
    }
    validate_models(&models)?;
    let mut simulations = Vec::new();
    for (domain, _) in SIM_DOMAINS {
        let p = content_dir
            .join("simulations")
            .join(format!("{domain}.toml"));
        let file: SimulationsFile = read_toml(&p)?;
        simulations.extend(file.simulation);
    }
    validate_simulations(&simulations)?;
    let mut solutions = Vec::new();
    for (file_stem, _, _) in SOLUTION_TOOLS {
        let p = content_dir
            .join("solutions")
            .join(format!("{file_stem}.toml"));
        let file: SolutionsFile = read_toml(&p)?;
        solutions.extend(file.solution);
    }
    validate_solutions(&solutions)?;
    let mut cheatsheets = Vec::new();
    for (cat, _) in CHEATSHEET_CATEGORIES {
        let file: CheatSheetsFile =
            read_toml(&content_dir.join("cheatsheets").join(format!("{cat}.toml")))?;
        cheatsheets.extend(file.cheatsheet);
    }
    validate_cheatsheets(&cheatsheets)?;
    let math_file: MathFile = read_toml(&content_dir.join("math/breakthroughs.toml"))?;
    validate_math(&math_file.math)?;
    let mut games = Vec::new();
    for (cat, _) in GAME_CATEGORIES {
        let file: GamesFile = read_toml(&content_dir.join("games").join(format!("{cat}.toml")))?;
        games.extend(file.game);
    }
    validate_games(&games)?;
    let finance = load_finance_dir(&content_dir.join("finance"))?;
    let notebooks = load_notebooks_dir(&content_dir.join("notebooks"))?;
    load_dataset_locks(&content_dir.join("notebooks/locks"))?;
    let game_studio: GameStudioEntry = read_toml(&content_dir.join("games/studio.toml"))?;
    validate_game_studio(&game_studio)?;
    let terminals = load_terminals(content_dir)?;
    let maps_atlas: MapsDatasetLock = read_toml(&content_dir.join("maps/maps-datasets.lock.toml"))?;
    validate_maps_atlas(&maps_atlas)?;
    let mut content = Content {
        tokens,
        site,
        models,
        simulations,
        solutions,
        cheatsheets,
        math: math_file.math,
        games,
        terminals,
        finance,
        notebooks,
        game_studio,
        maps_atlas,
        receipts: BTreeMap::new(),
    };
    let total = content.product_count();
    interpolate_site_counts(
        &mut content.site,
        &[
            ("{total}", total),
            ("{models}", content.models.len()),
            ("{simulations}", content.simulations.len()),
            ("{solutions}", content.solutions.len()),
            ("{cheatsheets}", content.cheatsheets.len()),
            ("{math}", content.math.len()),
            ("{games}", content.games.len()),
            ("{terminals}", content.terminals.len()),
            ("{finance}", content.finance.len()),
            ("{notebooks}", content.notebooks.len()),
            ("{model_families}", MODEL_FAMILIES.len()),
            ("{sim_domains}", SIM_DOMAINS.len()),
        ],
    );
    Ok(content)
}

/// Load and validate all TOML content files (including `receipts.lock.toml`) from `content_dir`.
pub fn load(content_dir: &Path) -> Result<Content, String> {
    let mut c = load_catalog(content_dir)?;
    let lock_file: ReceiptsLockFile = read_toml(&content_dir.join("receipts.lock.toml"))?;
    let expected = c.solutions.len() + c.cheatsheets.len() + c.math.len();
    c.receipts = validate_receipts(&lock_file.receipt, expected)?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_catalog() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&root).expect("real content loads");
        assert!(c.models.len() >= 55);
        assert!(c.simulations.len() >= 68);
        assert!(c.solutions.len() >= 24);
        assert!(c.cheatsheets.len() >= 10);
        assert!(c.math.len() >= 6);
        assert!(c.games.len() >= 11);
        assert!(c.terminals.len() >= 5);
        assert!(c.finance.len() >= 4);
        let mut g2d = c.games.iter().find(|g| !g.is_3d()).unwrap().clone();
        g2d.era.clear();
        g2d.genre.clear();
        assert!(!g2d.is_3d());
        assert_eq!(g2d.category_key(), "games2d");
        assert_eq!(g2d.era_label(), "Classic 2D Vector");
        assert_eq!(g2d.genre_label(), "games2d");
        let expected_receipts = c.solutions.len() + c.cheatsheets.len() + c.math.len();
        assert_eq!(c.receipts.len(), expected_receipts);
        assert!(c.receipts.len() >= 40);
        assert_eq!(c.tokens.palette().len(), 12);
        assert_eq!(c.site.project.len(), 4);
        assert!(!c.site.description.contains('{'));
        assert!(!c.site.hero_lede.contains('{'));
        assert!(c.site.models_intro.contains(&c.models.len().to_string()));
        assert!(c.site.sims_intro.contains(&c.simulations.len().to_string()));

        let backlog = load_backlog(&root).expect("pareto backlog loads");
        assert_eq!(backlog.item.len(), 24);
        assert!(!catalog_slugs(&c).is_empty());
        let unshipped = unshipped_backlog(&c, &backlog).expect("backlog aligned");
        assert!(unshipped.len() <= 24);
        assert_eq!(
            unshipped.len()
                + c.games
                    .iter()
                    .filter(|g| backlog.item.iter().any(|b| b.slug == g.slug))
                    .count()
                + c.simulations
                    .iter()
                    .filter(|s| backlog.item.iter().any(|b| b.slug == s.slug))
                    .count(),
            24
        );

        // Verify H01+ shipped pack matching, bundle mismatch rejection, and slug collision rejection.
        let mut shipped = c.clone();
        shipped.games.retain(|g| g.slug != "tunnel-runner-3d");
        shipped.simulations.retain(|s| s.slug != "raymarch-sdf-3d");
        let held_back = unshipped_backlog(&shipped, &backlog).expect("backlog aligned");
        assert_eq!(held_back.len(), unshipped.len() + 2);

        shipped
            .games
            .iter_mut()
            .find(|g| g.slug == "frogger-2d")
            .expect("frogger-2d shipped")
            .bundle = "wrong-pack".into();
        assert!(unshipped_backlog(&shipped, &backlog).is_err());

        let mut collided = c.clone();
        collided.models[0].slug = "frogger-2d".into();
        assert!(unshipped_backlog(&collided, &backlog).is_err());
    }

    #[test]
    fn rejects_invalid_models_and_simulations() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&root).expect("loads");
        assert!(read_toml::<Tokens>(&root.join("missing.toml")).is_err());
        assert!(validate_slug("Bad_Slug", "x").is_err());
        assert!(validate_mathml("<div>no</div>", "x").is_err());
        assert!(validate_mathml("<math><script>x</script></math>", "x").is_err());
        assert!(validate_models(&c.models[..10]).is_err());
        assert!(validate_simulations(&c.simulations[..10]).is_err());

        let mut dup_m = c.models.clone();
        dup_m[1].slug = dup_m[0].slug.clone();
        assert!(validate_models(&dup_m).is_err());

        let mut bad_fam = c.models.clone();
        bad_fam[0].family = "unknown".into();
        assert!(validate_models(&bad_fam).is_err());

        let mut dup_s = c.simulations.clone();
        dup_s[1].slug = dup_s[0].slug.clone();
        assert!(validate_simulations(&dup_s).is_err());

        let mut bad_dom = c.simulations.clone();
        bad_dom[0].domain = "unknown".into();
        assert!(validate_simulations(&bad_dom).is_err());

        let mut bad_g = c.games[0].clone();
        bad_g.apr_blob = Some("../evil.apr".into());
        assert!(validate_one_game(&bad_g).is_err());
        bad_g.apr_blob = Some(".apr".into());
        assert!(validate_one_game(&bad_g).is_err());
        bad_g.apr_blob = Some("sub\\evil.apr".into());
        assert!(validate_one_game(&bad_g).is_err());
        let mut bad_s = c.simulations[0].clone();
        bad_s.apr_blob = Some("../evil.apr".into());
        assert!(validate_one_simulation(&bad_s).is_err());

        let mut bad_bun = c.simulations.clone();
        bad_bun[0].bundle = "other".into();
        assert!(validate_simulations(&bad_bun).is_err());

        let mut zero_seed = c.simulations.clone();
        zero_seed[0].seed = 0;
        assert!(validate_simulations(&zero_seed).is_err());

        assert!(validate_solutions(&c.solutions[..5]).is_err());
        let mut dup_sol = c.solutions.clone();
        dup_sol[1].slug = dup_sol[0].slug.clone();
        assert!(validate_solutions(&dup_sol).is_err());
        let mut bad_tool = c.solutions.clone();
        bad_tool[0].tool = "unknown".into();
        assert!(validate_solutions(&bad_tool).is_err());
        let mut empty_src = c.solutions.clone();
        empty_src[0].source_code = " ".into();
        assert!(validate_solutions(&empty_src).is_err());

        assert!(validate_cheatsheets(&c.cheatsheets[..2]).is_err());
        let mut dup_sh = c.cheatsheets.clone();
        dup_sh[1].slug = dup_sh[0].slug.clone();
        assert!(validate_cheatsheets(&dup_sh).is_err());
        let mut bad_cat = c.cheatsheets.clone();
        bad_cat[0].category = "unknown".into();
        assert!(validate_cheatsheets(&bad_cat).is_err());
        let mut empty_sh = c.cheatsheets.clone();
        empty_sh[0].verified_code = " ".into();
        assert!(validate_cheatsheets(&empty_sh).is_err());
        let mut bad_toml = c.cheatsheets.clone();
        bad_toml[0].contract_toml = "not valid toml ===".into();
        assert!(validate_cheatsheets(&bad_toml).is_err());
        let mut bad_url = c.cheatsheets.clone();
        bad_url[0].sheet_url = "https://example.com/other".into();
        assert!(validate_cheatsheets(&bad_url).is_err());

        let r0 = c.receipts.values().next().unwrap().clone();
        assert!(validate_receipts(&[r0.clone(), r0.clone()], 2).is_err());
        assert!(validate_receipts(&[r0], 2).is_err());

        assert!(validate_math(&c.math[..1]).is_err());
        let mut dup_math = c.math.clone();
        dup_math[1].slug = dup_math[0].slug.clone();
        assert!(validate_math(&dup_math).is_err());
        let mut bad_math = c.math.clone();
        bad_math[0].seed = 0;
        assert!(validate_math(&bad_math).is_err());
        let mut bad_math_bundle = c.math.clone();
        bad_math_bundle[0].bundle = "other".into();
        assert!(validate_math(&bad_math_bundle).is_err());
        let mut empty_tree = c.math.clone();
        empty_tree[0].proof_tree.clear();
        assert!(validate_math(&empty_tree).is_err());

        assert!(validate_games(&c.games[..1]).is_err());
        let mut dup_game = c.games.clone();
        dup_game[1].slug = dup_game[0].slug.clone();
        assert!(validate_games(&dup_game).is_err());
        let mut bad_game_cat = c.games.clone();
        bad_game_cat
            .iter_mut()
            .find(|g| !g.is_3d())
            .unwrap()
            .category = "unknown".into();
        assert!(validate_games(&bad_game_cat).is_err());
        let mut bad_game_bun = c.games.clone();
        bad_game_bun[0].bundle = "other".into();
        assert!(validate_games(&bad_game_bun).is_err());
        let mut zero_game_seed = c.games.clone();
        zero_game_seed[0].seed = 0;
        assert!(validate_games(&zero_game_seed).is_err());
        let mut empty_ctrls = c.games.clone();
        empty_ctrls[0].controls.clear();
        assert!(validate_games(&empty_ctrls).is_err());
        let mut bad_course = c.games.clone();
        bad_course[0].course_url = "https://example.com".into();
        assert!(validate_games(&bad_course).is_err());
        let mut bad_gs = c.game_studio.clone();
        bad_gs.seed = 0;
        assert!(validate_game_studio(&bad_gs).is_err());
        let mut bad_maps = c.maps_atlas.clone();
        bad_maps.lens.pop();
        assert!(validate_maps_atlas(&bad_maps).is_err());

        assert!(validate_terminals(&c.terminals[..2]).is_err());
        let mut dup_term = c.terminals.clone();
        dup_term[1].slug = dup_term[0].slug.clone();
        assert!(validate_terminals(&dup_term).is_err());
        let mut bad_term_sha = c.terminals.clone();
        bad_term_sha[0].sha256 = "short".into();
        assert!(validate_terminals(&bad_term_sha).is_err());
        let mut proven_term = c.terminals.clone();
        proven_term[0].output = "this is proven".into();
        assert!(validate_terminals(&proven_term).is_err());
        assert!(validate_finance(&c.finance[..1]).is_err());
        let mut dup_fin = c.finance.clone();
        dup_fin[1].slug = dup_fin[0].slug.clone();
        assert!(validate_finance(&dup_fin).is_err());
        let mut bad_fin = c.finance.clone();
        bad_fin[0].bundle = "other".into();
        assert!(validate_finance(&bad_fin).is_err());
        assert!(load_finance_dir(&root.join("nonexistent-finance")).is_err());

        let mut bad_bl = load_backlog(&root).unwrap();
        let mut bad_hdr = bad_bl.clone();
        bad_hdr.schema_version = "2.0".into();
        assert!(validate_backlog(&bad_hdr).is_err());

        let mut dup_bl = bad_bl.clone();
        dup_bl.item[1].slug = dup_bl.item[0].slug.clone();
        assert!(validate_backlog(&dup_bl).is_err());

        let mut bad_kind = bad_bl.clone();
        bad_kind.item[0].kind = "widget".into();
        assert!(validate_backlog(&bad_kind).is_err());

        let mut bad_pack = bad_bl.clone();
        bad_pack.item[0].pack = "other".into();
        assert!(validate_backlog(&bad_pack).is_err());

        let mut bad_meta = bad_bl.clone();
        bad_meta.item[0].contract = " ".into();
        assert!(validate_backlog(&bad_meta).is_err());

        bad_bl.item.pop();
        assert!(validate_backlog(&bad_bl).is_err());
    }

    #[test]
    fn rejects_invalid_cheatsheet_panels() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&root).expect("loads");
        let mut few_panels = c.cheatsheets.clone();
        few_panels[0].panels.truncate(3);
        assert!(validate_cheatsheets(&few_panels).is_err());
        let mut few_rows = c.cheatsheets.clone();
        for p in &mut few_rows[0].panels {
            p.rows.truncate(1);
        }
        assert!(validate_cheatsheets(&few_rows).is_err());
        let mut empty_panel = c.cheatsheets.clone();
        empty_panel[0].panels[0].heading = " ".into();
        assert!(validate_cheatsheets(&empty_panel).is_err());
    }

    #[test]
    fn dataset_locks_load_from_every_pack_and_refuse_duplicates() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content/notebooks/locks");
        let ids = load_dataset_locks(&root).expect("loads");
        assert_eq!(ids.len(), 30);
        assert_eq!(ids["power-table"], "nb-pack-10.lock.toml");
        assert_eq!(ids["synth-codon-counts-n19"], "nb-pack-19.lock.toml");
        assert_eq!(ids["synth-protein-pairs-n20"], "nb-pack-20.lock.toml");
        assert_eq!(ids["synth-series-n23"], "nb-pack-23.lock.toml");
        assert_eq!(ids["synth-did-panel-n21"], "nb-pack-21.lock.toml");
        assert_eq!(ids["synth-ipw-n22"], "nb-pack-22.lock.toml");
        assert_eq!(ids["synth-quantile-n24"], "nb-pack-24.lock.toml");
        assert_eq!(ids["synth-shapley-n25"], "nb-pack-25.lock.toml");
        assert_eq!(ids["synth-bandit-n26"], "nb-pack-26.lock.toml");
        assert_eq!(ids["synth-upgma-n27"], "nb-pack-27.lock.toml");
        assert_eq!(ids["synth-pwm-n28"], "nb-pack-28.lock.toml");
        assert_eq!(ids["synth-gsea-n30"], "nb-pack-30.lock.toml");
        assert_eq!(ids["wait-times-synthetic"], "nb-pack-09.lock.toml");
        assert_eq!(ids["ab-test-synthetic"], "nb-pack-07.lock.toml");
        assert_eq!(ids["synth-pca-table"], "wave2-n11-n14.lock.toml");
        assert_eq!(ids["ford-scarlet-tiger-moth"], "seed-notebooks.lock.toml");
        assert!(load_dataset_locks(&root.join("missing")).is_err());

        let dir = std::env::temp_dir().join(format!("dataset-locks-dup-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.lock.toml"), "[[datasets]]\nid = \"same\"\n").unwrap();
        fs::write(dir.join("b.lock.toml"), "[[datasets]]\nid = \"same\"\n").unwrap();
        let err = load_dataset_locks(&dir).unwrap_err();
        assert!(
            err.contains("a.lock.toml") && err.contains("b.lock.toml"),
            "{err}"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dataset_lock_repeated_within_one_file_is_named_once() {
        let dir = std::env::temp_dir().join(format!("dataset-locks-twice-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("c.lock.toml"),
            "[[datasets]]\nid = \"twice\"\n[[datasets]]\nid = \"twice\"\n",
        )
        .unwrap();
        let err = load_dataset_locks(&dir).unwrap_err();
        assert_eq!(err, "dataset id 'twice' is repeated within c.lock.toml");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dataset_lock_unknown_top_level_key_is_refused() {
        let dir = std::env::temp_dir().join(format!("dataset-locks-typo-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.lock.toml"), "[[datasets]]\nid = \"same\"\n").unwrap();
        fs::write(dir.join("b.lock.toml"), "[[dataset]]\nid = \"same\"\n").unwrap();
        let err = load_dataset_locks(&dir).unwrap_err();
        assert_eq!(err, "b.lock.toml: unknown top-level key 'dataset'");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dataset_lock_loader_skips_files_that_are_not_lock_files() {
        let dir = std::env::temp_dir().join(format!("dataset-locks-skip-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.lock.toml"), "[[datasets]]\nid = \"kept\"\n").unwrap();
        fs::write(dir.join("notes.txt"), "not toml at all [[[").unwrap();
        let owner = load_dataset_locks(&dir).unwrap();
        assert_eq!(owner.get("kept").map(String::as_str), Some("a.lock.toml"));
        assert_eq!(owner.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn dataset_lock_non_utf8_name_is_an_error_not_skipped() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let dir =
            std::env::temp_dir().join(format!("dataset-locks-bad-name-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join(OsString::from_vec(b"bad-\xff.lock.toml".to_vec()));
        fs::write(&bad, "[[datasets]]\nid = \"x\"\n").unwrap();
        let err = load_dataset_locks(&dir).unwrap_err();
        assert!(
            err.contains("not valid UTF-8") && err.contains("bad-"),
            "{err}"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_invalid_notebooks() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&root).expect("loads");
        assert!(c.notebooks.len() >= 2);
        assert!(validate_notebooks(&c.notebooks[..1]).is_err());

        let mut dup = c.notebooks.clone();
        dup[1].slug = dup[0].slug.clone();
        assert!(validate_notebooks(&dup).is_err());

        let mut bad_meta = c.notebooks.clone();
        bad_meta[0].bundle = "other-pack".into();
        assert!(validate_notebooks(&bad_meta).is_err());
    }
}

#[cfg(test)]
mod check_range_edges {
    use super::check_range;

    fn ok(min: &str, max: &str, step: &str, val: &str) -> bool {
        check_range("s", "k", min, max, step, val).is_ok()
    }

    #[test]
    fn value_at_min_and_max_accepted_one_outside_refused() {
        assert!(ok("0", "10", "1", "0"));
        assert!(ok("0", "10", "1", "10"));
        assert!(!ok("0", "10", "1", "11"));
        assert!(!ok("0", "10", "1", "-1"));
    }

    #[test]
    fn min_equal_max_accepted_min_above_max_refused() {
        assert!(ok("5", "5", "1", "5"));
        assert!(!ok("6", "5", "1", "5"));
    }

    #[test]
    fn step_zero_refused_positive_accepted_negative_refused() {
        assert!(!ok("0", "10", "0", "5"));
        assert!(ok("0", "10", "0.5", "5"));
        assert!(!ok("0", "10", "-1", "5"));
    }
}
