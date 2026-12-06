//! Six non-vacuous primitive-gated contracts, ASCII telemetry evaluation,
//! and full `pv validate`-passing contract YAML serializer.

use crate::engine::{dist_xz, Engine, MutantKind, PlayState};
use crate::fmt_util::{push_f32_fixed, push_u32, push_u64};
use crate::spec::{
    GameSpec, Physics, Topology, ARENA_HALF, ARENA_LEN, BALL_RADIUS, BOSS_RADIUS, PADDLE_HALF_H,
    PLAYER_RADIUS,
};

/// Contract identifier corresponding 1-to-1 with the 6 mutants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractId {
    Bounds,
    Pillar,
    Swept,
    Speed,
    Relic,
    Los,
}

impl ContractId {
    /// Canonical `studio-*-v1` contract ID.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bounds => "studio-bounds-v1",
            Self::Pillar => "studio-pillar-v1",
            Self::Swept => "studio-swept-v1",
            Self::Speed => "studio-speed-v1",
            Self::Relic => "studio-relic-v1",
            Self::Los => "studio-los-v1",
        }
    }

    /// Matching mutant kind.
    pub fn mutant(self) -> MutantKind {
        match self {
            Self::Bounds => MutantKind::Bounds,
            Self::Pillar => MutantKind::Pillar,
            Self::Swept => MutantKind::Swept,
            Self::Speed => MutantKind::Speed,
            Self::Relic => MutantKind::Relic,
            Self::Los => MutantKind::Los,
        }
    }

    /// Short DOM key matching `MutantKind::as_str()`.
    pub fn key(self) -> &'static str {
        self.mutant().as_str()
    }
}

/// Evaluation verdict for a single contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractStatus {
    Pass,
    Violation,
    NotApplicable,
}

impl ContractStatus {
    /// Human-readable ASCII status badge.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Violation => "VIOLATION",
            Self::NotApplicable => "N/A",
        }
    }
}

/// Evaluation record for one of the 6 Studio contracts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractResult {
    pub kind: ContractId,
    pub id: &'static str,
    pub status: ContractStatus,
    pub detail: String,
}

fn torus_bounds_ok(e: &Engine) -> bool {
    let in_t = |x: f32, z: f32| (0.0..ARENA_LEN).contains(&x) && (0.0..ARENA_LEN).contains(&z);
    let player_ok = if e.spec.physics == Physics::SweptElastic {
        (0.0..ARENA_LEN).contains(&e.pz) && in_t(e.ball_x as f32, e.ball_z as f32)
    } else {
        in_t(e.px, e.pz)
    };
    player_ok && (e.spec.boss_phases == 0 || in_t(e.bx, e.bz))
}

fn box_bounds_ok(e: &Engine) -> bool {
    let in_b = |x: f32, z: f32, r: f32| {
        let lim = ARENA_HALF - r + 1e-5;
        x.abs() <= lim && z.abs() <= lim
    };
    let player_ok = if e.spec.physics == Physics::SweptElastic {
        e.pz.abs() <= ARENA_HALF - PADDLE_HALF_H + 1e-5
            && in_b(e.ball_x as f32, e.ball_z as f32, BALL_RADIUS)
    } else {
        in_b(e.px, e.pz, PLAYER_RADIUS)
    };
    player_ok && (e.spec.boss_phases == 0 || in_b(e.bx, e.bz, BOSS_RADIUS))
}

fn check_bounds(e: &Engine) -> ContractResult {
    let is_torus = e.spec.topology == Topology::FlatTorus;
    let ok = if is_torus {
        torus_bounds_ok(e)
    } else {
        box_bounds_ok(e)
    };
    let mut detail = String::with_capacity(48);
    detail.push_str(if is_torus {
        "torus [0, 24) wrap "
    } else {
        "box [-R+r, R-r] "
    });
    detail.push_str(if ok { "OK" } else { "OUT OF BOUNDS" });
    ContractResult {
        kind: ContractId::Bounds,
        id: ContractId::Bounds.as_str(),
        status: if ok {
            ContractStatus::Pass
        } else {
            ContractStatus::Violation
        },
        detail,
    }
}

