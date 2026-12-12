use super::*;
use crate::{content, poster, vendor};
use sim_pack_04_web::spatial_seir::{SeirParams, SeirScenario, SpatialSeirSim};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const TIME: &str = "2026-12-09T10:11:12-05:00";
const NATIVE_SIM: &str = "epidemic-seir-spatial";
/// Every simulation whose fingerprint is locked and recomputed from an in-repo crate, sorted.
const NATIVE_SIMS: [&str; 4] = [
    NATIVE_SIM,
    "glass-kernel-os",
    "k8s-living-rack",
    "llm-gpu-theater",
];
/// Frame step the native recomputation advances the real crate by (the crate clamps to 0.05).
const FRAME_DT: f64 = 0.05;

fn site_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn stamp() -> BuildStamp {
    BuildStamp::new(COMMIT, TIME).expect("valid stamp")
}

struct Fixture {
    c: content::Content,
    packs: BTreeMap<String, PackAssetMeta>,
    files: BTreeMap<String, Vec<u8>>,
    locks: FingerprintLockMap,
    ledger: PublishedLedger,
}

impl Fixture {
    fn load() -> Self {
        let site = site_dir();
        let content_dir = site.join("content");
        let c = content::load(&content_dir).expect("content loads");
        let locks = load_fingerprint_locks(&content_dir).expect("locks load");
        let ledger = load_published_ledger(&content_dir).expect("ledger loads");
        let apr = vendor::load_apr_assets(&site).expect("apr loads");
        let mut packs = BTreeMap::new();
        for p in &vendor::active_packs(&c, &apr.hashes) {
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
        Self {
            c,
            packs,
            files,
            locks,
            ledger,
        }
    }

    fn build(&self) -> Result<SimIndexV1, String> {
        let stamp = stamp();
        let inputs = SimIndexInputs {
            packs: &self.packs,
            locks: &self.locks,
            ledger: &self.ledger,
            stamp: &stamp,
        };
        build_sim_index(&self.c, &inputs, &self.files)
    }

    fn ids(&self) -> BTreeSet<String> {
        self.c.simulations.iter().map(|s| s.slug.clone()).collect()
    }
}

fn real_index() -> (SimIndexV1, BTreeSet<String>, BTreeSet<String>) {
    let fx = Fixture::load();
    (
        fx.build().expect("real index builds"),
        fx.ids(),
        fx.ledger.published,
    )
}

fn refuses(
    index: &SimIndexV1,
    expected: &BTreeSet<String>,
    published: &BTreeSet<String>,
) -> String {
    validate_sim_index(index, expected, published).expect_err("must be refused")
}

fn refix(index: &mut SimIndexV1) {
    for sim in &mut index.simulations {
        sim.fingerprint = compute_sim_fingerprint(&sim.scenarios);
    }
    index.content_digest = compute_content_digest(&index.simulations);
}

// ---- native recomputation of the committed lock from the real in-repo crate ----

fn cell_state_hash(sim: &SpatialSeirSim) -> String {
    let mut h = Sha256::new();
    h.update(b"sim-pack-04-seir-state-v1\0");
    for c in &sim.grid {
        for v in [c.s, c.e, c.i, c.r] {
            h.update(v.to_bits().to_le_bytes());
        }
    }
    h.update(sim.t.to_bits().to_le_bytes());
    h.update(sim.steps.to_le_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn native_behavior_state_hash(
    scenario: SeirScenario,
    params: Option<SeirParams>,
    beats: &[SimBeat],
) -> String {
    let mut sim = SpatialSeirSim::new(scenario);
    if let Some(p) = params {
        sim.apply_params(p);
    }
    let mut frames = 0u64;
    let mut hashes = Vec::new();
    for beat in beats {
        let target = (beat.at_s / FRAME_DT).round() as u64;
        while frames < target {
            sim.step(FRAME_DT);
            frames += 1;
        }
        hashes.push(cell_state_hash(&sim));
    }
    let refs: Vec<&str> = hashes.iter().map(String::as_str).collect();
    compute_behavior_state_hash(&refs)
}

/// Recompute one lock from the real in-repo crate it stands for, or None when no crate does.
fn native_recomputed(sim_id: &str, scenario_id: &str, beats: &[SimBeat]) -> Option<String> {
    let at: Vec<f64> = beats.iter().map(|b| b.at_s).collect();
    let end = at.last().copied().unwrap_or(0.0);
    let probe = ["baseline", "falsification-probe"]
        .iter()
        .position(|s| *s == scenario_id)?;
    let seir = [
        SeirScenario::CentralOutbreak,
        SeirScenario::VaccinationBarrier,
    ];
    match sim_id {
        NATIVE_SIM => Some(native_behavior_state_hash(seir[probe], None, beats)),
        "glass-kernel-os" => Some(webos_web::behavioral_hashes(7001, [0, 2][probe], &at, end).0),
        "k8s-living-rack" => Some(k8s_web::behavioral_hashes(7002, [0, 2][probe], &at, end).0),
        "llm-gpu-theater" => Some(mlops_web::behavioral_hashes(7003, [0, 1][probe], &at, end).0),
        _ => None,
    }
}

/// Recompute every locked hash from the real crate. Fails on any mismatch, and on any locked
/// (sim, scenario) that has no native recomputation: no hash may stay that no check recomputes.
fn verify_locks_against_crate(
    c: &content::Content,
    locks: &FingerprintLockMap,
) -> Result<usize, String> {
    let mut checked = 0;
    for (sim_id, scenarios) in locks {
        let entry = c
            .simulations
            .iter()
            .find(|s| &s.slug == sim_id)
            .ok_or_else(|| format!("{sim_id}: locked but not in the catalog"))?;
        let templates = scenario_templates_for_sim(entry);
        for (scenario_id, locked) in scenarios {
            let tpl = templates
                .iter()
                .find(|t| t.id == scenario_id)
                .ok_or_else(|| format!("{sim_id}/{scenario_id}: unknown scenario"))?;
            let want = native_recomputed(sim_id, scenario_id, &tpl.beats)
                .ok_or_else(|| format!("{sim_id}/{scenario_id}: no native recomputation exists"))?;
            if locked.behavior_state_hash != want {
                return Err(format!(
                    "{sim_id}/{scenario_id}: locked behavior_state_hash {} != crate-recomputed {want}",
                    locked.behavior_state_hash
                ));
            }
            checked += 1;
        }
    }
    Ok(checked)
}

#[test]
fn locked_state_hashes_are_recomputed_from_the_real_crate() {
    let fx = Fixture::load();
    assert_eq!(
        verify_locks_against_crate(&fx.c, &fx.locks).expect("lock matches the crate"),
        8,
        "baseline and falsification-probe of the four native sims are the only locked scenarios"
    );

    // A mutated lock is refused.
    let mut mutated = fx.locks.clone();
    mutated
        .get_mut(NATIVE_SIM)
        .and_then(|m| m.get_mut("baseline"))
        .expect("locked")
        .behavior_state_hash = "0".repeat(64);
    assert!(verify_locks_against_crate(&fx.c, &mutated)
        .expect_err("mutated hash refused")
        .contains("crate-recomputed"));

    // A lock with no native recomputation (a legacy pack) is refused, not trusted.
    let mut orphan = fx.locks.clone();
    let legacy =
        fx.c.simulations
            .iter()
            .find(|s| !NATIVE_SIMS.contains(&s.slug.as_str()))
            .expect("another sim");
    orphan.insert(legacy.slug.clone(), fx.locks[NATIVE_SIM].clone());
    assert!(verify_locks_against_crate(&fx.c, &orphan)
        .expect_err("no recomputation")
        .contains("no native recomputation"));
    let mut scenario_orphan = fx.locks.clone();
    scenario_orphan
        .get_mut(NATIVE_SIM)
        .expect("locked")
        .insert("other".into(), fx.locks[NATIVE_SIM]["baseline"].clone());
    assert!(verify_locks_against_crate(&fx.c, &scenario_orphan).is_err());
    let mut uncatalogued = fx.locks.clone();
    uncatalogued.insert("not-a-sim".into(), BTreeMap::new());
    assert!(verify_locks_against_crate(&fx.c, &uncatalogued)
        .expect_err("not in catalog")
        .contains("not in the catalog"));
}

#[test]
fn native_state_hash_depends_on_the_crate_state() {
    let fx = Fixture::load();
    let entry =
        fx.c.simulations
            .iter()
            .find(|s| s.slug == NATIVE_SIM)
            .expect("catalog has the sim");
    let tpl = &scenario_templates_for_sim(entry)[0];
    let base = native_behavior_state_hash(SeirScenario::CentralOutbreak, None, &tpl.beats);
    let mut params = SeirParams::for_scenario(SeirScenario::CentralOutbreak);
    params.diff += 0.05;
    assert_ne!(
        base,
        native_behavior_state_hash(SeirScenario::CentralOutbreak, Some(params), &tpl.beats),
        "a changed model parameter must change the hash"
    );
    assert_ne!(
        base,
        native_behavior_state_hash(SeirScenario::VaccinationBarrier, None, &tpl.beats),
        "a different scenario must change the hash"
    );
    assert_eq!(
        base,
        native_behavior_state_hash(SeirScenario::CentralOutbreak, None, &tpl.beats),
        "recomputation is deterministic"
    );
    assert_ne!(
        base, fx.packs[&entry.bundle].wasm_sha256,
        "the native state hash is not the pack wasm hash"
    );
}

// ---- the real index ----

#[test]
fn builds_deterministic_index_with_stamp_digest_and_honest_provenance() {
    let fx = Fixture::load();
    let a = fx.build().expect("build 1");
    let b = fx.build().expect("build 2");
    assert_eq!(a, b, "the index is a pure function of its inputs");
    let stamp = stamp();
    let inputs = SimIndexInputs {
        packs: &fx.packs,
        locks: &fx.locks,
        ledger: &fx.ledger,
        stamp: &stamp,
    };
    let json_a = render_sim_index(&fx.c, &inputs, &fx.files).expect("render 1");
    let json_b = render_sim_index(&fx.c, &inputs, &fx.files).expect("render 2");
    assert_eq!(json_a, json_b, "sim-index.json must be byte-identical");
    let parsed: SimIndexV1 = serde_json::from_str(&json_a).expect("parses strictly");
    assert_eq!(parsed, a);

    assert_eq!(a.schema_version, "1.0.0");
    assert_eq!(a.site_commit, COMMIT, "the real commit, not a derived one");
    assert_eq!(
        a.generated_at, TIME,
        "the committer time, not a content date"
    );
    assert!(is_hex_len(&a.content_digest, 64));
    assert_eq!(a.simulations.len(), fx.c.simulations.len());
    assert!(a.simulations.len() >= 50);
    assert!(a.retired.is_empty());

    let native: Vec<&SimIndexEntry> = a
        .simulations
        .iter()
        .filter(|s| s.fingerprint_source == FINGERPRINT_SOURCE_NATIVE)
        .collect();
    let native_ids: BTreeSet<&str> = native.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(native_ids, BTreeSet::from(NATIVE_SIMS));
    assert_ne!(
        native[0].scenarios[0].behavior_state_hash,
        native[0].wasm_sha256
    );
    let legacy = a
        .simulations
        .iter()
        .filter(|s| s.fingerprint_source == FINGERPRINT_SOURCE_LEGACY)
        .count();
    assert_eq!(legacy, a.simulations.len() - NATIVE_SIMS.len());
    assert!(a
        .simulations
        .iter()
        .filter(|s| s.fingerprint_source == FINGERPRINT_SOURCE_LEGACY)
        .all(|s| s
            .scenarios
            .iter()
            .all(|sc| sc.behavior_state_hash == s.wasm_sha256)));

    let diffs: BTreeSet<&str> = a
        .simulations
        .iter()
        .map(|s| s.difficulty.as_str())
        .collect();
    assert_eq!(diffs.len(), 3);
    assert!(a
        .simulations
        .iter()
        .all(|s| (TRACK_D_SCORE_MIN..=TRACK_D_SCORE_MAX).contains(&s.track_d_score)));
    assert!(a.simulations.iter().all(|s| s.crate_name.ends_with("-web")));
    validate_sim_index(&a, &fx.ids(), &fx.ledger.published).expect("valid");
}

#[test]
fn track_d_score_bounds_are_the_real_heuristic_range() {
    assert_eq!(compute_track_d_score(0, 0, 0), TRACK_D_SCORE_MIN);
    assert_eq!(compute_track_d_score(9, 9, 9), TRACK_D_SCORE_MAX);
    let (base, expected, published) = real_index();
    let mut low = base.clone();
    low.simulations[0].track_d_score = TRACK_D_SCORE_MIN - 1;
    assert!(refuses(&low, &expected, &published).contains("track_d_score"));
    let mut high = base.clone();
    high.simulations[0].track_d_score = TRACK_D_SCORE_MAX + 1;
    assert!(refuses(&high, &expected, &published).contains("track_d_score"));
    let mut edge = base;
    edge.simulations[0].track_d_score = TRACK_D_SCORE_MIN;
    validate_sim_index(&edge, &expected, &published).expect("minimum accepted");
}

// ---- concept tags: whole tokens only ----

fn tags_for(slug: &str, title: &str, equation: &str) -> Vec<String> {
    let fx = Fixture::load();
    let mut s = fx.c.simulations[0].clone();
    s.domain = "labs".into();
    s.slug = slug.into();
    s.title = title.into();
    s.equation_label = equation.into();
    derive_concept_tags(&s)
}

#[test]
fn concept_tags_match_whole_tokens_not_substrings() {
    let has = |tags: &[String], t: &str| tags.iter().any(|x| x == t);
    let epidemic = tags_for("epidemic-seir-spatial", "Spatial Epidemic Grid", "dS/dt");
    assert!(!has(&epidemic, "control-theory"), "'epidemic' is not 'pid'");
    assert!(has(&epidemic, "epidemiology"), "'seir' is a whole token");
    let rapid = tags_for("rapid-lab", "Rapid Prototyping", "x");
    assert!(!has(&rapid, "control-theory"), "'Rapid' is not 'pid'");
    let pid = tags_for("pid-inverted-pendulum", "PID Controller", "u = Kp e");
    assert!(
        has(&pid, "control-theory"),
        "a PID controller is control theory"
    );
    assert!(
        !has(&tags_for("misc", "Desirable Basin", "x"), "epidemiology"),
        "'sir' inside 'desirable' is not 'sir'"
    );
    assert!(
        !has(
            &tags_for("magenta", "Magenta Palette", "x"),
            "agentic-systems"
        ),
        "'magenta' is not the token 'agent'"
    );
    assert!(has(
        &tags_for("n-body-lab", "N-Body Gravity", "x"),
        "n-body-dynamics"
    ));
    assert!(has(&tags_for("x", "Three Body", "x"), "n-body-dynamics"));
    assert!(!has(&tags_for("x", "Three", "Body"), "n-body-dynamics"));
}

#[test]
fn token_helpers_handle_empty_input() {
    assert!(word_tokens("--").is_empty());
    assert!(!contains_token_run(&word_tokens("a b"), &[]));
    assert!(contains_token_run(
        &word_tokens("A-B c"),
        &word_tokens("b C")
    ));
}

// ---- scenario hashes are recomputed, and editing one scenario touches only that one ----

#[test]
fn scenario_hash_is_recomputed_from_the_beats() {
    let (base, expected, published) = real_index();
    let mut beat = base.clone();
    beat.simulations[0].scenarios[0].beats[1]
        .narration
        .push('!');
    let err = refuses(&beat, &expected, &published);
    assert!(err.contains("not recomputed from the beats"), "{err}");
    let mut title = base.clone();
    title.simulations[0].scenarios[0].title.push('!');
    assert!(refuses(&title, &expected, &published).contains("not recomputed"));
    let mut duration = base.clone();
    duration.simulations[0].scenarios[0].duration_s += 1.0;
    duration.simulations[0].scenarios[0]
        .beats
        .last_mut()
        .expect("beats")
        .at_s = 1.0;
    assert!(refuses(&duration, &expected, &published).contains("not recomputed"));
    // Honest re-hash plus a consistent fingerprint and digest is accepted.
    let mut honest = base;
    let sc = &mut honest.simulations[0].scenarios[0];
    sc.beats[1].narration.push('!');
    sc.scenario_hash =
        compute_scenario_hash(&sc.id, &sc.title, sc.duration_s, sc.silent, &sc.beats);
    refix(&mut honest);
    validate_sim_index(&honest, &expected, &published).expect("consistent edit accepted");
}

#[test]
fn editing_one_scenario_source_changes_only_that_scenario() {
    let fx = Fixture::load();
    let before = fx.build().expect("before");
    let mut edited = Fixture::load();
    edited.c.simulations[0]
        .falsification
        .push_str(" Edited boundary.");
    let after = edited.build().expect("after");
    let (b, a) = (&before.simulations[0], &after.simulations[0]);
    assert_eq!(b.scenarios[0], a.scenarios[0], "baseline is unchanged");
    assert_ne!(b.scenarios[1].scenario_hash, a.scenarios[1].scenario_hash);
    assert_ne!(b.fingerprint, a.fingerprint);
    assert_ne!(before.content_digest, after.content_digest);
    assert_eq!(
        before.simulations[1], after.simulations[1],
        "other sims unchanged"
    );
    // A commit-only change does not touch any simulation record.
    let other = BuildStamp::new(&"f".repeat(40), "2027-01-01T00:00:00Z").expect("stamp");
    let inputs = SimIndexInputs {
        packs: &fx.packs,
        locks: &fx.locks,
        ledger: &fx.ledger,
        stamp: &other,
    };
    let moved = build_sim_index(&fx.c, &inputs, &fx.files).expect("moved");
    assert_eq!(moved.simulations, before.simulations);
    assert_eq!(moved.content_digest, before.content_digest);
    assert_eq!(moved.site_commit, "f".repeat(40));
}

// ---- stamp, digest, schema ----

#[test]
fn stamp_digest_and_schema_are_validated() {
    let (base, expected, published) = real_index();
    let mut empty = base.clone();
    empty.simulations.clear();
    assert!(refuses(&empty, &BTreeSet::new(), &published).contains("empty"));
    let mut ver = base.clone();
    ver.schema_version = "2.0.0".into();
    assert!(refuses(&ver, &expected, &published).contains("schema_version"));
    for time in ["  ", "2026-12-09", "2026-12-09T10:11:12"] {
        let mut bad = base.clone();
        bad.generated_at = time.into();
        assert!(
            refuses(&bad, &expected, &published).contains("sim-index"),
            "{time}"
        );
    }
    for commit in ["short", &"A".repeat(40), &"g".repeat(40)] {
        let mut bad = base.clone();
        bad.site_commit = commit.to_string();
        assert!(refuses(&bad, &expected, &published).contains("sim-index"));
    }
    let mut digest = base.clone();
    digest.content_digest = "0".repeat(64);
    assert!(refuses(&digest, &expected, &published).contains("content_digest"));
    let mut tampered = base;
    tampered.simulations[0].repo_commit = "c".repeat(40);
    assert!(refuses(&tampered, &expected, &published).contains("content_digest"));
}

// ---- no silent drop ----

/// The real index with its last simulation dropped and the hashes fixed up: the index, the
/// dropped id, the ids still live and the published ledger.
fn dropped_index() -> (SimIndexV1, String, BTreeSet<String>, BTreeSet<String>) {
    let (mut dropped, _, published) = real_index();
    let removed = dropped.simulations.pop().expect("non-empty").id;
    refix(&mut dropped);
    let live = dropped.simulations.iter().map(|s| s.id.clone()).collect();
    (dropped, removed, live, published)
}

fn retire(id: &str, replacement: &str) -> RetiredSim {
    RetiredSim {
        id: id.to_string(),
        retired_at: "2026-12-09T00:00:00Z".into(),
        reason: "superseded".into(),
        replacement_id: Some(replacement.to_string()),
    }
}

#[test]
fn silent_drop_is_refused_and_retirement_is_accepted() {
    // A published id in neither simulations[] nor retired[] is refused.
    let (mut dropped, removed, live, published) = dropped_index();
    let err = refuses(&dropped, &live, &published);
    assert!(
        err.contains("silent drop") && err.contains(&removed),
        "{err}"
    );

    // Recording the retirement makes it valid.
    let replacement = dropped.simulations[0].id.clone();
    dropped.retired.push(retire(&removed, &replacement));
    validate_sim_index(&dropped, &live, &published).expect("explicit retirement accepted");

    // The replacement is optional.
    dropped.retired[0].replacement_id = None;
    validate_sim_index(&dropped, &live, &published).expect("replacement is optional");
}

#[test]
fn malformed_retired_entries_are_refused() {
    let (mut dropped, removed, live, published) = dropped_index();
    let replacement = dropped.simulations[0].id.clone();
    dropped.retired.push(retire(&removed, &replacement));

    // Duplicate retired id refused.
    let dup = dropped.retired[0].clone();
    dropped.retired.push(dup);
    assert!(refuses(&dropped, &live, &published).contains("duplicate retired"));
    dropped.retired.pop();

    // Retired entry naming a live simulation refused.
    let mut live_retired = dropped.clone();
    live_retired.retired[0].id = live_retired.simulations[1].id.clone();
    assert!(refuses(&live_retired, &live, &published).contains("still a live simulation"));

    // Retired id never published refused.
    let mut unknown = dropped.clone();
    unknown.retired[0].id = "never-published".into();
    assert!(refuses(&unknown, &live, &published).contains("not in published-ids"));

    // Replacement must be live.
    let mut bad_rep = dropped.clone();
    bad_rep.retired[0].replacement_id = Some(removed.clone());
    assert!(refuses(&bad_rep, &live, &published).contains("replacement_id"));

    // Empty retired fields refused.
    for field in 0..3 {
        let mut blank = dropped.clone();
        match field {
            0 => blank.retired[0].id = " ".into(),
            1 => blank.retired[0].retired_at = " ".into(),
            _ => blank.retired[0].reason = " ".into(),
        }
        assert!(refuses(&blank, &live, &published).contains("empty required field"));
    }
}

#[test]
fn unpublished_live_ids_and_unindexed_routes_are_refused() {
    // A live id that is missing from the published file is refused.
    let (base, _, published) = real_index();
    let mut short = published.clone();
    short.remove(&base.simulations[0].id);
    let all: BTreeSet<String> = base.simulations.iter().map(|s| s.id.clone()).collect();
    let err = refuses(&base, &all, &short);
    assert!(err.contains("missing from published-ids"), "{err}");

    // A route-manifest simulation missing from the index is refused.
    let mut routes = all;
    routes.insert("missing-route-sim".into());
    assert!(refuses(&base, &routes, &published).contains("missing from sim-index"));
}

#[test]
fn build_refuses_silent_drop_and_locks_for_unknown_ids() {
    // A catalog entry removed without retirement fails the build.
    let mut fx = Fixture::load();
    let removed = fx.c.simulations.pop().expect("non-empty").slug;
    let err = fx.build().expect_err("silent drop refused at build time");
    assert!(
        err.contains("silent drop") && err.contains(&removed),
        "{err}"
    );
    // ... and builds once retired in the ledger.
    fx.ledger.retired.push(RetiredSim {
        id: removed,
        retired_at: "2026-12-09T00:00:00Z".into(),
        reason: "superseded".into(),
        replacement_id: None,
    });
    fx.build().expect("retirement accepted");
    // A catalog entry that is not published is refused.
    let mut unpublished = Fixture::load();
    let first = unpublished.c.simulations[0].slug.clone();
    unpublished.ledger.published.remove(&first);
    assert!(unpublished
        .build()
        .expect_err("unpublished")
        .contains("missing from published-ids"));
    // A lock entry for an id that is not in the catalog is refused.
    let mut locked = Fixture::load();
    locked
        .locks
        .insert("ghost-sim".into(), locked.locks[NATIVE_SIM].clone());
    assert!(locked
        .build()
        .expect_err("ghost lock")
        .contains("not in the simulation catalog"));
}

// ---- build input failures ----

#[test]
fn build_refuses_missing_inputs_and_bad_locks() {
    let fx = Fixture::load();
    let stamp = stamp();
    let none = BTreeMap::new();
    let inputs = |packs| SimIndexInputs {
        packs,
        locks: &fx.locks,
        ledger: &fx.ledger,
        stamp: &stamp,
    };
    assert!(build_sim_index(&fx.c, &inputs(&none), &fx.files)
        .expect_err("no packs")
        .contains("missing pack asset"));
    assert!(build_sim_index(&fx.c, &inputs(&fx.packs), &BTreeMap::new())
        .expect_err("no posters")
        .contains("missing built poster"));

    let mut bad_wasm = fx.packs.clone();
    bad_wasm
        .values_mut()
        .for_each(|p| p.wasm_file = "x/y.wasm".into());
    assert!(build_sim_index(&fx.c, &inputs(&bad_wasm), &fx.files)
        .expect_err("crate name")
        .contains("cannot derive crate name"));

    let sim = &fx.c.simulations[0];
    let wasm = "f".repeat(64);
    let tpl_hash = |id: &str| {
        let t = scenario_templates_for_sim(sim)
            .into_iter()
            .find(|t| t.id == id)
            .expect("template");
        compute_scenario_hash(t.id, &t.title, t.duration_s, false, &t.beats)
    };
    let lock = |hash: String| LockedScenarioFingerprint {
        scenario_hash: hash,
        behavior_state_hash: "1".repeat(64),
    };
    let mut stale = BTreeMap::new();
    stale.insert("baseline".to_string(), lock("0".repeat(64)));
    stale.insert(
        "falsification-probe".to_string(),
        lock(tpl_hash("falsification-probe")),
    );
    assert!(resolve_scenarios_for_sim(sim, &wasm, Some(&stale))
        .expect_err("stale hash")
        .contains("disagrees"));
    let mut missing = BTreeMap::new();
    missing.insert("baseline".to_string(), lock(tpl_hash("baseline")));
    assert!(resolve_scenarios_for_sim(sim, &wasm, Some(&missing))
        .expect_err("missing scenario")
        .contains("missing scenario"));
    let mut unknown = missing.clone();
    unknown.insert("ghost".to_string(), lock("1".repeat(64)));
    assert!(resolve_scenarios_for_sim(sim, &wasm, Some(&unknown))
        .expect_err("unknown scenario")
        .contains("unknown scenario"));
    let (scenarios, source) = resolve_scenarios_for_sim(sim, &wasm, None).expect("legacy");
    assert_eq!(source, FINGERPRINT_SOURCE_LEGACY);
    assert!(scenarios.iter().all(|s| s.behavior_state_hash == wasm));

    let mut blank_eq = sim.clone();
    blank_eq.equation_label = " ".into();
    assert_eq!(derive_course_topics(&blank_eq).len(), 3);
    assert_eq!(
        crate_name_from_wasm_file("/sim-pack-04/sim_pack_04_web_bg.8b1491a718d76b47.wasm")
            .as_deref(),
        Ok("sim-pack-04-web")
    );
    assert!(crate_name_from_wasm_file("_bg.wasm").is_err());
}

// ---- loaders ----

fn tmp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ipaiml-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("tmp dir");
    dir
}

#[test]
fn lock_loader_refuses_corrupt_files() {
    let tmp = tmp_dir("fplock");
    let fp_dir = tmp.join("fingerprints");
    fs::create_dir_all(&fp_dir).unwrap();
    assert!(
        load_fingerprint_locks(Path::new("/nonexistent-content-dir"))
            .expect("optional dir")
            .is_empty()
    );
    fs::write(fp_dir.join("README.txt"), "ignored non-toml").unwrap();
    assert!(load_fingerprint_locks(&tmp)
        .expect("ignores non-toml")
        .is_empty());
    let h = "a".repeat(64);
    let sc = |id: &str, hash: &str| {
        format!(
            "[[simulation.scenario]]\nid = \"{id}\"\nscenario_hash = \"{hash}\"\nbehavior_state_hash = \"{hash}\"\n"
        )
    };
    let cases = [
        ("not = [toml".to_string(), "invalid toml"),
        (
            "schema_version = \"9.9.9\"\nsimulation = []\n".to_string(),
            "schema_version",
        ),
        (
            format!("schema_version = \"1.0.0\"\n[[simulation]]\nid = \" \"\n{}", sc("baseline", &h)),
            "empty required field",
        ),
        (
            format!("schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n{}", sc(" ", &h)),
            "empty required field",
        ),
        (
            format!("schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n{}", sc("baseline", "bad")),
            "64-hex",
        ),
        (
            format!(
                "schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n{}{}",
                sc("baseline", &h),
                sc("baseline", &h)
            ),
            "duplicate locked scenario",
        ),
        (
            format!(
                "schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n{}behavior_frame_hash = \"{h}\"\n",
                sc("baseline", &h)
            ),
            "unknown field",
        ),
    ];
    for (body, needle) in cases {
        fs::write(fp_dir.join("bad.toml"), &body).unwrap();
        let err = load_fingerprint_locks(&tmp).expect_err(needle);
        if needle != "invalid toml" {
            assert!(err.contains(needle), "{needle}: {err}");
        }
    }
    fs::write(
        fp_dir.join("bad.toml"),
        format!(
            "schema_version = \"1.0.0\"\n[[simulation]]\nid = \"x\"\n{}",
            sc("baseline", &h)
        ),
    )
    .unwrap();
    assert_eq!(load_fingerprint_locks(&tmp).expect("valid")["x"].len(), 1);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn ledger_loader_refuses_corrupt_files() {
    let real = load_published_ledger(&site_dir().join("content")).expect("real ledger");
    assert!(real.published.len() >= 50);
    assert!(real.retired.is_empty());
    let ids: Vec<&String> = real.published.iter().collect();
    assert!(
        ids.windows(2).all(|w| w[0] < w[1]),
        "BTreeSet order is the file order"
    );

    let tmp = tmp_dir("ledger");
    let dir = tmp.join("sim-index");
    assert!(
        load_published_ledger(&tmp).is_err(),
        "missing files refused"
    );
    fs::create_dir_all(&dir).unwrap();
    assert!(
        load_published_ledger(&tmp).is_err(),
        "missing ids file refused"
    );
    let write = |ids: &str, retired: Option<&str>| {
        fs::write(dir.join("published-ids.toml"), ids).unwrap();
        let _ = fs::remove_file(dir.join("retired.toml"));
        if let Some(r) = retired {
            fs::write(dir.join("retired.toml"), r).unwrap();
        }
    };
    write("ids = [\"a\", \"b\"]\n", None);
    assert!(
        load_published_ledger(&tmp).is_err(),
        "missing retired file refused"
    );
    write("ids = [\"a\", \"b\"]\n", Some("retired = []\n"));
    assert_eq!(
        load_published_ledger(&tmp).expect("valid").published.len(),
        2
    );
    write("ids = []\n", Some("retired = []\n"));
    assert!(load_published_ledger(&tmp)
        .expect_err("empty")
        .contains("empty"));
    write("ids = [\"a\", \" \"]\n", Some("retired = []\n"));
    assert!(load_published_ledger(&tmp)
        .expect_err("blank")
        .contains("empty required"));
    write("ids = [\"b\", \"a\"]\n", Some("retired = []\n"));
    assert!(load_published_ledger(&tmp)
        .expect_err("unsorted")
        .contains("sorted"));
    write("ids = [\"a\", \"a\"]\n", Some("retired = []\n"));
    assert!(load_published_ledger(&tmp)
        .expect_err("dup")
        .contains("sorted"));
    write("ids = [\"a\"]\n", Some("retired = [{ id = \"a\" }]\n"));
    assert!(
        load_published_ledger(&tmp).is_err(),
        "incomplete retired record refused"
    );
    write(
        "ids = [\"a\", \"b\"]\n",
        Some("[[retired]]\nid = \"a\"\nretired_at = \"2026-12-09T00:00:00Z\"\nreason = \"r\"\nreplacement_id = \"b\"\n"),
    );
    let got = load_published_ledger(&tmp).expect("retired record");
    assert_eq!(got.retired[0].replacement_id.as_deref(), Some("b"));
    let _ = fs::remove_dir_all(&tmp);
}

// ---- taxonomy, provenance, narration and hashes ----

#[test]
fn validator_refuses_taxonomy_provenance_narration_and_bad_hashes() {
    let (base, expected, published) = real_index();
    let check = |mutate: &dyn Fn(&mut SimIndexV1)| {
        let mut idx = base.clone();
        mutate(&mut idx);
        assert!(validate_sim_index(&idx, &expected, &published).is_err());
    };
    check(&|i| i.simulations[0].mechanism = " ".into());
    check(&|i| i.simulations[0].difficulty = "expert".into());
    check(&|i| i.simulations[0].fingerprint_source = "sim-product-v1".into());
    check(&|i| i.simulations[0].poster_image = "/posters/simulations/x.svg".into());
    check(&|i| i.simulations[0].wasm_sha256 = "not-hex".into());
    check(&|i| i.simulations[0].fingerprint = "0".repeat(64));
    check(&|i| i.simulations[0].concept_tags[0] = "sim-orb-001".into());
    check(&|i| {
        let t0 = i.simulations[0].concept_tags[0].clone();
        i.simulations[0].concept_tags[1] = t0;
    });
    check(&|i| i.simulations[0].concept_tags.truncate(2));
    check(&|i| i.simulations[0].failure_modes.clear());
    check(&|i| i.simulations[0].presets.clear());
    check(&|i| i.simulations[0].course_topics.clear());
    check(&|i| i.simulations[0].scenarios.clear());
    check(&|i| {
        let dup = i.simulations[0].clone();
        i.simulations.push(dup);
    });
    check(&|i| {
        let dup = i.simulations[0].scenarios[0].clone();
        i.simulations[0].scenarios.push(dup);
    });
    check(&|i| i.simulations[0].scenarios[0].behavior_state_hash = "short".into());
    check(&|i| i.simulations[0].scenarios[0].duration_s = 0.0);
    check(&|i| i.simulations[0].scenarios[0].beats.clear());
    check(&|i| i.simulations[0].scenarios[0].beats[0].at_s = 999.0);
    check(&|i| i.simulations[0].scenarios[0].beats[0].label = " ".into());
    check(&|i| i.simulations[0].scenarios[0].beats[0].narration = String::new());
    check(&|i| i.simulations[0].scenarios[0].title = " ".into());

    // A native-labelled entry whose state hash is the wasm hash is a masquerade.
    let native_pos = base
        .simulations
        .iter()
        .position(|s| s.fingerprint_source == FINGERPRINT_SOURCE_NATIVE)
        .expect("native sim");
    let mut masquerade = base.clone();
    let wasm = masquerade.simulations[native_pos].wasm_sha256.clone();
    masquerade.simulations[native_pos].scenarios[0].behavior_state_hash = wasm;
    refix(&mut masquerade);
    assert!(refuses(&masquerade, &expected, &published).contains("must not equal"));

    // A legacy-labelled entry with a fabricated non-wasm hash is refused.
    let legacy_pos = base
        .simulations
        .iter()
        .position(|s| s.fingerprint_source == FINGERPRINT_SOURCE_LEGACY)
        .expect("legacy sim");
    let mut fake = base.clone();
    fake.simulations[legacy_pos].scenarios[0].behavior_state_hash = "9".repeat(64);
    refix(&mut fake);
    assert!(refuses(&fake, &expected, &published).contains("pack-wasm-legacy"));

    // Empty narration is accepted only when silent, with a re-computed scenario hash.
    let mut silent = base;
    let sc = &mut silent.simulations[0].scenarios[0];
    sc.beats[0].narration = String::new();
    sc.silent = true;
    sc.scenario_hash = compute_scenario_hash(&sc.id, &sc.title, sc.duration_s, true, &sc.beats);
    refix(&mut silent);
    validate_sim_index(&silent, &expected, &published).expect("silent accepted");
}

#[test]
fn track_d_text_factors_add_one_at_sixty_chars_per_field() {
    let fx = Fixture::load();
    let mut base = fx.c.simulations[0].clone();
    base.featured = false;
    base.apr_blob = None;
    base.bundle = "labs".into();
    let score = |contract_len: usize, falsification_len: usize| {
        let mut entry = base.clone();
        entry.contract = "x".repeat(contract_len);
        entry.falsification = "x".repeat(falsification_len);
        score_track_d(&entry)
    };
    assert_eq!(score(59, 59), 27);
    assert_eq!(score(60, 59), 36);
    assert_eq!(score(59, 60), 36);
    assert_eq!(score(60, 60), 45);
}
