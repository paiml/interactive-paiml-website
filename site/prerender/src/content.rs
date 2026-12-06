//! Content model and TOML loader for interactive.paiml.com.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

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
    pub controls: Vec<GameControl>,
}

impl GameEntry {
    pub fn is_3d(&self) -> bool {
        self.bundle == "games3d"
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
    pub game_studio: GameStudioEntry,
    pub receipts: BTreeMap<String, ReceiptLockEntry>,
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
    if !matches!(
        s.bundle.as_str(),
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
    ) {
        return Err(format!("{}: invalid bundle '{}'", s.slug, s.bundle));
    }
    if s.seed == 0 {
        return Err(format!("{}: seed must be > 0", s.slug));
    }
    Ok(())
}

fn validate_simulations(sims: &[SimulationEntry]) -> Result<(), String> {
    if sims.len() < 50 {
        return Err(format!(
            "simulations catalog has {} entries, need >= 50",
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
    Ok(())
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
    let valid_bundle = m.bundle == "math" || m.bundle == "math2";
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

fn validate_one_game(g: &GameEntry) -> Result<(), String> {
    validate_slug(&g.slug, &g.game_id)?;
    validate_mathml(&g.equation_mathml, &g.game_id)?;
    let valid_bundle = g.bundle == "games2d" || g.bundle == "games3d" || g.bundle == "dracula3d";
    let valid_cat = if g.is_3d() {
        !g.era.trim().is_empty() && !g.genre.trim().is_empty()
    } else {
        GAME_CATEGORIES.iter().any(|(c, _)| *c == g.category) && !g.emc_ref.trim().is_empty()
    };
    let valid_controls = !g.controls.is_empty()
        && g.controls
            .iter()
            .all(|c| !c.key.trim().is_empty() && !c.action.trim().is_empty());
    let valid_fields = !g.preset.trim().is_empty()
        && !g.summary.trim().is_empty()
        && !g.contract.trim().is_empty()
        && !g.falsification.trim().is_empty()
        && g.course_url.starts_with("https://noahgift.com/courses/")
        && !g.course_label.trim().is_empty();
    if !valid_cat || !valid_bundle || g.seed == 0 || !valid_controls || !valid_fields {
        return Err(format!("{}: invalid game entry metadata", g.slug));
    }
    Ok(())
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
    let game_studio: GameStudioEntry = read_toml(&content_dir.join("games/studio.toml"))?;
    validate_game_studio(&game_studio)?;
    Ok(Content {
        tokens,
        site,
        models,
        simulations,
        solutions,
        cheatsheets,
        math: math_file.math,
        games,
        game_studio,
        receipts: BTreeMap::new(),
    })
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
        assert_eq!(c.models.len(), 55);
        assert_eq!(c.simulations.len(), 68);
        assert_eq!(c.solutions.len(), 24);
        assert_eq!(c.cheatsheets.len(), 10);
        assert_eq!(c.math.len(), 6);
        assert_eq!(c.games.len(), 11);
        let mut g2d = c.games.iter().find(|g| !g.is_3d()).unwrap().clone();
        g2d.era.clear();
        g2d.genre.clear();
        assert!(!g2d.is_3d());
        assert_eq!(g2d.category_key(), "games2d");
        assert_eq!(g2d.era_label(), "Classic 2D Vector");
        assert_eq!(g2d.genre_label(), "games2d");
        assert_eq!(c.receipts.len(), 40);
        assert_eq!(c.tokens.palette().len(), 12);
        assert_eq!(c.site.project.len(), 4);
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
    }
}