fn check_pillar(e: &Engine) -> ContractResult {
    let pillars = e.spec.pillars();
    if pillars.is_empty() {
        return ContractResult {
            kind: ContractId::Pillar,
            id: ContractId::Pillar.as_str(),
            status: ContractStatus::NotApplicable,
            detail: "N/A (0 pillars)".into(),
        };
    }
    let mut min_margin = f32::INFINITY;
    for p in &pillars {
        if e.spec.physics == Physics::SweptElastic {
            let d = dist_xz(e.ball_x as f32, e.ball_z as f32, p.x, p.z, e.spec.topology)
                - (BALL_RADIUS + p.r);
            min_margin = min_margin.min(d);
        } else {
            let d = dist_xz(e.px, e.pz, p.x, p.z, e.spec.topology) - (PLAYER_RADIUS + p.r);
            min_margin = min_margin.min(d);
            if e.spec.boss_phases > 0 {
                let db = dist_xz(e.bx, e.bz, p.x, p.z, e.spec.topology) - (BOSS_RADIUS + p.r);
                min_margin = min_margin.min(db);
            }
        }
    }
    let ok = min_margin >= -1e-5;
    let mut detail = String::with_capacity(40);
    detail.push_str("clearance=");
    push_f32_fixed(&mut detail, min_margin, 3);
    ContractResult {
        kind: ContractId::Pillar,
        id: ContractId::Pillar.as_str(),
        status: if ok {
            ContractStatus::Pass
        } else {
            ContractStatus::Violation
        },
        detail,
    }
}

fn check_swept(e: &Engine) -> ContractResult {
    if e.spec.physics != Physics::SweptElastic {
        return ContractResult {
            kind: ContractId::Swept,
            id: ContractId::Swept.as_str(),
            status: ContractStatus::NotApplicable,
            detail: "N/A (non-elastic)".into(),
        };
    }
    let limit = e.min_dim * 0.5;
    let ok = e.last_substep_travel < limit && !e.tunneled_last_tick;
    let mut detail = String::with_capacity(48);
    detail.push_str("step=");
    push_f32_fixed(&mut detail, e.last_substep_travel, 3);
    detail.push_str(" < ");
    push_f32_fixed(&mut detail, limit, 3);
    if e.tunneled_last_tick {
        detail.push_str(" TUNNELED");
    }
    ContractResult {
        kind: ContractId::Swept,
        id: ContractId::Swept.as_str(),
        status: if ok {
            ContractStatus::Pass
        } else {
            ContractStatus::Violation
        },
        detail,
    }
}

fn check_speed(e: &Engine) -> ContractResult {
    let mut detail = String::with_capacity(48);
    let ok = if e.spec.physics == Physics::SweptElastic {
        let spd = e.ball_vx.hypot(e.ball_vz);
        let diff = (spd - f64::from(e.spec.speed)).abs();
        detail.push_str("| ||v|| - v0 |=");
        push_f32_fixed(&mut detail, diff as f32, 4);
        diff < 1e-6
    } else {
        let spd = e.vx.hypot(e.vz);
        detail.push_str("||v||=");
        push_f32_fixed(&mut detail, spd, 2);
        detail.push_str(" <= ");
        push_f32_fixed(&mut detail, e.spec.speed, 2);
        spd <= e.spec.speed + 1e-5
    };
    ContractResult {
        kind: ContractId::Speed,
        id: ContractId::Speed.as_str(),
        status: if ok {
            ContractStatus::Pass
        } else {
            ContractStatus::Violation
        },
        detail,
    }
}

fn check_relic(e: &Engine) -> ContractResult {
    if e.spec.relics_per_phase == 0 || e.state != PlayState::Playing {
        return ContractResult {
            kind: ContractId::Relic,
            id: ContractId::Relic.as_str(),
            status: ContractStatus::NotApplicable,
            detail: "N/A (0 relics/inactive)".into(),
        };
    }
    let sum = e.relics_active.saturating_add(e.relics_collected);
    let ok = sum == e.spec.relics_per_phase;
    let mut detail = String::with_capacity(40);
    push_u32(&mut detail, u32::from(e.relics_active));
    detail.push('+');
    push_u32(&mut detail, u32::from(e.relics_collected));
    detail.push_str(" == ");
    push_u32(&mut detail, u32::from(e.spec.relics_per_phase));
    ContractResult {
        kind: ContractId::Relic,
        id: ContractId::Relic.as_str(),
        status: if ok {
            ContractStatus::Pass
        } else {
            ContractStatus::Violation
        },
        detail,
    }
}

