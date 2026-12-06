//! Declarative Game Studio specification, starter templates, and manual JSON serializer.

use crate::fmt_util::{push_f32_fixed, push_json_str, push_u32, push_u64};

/// Arena half-extent in world units (`[-12, 12]` for Box/Nave, `[0, 24)` for Flat Torus).
pub const ARENA_HALF: f32 = 12.0;
/// Full arena side length `2 * ARENA_HALF`.
pub const ARENA_LEN: f32 = 24.0;
/// Player collision radius.
pub const PLAYER_RADIUS: f32 = 0.6;
/// Boss / target collision radius.
pub const BOSS_RADIUS: f32 = 1.0;
/// Elastic duel ball radius.
pub const BALL_RADIUS: f32 = 0.45;
/// Elastic duel paddle half-width (`x`).
pub const PADDLE_HALF_W: f32 = 0.28;
/// Elastic duel paddle half-height (`z`).
pub const PADDLE_HALF_H: f32 = 1.75;

/// Four remixable starter templates in the Studio Builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateId {
    ElasticDuel,
    TorusHunter,
    PillarBoss3d,
    BlankSandbox,
}

impl TemplateId {
    /// Parse from DOM `<option value="...">`.
    pub fn from_attr(s: &str) -> Option<Self> {
        match s {
            "elastic_duel" => Some(Self::ElasticDuel),
            "torus_hunter" => Some(Self::TorusHunter),
            "pillar_boss_3d" => Some(Self::PillarBoss3d),
            "blank_sandbox" => Some(Self::BlankSandbox),
            _ => None,
        }
    }

    /// Stable machine identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ElasticDuel => "elastic_duel",
            Self::TorusHunter => "torus_hunter",
            Self::PillarBoss3d => "pillar_boss_3d",
            Self::BlankSandbox => "blank_sandbox",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::ElasticDuel => "2D Elastic Duel",
            Self::TorusHunter => "2D Torus Hunter",
            Self::PillarBoss3d => "3D Pillar Boss Arena",
            Self::BlankSandbox => "Blank Primitives Sandbox",
        }
    }
}

/// Camera projection rendered inside the single unified WebGL2 context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    Ortho2D,
    Perspective3D,
}

impl Projection {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s {
            "ortho_2d" => Some(Self::Ortho2D),
            "perspective_3d" => Some(Self::Perspective3D),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ortho2D => "ortho_2d",
            Self::Perspective3D => "perspective_3d",
        }
    }
}

/// World topology primitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topology {
    BoundedBox,
    FlatTorus,
    GothicNave4Pillars,
}

impl Topology {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s {
            "bounded_box" => Some(Self::BoundedBox),
            "flat_torus" => Some(Self::FlatTorus),
            "gothic_nave" => Some(Self::GothicNave4Pillars),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BoundedBox => "bounded_box",
            Self::FlatTorus => "flat_torus",
            Self::GothicNave4Pillars => "gothic_nave",
        }
    }
}

/// Physics / interaction primitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Physics {
    SweptElastic,
    GravityThrust,
    Se2RayCylinderLos,
}

impl Physics {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s {
            "swept_elastic" => Some(Self::SweptElastic),
            "gravity_thrust" => Some(Self::GravityThrust),
            "se2_ray_los" => Some(Self::Se2RayCylinderLos),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SweptElastic => "swept_elastic",
            Self::GravityThrust => "gravity_thrust",
            Self::Se2RayCylinderLos => "se2_ray_los",
        }
    }
}

/// Static cylindrical / circular arena obstacle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pillar {
    pub x: f32,
    pub z: f32,
    pub r: f32,
}

/// Complete declarative Game Studio specification.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSpec {
    pub template: TemplateId,
    pub projection: Projection,
    pub topology: Topology,
    pub physics: Physics,
    pub relics_per_phase: u8,
    pub boss_phases: u8,
    pub speed: f32,
    pub obstacle_radius: f32,
    pub seed: u64,
}