fn check_los(e: &Engine) -> ContractResult {
    if e.spec.pillars().is_empty() || !e.spec.has_beam() {
        return ContractResult {
            kind: ContractId::Los,
            id: ContractId::Los.as_str(),
            status: ContractStatus::NotApplicable,
            detail: "N/A (needs pillars + beam)".into(),
        };
    }
    let ok = !e.los_violated;
    ContractResult {
        kind: ContractId::Los,
        id: ContractId::Los.as_str(),
        status: if ok {
            ContractStatus::Pass
        } else {
            ContractStatus::Violation
        },
        detail: if ok {
            "t_target < t_pillar OK".into()
        } else {
            "BEAM PIERCED PILLAR".into()
        },
    }
}

/// Evaluate all 6 primitive-gated contracts against `engine`.
pub fn evaluate_all(engine: &Engine) -> [ContractResult; 6] {
    [
        check_bounds(engine),
        check_pillar(engine),
        check_swept(engine),
        check_speed(engine),
        check_relic(engine),
        check_los(engine),
    ]
}

/// Format strictly-ASCII summary string for `[data-sim-invariant]`.
pub fn invariant_summary(results: &[ContractResult; 6]) -> String {
    let mut pass = 0u32;
    let mut active = 0u32;
    let mut first_violation: Option<&str> = None;
    for r in results {
        match r.status {
            ContractStatus::Pass => {
                pass += 1;
                active += 1;
            }
            ContractStatus::Violation => {
                active += 1;
                if first_violation.is_none() {
                    first_violation = Some(r.id);
                }
            }
            ContractStatus::NotApplicable => {}
        }
    }
    let mut out = String::with_capacity(48);
    if let Some(id) = first_violation {
        out.push_str("VIOLATION ");
        out.push_str(id);
    } else {
        out.push_str("OK (");
        push_u32(&mut out, pass);
        out.push('/');
        push_u32(&mut out, active);
        out.push_str(" PASS)");
    }
    out
}

fn append_active_equation(out: &mut String, id: ContractId, spec: &GameSpec) {
    match id {
        ContractId::Bounds => {
            out.push_str("  bounds:\n    formula: \"");
            if spec.topology == Topology::FlatTorus {
                out.push_str("x, z in [0, L) via IEEE-754 guarded wrap_torus");
            } else {
                out.push_str("x, z in [-R + r, R - r]");
            }
            out.push_str("\"\n");
        }
        ContractId::Pillar => {
            out.push_str("  pillar_exclusion:\n    formula: \"dist_xz(entity, pillar_i) >= r_ent + r_pillar - 1e-5\"\n");
        }
        ContractId::Swept => {
            out.push_str(
                "  swept_aabb:\n    formula: \"substep_travel < min_dim / 2 && !tunneled\"\n",
            );
        }
        ContractId::Speed => {
            out.push_str("  speed_bound:\n    formula: \"");
            if spec.physics == Physics::SweptElastic {
                out.push_str("abs(||v|| - v0) < 1e-6");
            } else {
                out.push_str("0 <= ||v|| <= v_max");
            }
            out.push_str("\"\n");
        }
        ContractId::Relic => {
            out.push_str("  relic_conservation:\n    formula: \"relics_active + relics_collected == relics_per_phase\"\n");
        }
        ContractId::Los => {
            out.push_str("  ray_los_occlusion:\n    formula: \"beam_hit <=> t_target in [0, max_range] && t_target < t_pillar\"\n");
        }
    }
}

fn append_active_invariant_and_test(
    invs: &mut String,
    tests: &mut String,
    idx: u32,
    r: &ContractResult,
) {
    let (prop, formal, rule, pred, fails) = match r.kind {
        ContractId::Bounds => (
            "All entities remain strictly inside declared topology bounds",
            "bounds_ok(state) == true",
            "studio_bounds",
            "No entity exceeds [-R+r, R-r] or escapes [0, L) torus",
            "Clamp or torus wrap disabled or IEEE-754 edge unguarded",
        ),
        ContractId::Pillar => (
            "No entity penetrates any static cylindrical pillar",
            "min_i(dist_xz(ent, pillar_i) - (r_ent + r_i)) >= -1e-5",
            "studio_pillar_exclusion",
            "Iterative circle-circle projection keeps all entities outside pillars",
            "Pillar projection skipped or radial fallback missing",
        ),
        ContractId::Swept => (
            "Swept-AABB substeps strictly bound travel below half min dimension",
            "substep_travel < min_dim * 0.5 && !tunneled",
            "studio_swept_aabb",
            "Continuous TOI prevents paddle/wall tunneling across substeps",
            "Coarse Euler integration skipped TOI or substeps",
        ),
        ContractId::Speed => (
            "Velocity norm satisfies exact elastic renormalization or kinematic upper bound",
            "speed_ok(state) == true",
            "studio_speed_bound",
            "Speed matches v0 (elastic) or stays <= v_max (kinematic)",
            "Renormalization skipped or velocity surge applied",
        ),
        ContractId::Relic => (
            "Active plus collected relics conserve phase relic count during play",
            "relics_active + relics_collected == relics_per_phase",
            "studio_relic_conservation",
            "Sum of active and collected relics remains invariant in Playing state",
            "Relic dropped or collected without updating counter",
        ),
        ContractId::Los => (
            "Analytical ray-cylinder beam obeys pillar occlusion ordering",
            "beam_hit <=> (t_target <= max_range && t_target < t_pillar)",
            "studio_los_occlusion",
            "Blocked beams never register target damage behind a pillar",
            "Ray solver ignored pillar intersection test",
        ),
    };
    invs.push_str("  - id: INV-STUDIO-00");
    push_u32(invs, idx);
    invs.push_str("\n    property: \"");
    invs.push_str(prop);
    invs.push_str("\"\n    formal: \"");
    invs.push_str(formal);
    invs.push_str("\"\n    prose: false\n");

    tests.push_str("  - id: FALSIFY-STUDIO-00");
    push_u32(tests, idx);
    tests.push_str("\n    rule: \"");
    tests.push_str(rule);
    tests.push_str("\"\n    prediction: \"");
    tests.push_str(pred);
    tests.push_str("\"\n    test: \"cargo test --manifest-path crates/gamestudio-web/Cargo.toml\"\n    if_fails: \"");
    tests.push_str(fails);
    tests.push_str("\"\n");
}