impl GameSpec {
    /// Construct a starter template specification.
    pub fn from_template(template: TemplateId) -> Self {
        match template {
            TemplateId::ElasticDuel => Self {
                template,
                projection: Projection::Ortho2D,
                topology: Topology::BoundedBox,
                physics: Physics::SweptElastic,
                relics_per_phase: 0,
                boss_phases: 0,
                speed: 12.0,
                obstacle_radius: 0.0,
                seed: 202_601,
            },
            TemplateId::TorusHunter => Self {
                template,
                projection: Projection::Ortho2D,
                topology: Topology::FlatTorus,
                physics: Physics::GravityThrust,
                relics_per_phase: 3,
                boss_phases: 1,
                speed: 9.0,
                obstacle_radius: 0.0,
                seed: 202_602,
            },
            TemplateId::PillarBoss3d => Self {
                template,
                projection: Projection::Perspective3D,
                topology: Topology::GothicNave4Pillars,
                physics: Physics::Se2RayCylinderLos,
                relics_per_phase: 3,
                boss_phases: 3,
                speed: 9.0,
                obstacle_radius: 1.1,
                seed: 202_691,
            },
            TemplateId::BlankSandbox => Self {
                template,
                projection: Projection::Ortho2D,
                topology: Topology::BoundedBox,
                physics: Physics::GravityThrust,
                relics_per_phase: 0,
                boss_phases: 0,
                speed: 8.0,
                obstacle_radius: 0.0,
                seed: 202_604,
            },
        }
    }

    /// Clamp all numeric configuration parameters into safe, non-degenerate ranges.
    pub fn sanitize(&mut self) {
        self.relics_per_phase = self.relics_per_phase.min(6);
        self.boss_phases = self.boss_phases.min(3);
        self.speed = if self.speed.is_finite() {
            self.speed.clamp(4.0, 20.0)
        } else {
            9.0
        };
        let min_obs = if self.topology == Topology::GothicNave4Pillars {
            0.4
        } else {
            0.0
        };
        self.obstacle_radius = if self.obstacle_radius.is_finite() {
            self.obstacle_radius.clamp(min_obs, 2.2)
        } else {
            min_obs
        };
        if self.seed == 0 {
            self.seed = 1;
        }
    }

    /// Whether the active physics primitive includes analytical ray-cylinder LOS beam firing.
    pub fn has_beam(&self) -> bool {
        self.physics == Physics::Se2RayCylinderLos
    }