/// Emit a complete `pv validate`-passing `kind: simulation` contract YAML for `spec`.
pub fn to_pv_contract_yaml(spec: &GameSpec, results: &[ContractResult; 6]) -> String {
    let mut out = String::with_capacity(3072);
    out.push_str("metadata:\n  version: \"1.0.0\"\n  kind: simulation\n  description: \"Declarative Game Studio simulation contract for ");
    out.push_str(spec.template.as_str());
    out.push_str("\"\n  references:\n    - \"https://interactive.paiml.com/games/studio/\"\n\n");

    out.push_str("vocabulary:\n  prefix: gstudio\n  root_class: \"gstudio:GameSpec\"\n  nested:\n    entities: \"gstudio:EntityConfig\"\n    contracts: \"gstudio:ContractStatus\"\n\n");

    out.push_str("shape:\n  targetClass: \"gstudio:GameSpec\"\n  closed: true\n  properties:\n");
    out.push_str("    - {path: \"gstudio:template\", minCount: 1, maxCount: 1, in: [\"elastic_duel\", \"torus_hunter\", \"pillar_boss_3d\", \"blank_sandbox\"]}\n");
    out.push_str("    - {path: \"gstudio:projection\", minCount: 1, maxCount: 1, in: [\"ortho_2d\", \"perspective_3d\"]}\n");
    out.push_str("    - {path: \"gstudio:topology\", minCount: 1, maxCount: 1, in: [\"bounded_box\", \"flat_torus\", \"gothic_nave\"]}\n");
    out.push_str("    - {path: \"gstudio:physics\", minCount: 1, maxCount: 1, in: [\"swept_elastic\", \"gravity_thrust\", \"se2_ray_los\"]}\n");
    out.push_str("    - {path: \"gstudio:seed\", minCount: 1, maxCount: 1, datatype: \"xsd:integer\", pattern: \"^[1-9][0-9]*$\"}\n");
    out.push_str("    - path: \"gstudio:entities\"\n      minCount: 1\n      maxCount: 1\n      node:\n        closed: true\n        properties:\n");
    out.push_str("          - {path: \"gstudio:relics_per_phase\", minCount: 1, maxCount: 1, datatype: \"xsd:integer\"}\n");
    out.push_str("          - {path: \"gstudio:boss_phases\", minCount: 1, maxCount: 1, datatype: \"xsd:integer\"}\n");
    out.push_str("          - {path: \"gstudio:speed\", minCount: 1, maxCount: 1, datatype: \"xsd:decimal\"}\n");
    out.push_str("          - {path: \"gstudio:obstacle_radius\", minCount: 1, maxCount: 1, datatype: \"xsd:decimal\"}\n");
    out.push_str("    - path: \"gstudio:contracts\"\n      minCount: 1\n      node:\n        closed: true\n        properties:\n");
    out.push_str(
        "          - {path: \"gstudio:id\", minCount: 1, maxCount: 1, datatype: \"xsd:string\"}\n",
    );
    out.push_str("          - {path: \"gstudio:status\", minCount: 1, maxCount: 1, in: [\"PASS\", \"VIOLATION\", \"N/A\"]}\n\n");

    out.push_str("equations:\n");
    let mut invs = String::from("invariants:\n");
    let mut tests = String::from("falsification_tests:\n");
    let mut idx = 1u32;
    for r in results {
        if r.status != ContractStatus::NotApplicable {
            append_active_equation(&mut out, r.kind, spec);
            append_active_invariant_and_test(&mut invs, &mut tests, idx, r);
            idx += 1;
        }
    }
    out.push('\n');
    out.push_str(&invs);
    out.push('\n');
    out.push_str(&tests);

    out.push_str("\n# Snapshot seed=");
    push_u64(&mut out, spec.seed);
    out.push_str(" speed=");
    push_f32_fixed(&mut out, spec.speed, 2);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apr_brain::preset_brain;
    use crate::engine::InputState;
    use crate::spec::TemplateId;

    #[test]
    fn contracts_enforce_non_vacuous_gating_and_all_six_mutants() {
        let brain = preset_brain("game-hunter");

        // 1. Blank Sandbox has only bounds & speed active (4 N/A, zero vacuous PASS)
        let blank = Engine::new(GameSpec::from_template(TemplateId::BlankSandbox), false);
        let br = evaluate_all(&blank);
        assert_eq!(br[0].status, ContractStatus::Pass);
        assert_eq!(br[1].status, ContractStatus::NotApplicable);
        assert_eq!(br[2].status, ContractStatus::NotApplicable);
        assert_eq!(br[3].status, ContractStatus::Pass);
        assert_eq!(br[4].status, ContractStatus::NotApplicable);
        assert_eq!(br[5].status, ContractStatus::NotApplicable);
        assert_eq!(invariant_summary(&br), "OK (2/2 PASS)");

        // 2. Elastic Duel tests Swept + Bounds + Speed + both mutants
        let mut duel = Engine::new(GameSpec::from_template(TemplateId::ElasticDuel), false);
        for _ in 0..60 {
            duel.step_with_brain(&brain, InputState::default());
        }
        let dr = evaluate_all(&duel);
        assert_eq!(dr[0].status, ContractStatus::Pass);
        assert_eq!(dr[2].status, ContractStatus::Pass);
        assert_eq!(dr[3].status, ContractStatus::Pass);

        assert!(duel.toggle_mutant(MutantKind::Swept));
        for _ in 0..5 {
            duel.step_with_brain(&brain, InputState::default());
        }
        assert_eq!(evaluate_all(&duel)[2].status, ContractStatus::Violation);
        assert!(duel.toggle_mutant(MutantKind::Swept));

        assert!(duel.toggle_mutant(MutantKind::Speed));
        duel.step_with_brain(&brain, InputState::default());
        assert_eq!(evaluate_all(&duel)[3].status, ContractStatus::Violation);
        assert!(duel.toggle_mutant(MutantKind::Speed));

        // 3. Torus Hunter tests FlatTorus wrap + Relic conservation
        let mut torus = Engine::new(GameSpec::from_template(TemplateId::TorusHunter), false);
        for _ in 0..20 {
            torus.step_with_brain(&brain, InputState::default());
        }
        let tr = evaluate_all(&torus);
        assert_eq!(tr[0].status, ContractStatus::Pass);
        assert_eq!(tr[4].status, ContractStatus::Pass);
        assert!(torus.toggle_mutant(MutantKind::Relic));
        assert_eq!(evaluate_all(&torus)[4].status, ContractStatus::Violation);
        assert!(torus.toggle_mutant(MutantKind::Relic));

        assert!(torus.toggle_mutant(MutantKind::Bounds));
        for _ in 0..240 {
            torus.step(InputState {
                forward: true,
                ..InputState::default()
            });
        }
        assert_eq!(evaluate_all(&torus)[0].status, ContractStatus::Violation);

        // 4. Pillar Boss 3D tests Pillar exclusion + LOS occlusion
        let mut boss = Engine::new(GameSpec::from_template(TemplateId::PillarBoss3d), false);
        assert!(!boss.toggle_mutant(MutantKind::Swept)); // N/A refused!
        for _ in 0..20 {
            boss.step_with_brain(&brain, InputState::default());
        }
        let pbr = evaluate_all(&boss);
        assert_eq!(pbr[1].status, ContractStatus::Pass);
        assert_eq!(pbr[5].status, ContractStatus::Pass);

        assert!(boss.toggle_mutant(MutantKind::Pillar));
        for _ in 0..180 {
            boss.step(InputState {
                forward: true,
                ..InputState::default()
            });
        }
        assert_eq!(evaluate_all(&boss)[1].status, ContractStatus::Violation);
        assert!(boss.toggle_mutant(MutantKind::Pillar));

        // Aim directly through pillar (-4.5, -4.5) toward virtual/boss target behind it
        boss.reset();
        boss.px = -7.5;
        boss.pz = -7.5;
        boss.bx = -1.0;
        boss.bz = -1.0;
        boss.yaw = std::f32::consts::FRAC_PI_4;
        assert!(boss.toggle_mutant(MutantKind::Los));
        boss.fire_beam();
        let lr = evaluate_all(&boss);
        assert_eq!(lr[5].status, ContractStatus::Violation);
        assert!(invariant_summary(&lr).contains("VIOLATION studio-los-v1"));
    }

    #[test]
    fn pv_yaml_contains_required_blocks_and_zero_proven_wording() {
        for tpl in [
            TemplateId::ElasticDuel,
            TemplateId::TorusHunter,
            TemplateId::PillarBoss3d,
            TemplateId::BlankSandbox,
        ] {
            let eng = Engine::new(GameSpec::from_template(tpl), false);
            let res = evaluate_all(&eng);
            let yaml = to_pv_contract_yaml(&eng.spec, &res);
            for req in [
                "metadata:",
                "kind: simulation",
                "vocabulary:",
                "shape:",
                "closed: true",
                "minCount: 1",
                "equations:",
                "invariants:",
                "falsification_tests:",
            ] {
                assert!(yaml.contains(req), "missing {req} for {tpl:?}");
            }
            assert!(!yaml.to_ascii_lowercase().contains("proven"));
        }
    }

    #[test]
    fn covers_contract_metadata_elastic_torus_pillars_and_tunneled_flag() {
        assert_eq!(ContractStatus::Pass.as_str(), "PASS");
        assert_eq!(ContractStatus::Violation.as_str(), "VIOLATION");
        assert_eq!(ContractStatus::NotApplicable.as_str(), "N/A");
        for cid in [
            ContractId::Bounds,
            ContractId::Pillar,
            ContractId::Swept,
            ContractId::Speed,
            ContractId::Relic,
            ContractId::Los,
        ] {
            assert_eq!(cid.key(), cid.mutant().as_str());
        }

        let mut torus_elastic = GameSpec::from_template(TemplateId::ElasticDuel);
        torus_elastic.topology = Topology::FlatTorus;
        let mut eng = Engine::new(torus_elastic, false);
        eng.step(InputState::default());
        assert_eq!(evaluate_all(&eng)[0].status, ContractStatus::Pass);

        let mut pillar_elastic = GameSpec::from_template(TemplateId::ElasticDuel);
        pillar_elastic.topology = Topology::GothicNave4Pillars;
        let mut eng_p = Engine::new(pillar_elastic, false);
        eng_p.step(InputState::default());
        assert_eq!(evaluate_all(&eng_p)[1].status, ContractStatus::Pass);

        eng.tunneled_last_tick = true;
        let swept_res = &evaluate_all(&eng)[2];
        assert_eq!(swept_res.status, ContractStatus::Violation);
        assert!(swept_res.detail.contains("TUNNELED"));

        // Non-elastic GothicNave with 0 boss phases + multiple simultaneous violations in invariant_summary
        let mut no_boss_pil = GameSpec::from_template(TemplateId::BlankSandbox);
        no_boss_pil.topology = Topology::GothicNave4Pillars;
        let mut eng_nb = Engine::new(no_boss_pil, false);
        assert_eq!(evaluate_all(&eng_nb)[1].status, ContractStatus::Pass);
        eng_nb.px = 50.0;
        eng_nb.vx = 99.0;
        let multi = evaluate_all(&eng_nb);
        assert!(invariant_summary(&multi).starts_with("VIOLATION "));
    }
}