    /// Compute active pillars in world coordinates for the current `(topology, obstacle_radius)`.
    pub fn pillars(&self) -> Vec<Pillar> {
        match self.topology {
            Topology::GothicNave4Pillars => {
                let r = self.obstacle_radius.clamp(0.4, 2.2);
                vec![
                    Pillar {
                        x: -4.5,
                        z: -4.5,
                        r,
                    },
                    Pillar { x: 4.5, z: -4.5, r },
                    Pillar { x: -4.5, z: 4.5, r },
                    Pillar { x: 4.5, z: 4.5, r },
                ]
            }
            Topology::BoundedBox => {
                if self.obstacle_radius >= 0.2 {
                    let r = self.obstacle_radius.clamp(0.2, 2.2);
                    vec![Pillar { x: -4.5, z: 0.0, r }, Pillar { x: 4.5, z: 0.0, r }]
                } else {
                    Vec::new()
                }
            }
            Topology::FlatTorus => {
                if self.obstacle_radius >= 0.2 {
                    let r = self.obstacle_radius.clamp(0.2, 2.2);
                    vec![
                        Pillar {
                            x: 7.5,
                            z: ARENA_HALF,
                            r,
                        },
                        Pillar {
                            x: 16.5,
                            z: ARENA_HALF,
                            r,
                        },
                    ]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Serialize `GameSpec` deterministically to JSON without external crates.
    pub fn to_json(&self) -> String {
        let pillars = self.pillars();
        let mut out = String::with_capacity(512);
        out.push_str("{\n  \"schema\": \"gamestudio-spec/v1\",\n  \"template\": ");
        push_json_str(&mut out, self.template.as_str());
        out.push_str(",\n  \"projection\": ");
        push_json_str(&mut out, self.projection.as_str());
        out.push_str(",\n  \"topology\": ");
        push_json_str(&mut out, self.topology.as_str());
        out.push_str(",\n  \"physics\": ");
        push_json_str(&mut out, self.physics.as_str());
        out.push_str(",\n  \"relics_per_phase\": ");
        push_u32(&mut out, u32::from(self.relics_per_phase));
        out.push_str(",\n  \"boss_phases\": ");
        push_u32(&mut out, u32::from(self.boss_phases));
        out.push_str(",\n  \"speed\": ");
        push_f32_fixed(&mut out, self.speed, 2);
        out.push_str(",\n  \"obstacle_radius\": ");
        push_f32_fixed(&mut out, self.obstacle_radius, 2);
        out.push_str(",\n  \"seed\": ");
        push_u64(&mut out, self.seed);
        out.push_str(",\n  \"has_beam\": ");
        out.push_str(if self.has_beam() { "true" } else { "false" });
        out.push_str(",\n  \"pillars\": [");
        for (idx, p) in pillars.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str("\n    {\"x\": ");
            push_f32_fixed(&mut out, p.x, 2);
            out.push_str(", \"z\": ");
            push_f32_fixed(&mut out, p.z, 2);
            out.push_str(", \"r\": ");
            push_f32_fixed(&mut out, p.r, 2);
            out.push('}');
        }
        if !pillars.is_empty() {
            out.push_str("\n  ");
        }
        out.push_str("]\n}\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_roundtrip_and_pillars() {
        for (attr, tpl) in [
            ("elastic_duel", TemplateId::ElasticDuel),
            ("torus_hunter", TemplateId::TorusHunter),
            ("pillar_boss_3d", TemplateId::PillarBoss3d),
            ("blank_sandbox", TemplateId::BlankSandbox),
        ] {
            assert_eq!(TemplateId::from_attr(attr), Some(tpl));
            assert_eq!(tpl.as_str(), attr);
            assert!(!tpl.label().is_empty());
            let spec = GameSpec::from_template(tpl);
            let json = spec.to_json();
            assert!(json.contains(attr));
        }
        assert_eq!(TemplateId::from_attr("nope"), None);
        assert_eq!(Projection::from_attr("ortho_2d"), Some(Projection::Ortho2D));
        assert_eq!(
            Projection::from_attr("perspective_3d"),
            Some(Projection::Perspective3D)
        );
        assert_eq!(Projection::from_attr("bad"), None);
        assert_eq!(
            Topology::from_attr("bounded_box"),
            Some(Topology::BoundedBox)
        );
        assert_eq!(Topology::from_attr("flat_torus"), Some(Topology::FlatTorus));
        assert_eq!(
            Topology::from_attr("gothic_nave"),
            Some(Topology::GothicNave4Pillars)
        );
        assert_eq!(Topology::from_attr("bad"), None);
        assert_eq!(
            Physics::from_attr("swept_elastic"),
            Some(Physics::SweptElastic)
        );
        assert_eq!(
            Physics::from_attr("gravity_thrust"),
            Some(Physics::GravityThrust)
        );
        assert_eq!(
            Physics::from_attr("se2_ray_los"),
            Some(Physics::Se2RayCylinderLos)
        );
        assert_eq!(Physics::from_attr("bad"), None);
    }

    #[test]
    fn sanitize_clamps_and_pillar_generation_works() {
        let mut s = GameSpec::from_template(TemplateId::PillarBoss3d);
        s.relics_per_phase = 99;
        s.boss_phases = 99;
        s.speed = f32::NAN;
        s.obstacle_radius = f32::INFINITY;
        s.seed = 0;
        s.sanitize();
        assert_eq!(s.relics_per_phase, 6);
        assert_eq!(s.boss_phases, 3);
        assert_eq!(s.speed, 9.0);
        assert_eq!(s.obstacle_radius, 0.4);
        assert_eq!(s.seed, 1);
        assert_eq!(s.pillars().len(), 4);

        let mut box_obs = GameSpec::from_template(TemplateId::BlankSandbox);
        box_obs.obstacle_radius = 1.0;
        assert_eq!(box_obs.pillars().len(), 2);

        let mut torus_obs = GameSpec::from_template(TemplateId::TorusHunter);
        assert!(torus_obs.pillars().is_empty());
        torus_obs.obstacle_radius = 1.0;
        assert_eq!(torus_obs.pillars().len(), 2);
        torus_obs.speed = 999.0;
        torus_obs.obstacle_radius = 999.0;
        torus_obs.sanitize();
        assert_eq!(torus_obs.speed, 20.0);
        assert_eq!(torus_obs.obstacle_radius, 2.2);
    }
}
