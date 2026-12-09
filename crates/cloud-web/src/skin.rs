//! Reusable Stage 1 lesson skin configurations and choreography state machines.
//!
//! Allows the single 3D WebGL2 `Router / Fleet` stage to be reused and customized
//! across lessons (`.jar`, `.py`, `.rs`, Databricks AI Gateway, Unity Catalog
//! Model Registry) while preserving a unified Obsidian + Amber-Gold look-dev.

use crate::math3d::{ease_in_out_cubic, Vec3};

/// Supported Stage 1 reusable lesson skins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageSkinId {
    AwsAlbJar,
    AwsAlbPython,
    AwsAlbRust,
    DatabricksAiGateway,
    UcModelRegistry,
    MlflowLineage,
    PmatTdgGate,
    AiPlayground,
    RagPipeline,
    PmatRagFusion,
    TokenizationBpe,
    LakehouseMedallion,
    DatabricksPlanes,
    DeltaLakeAcid,
    /// Neutral lab default: the load balancer itself, no backend language.
    AwsAlb,
}

/// Distinct 3D payload geometry silhouette rendered per skin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadShape {
    /// Chunky 6-sided faceted crystal capsule (Java `.jar`).
    HexPrism,
    /// Dual-colored elongated prism (Python `.py`).
    TwinRingCapsule,
    /// Sleek velocity-aligned aerodynamic dart (Rust `.rs`).
    AerodynamicChevron,
    /// Glowing segmented prompt-token block (`databricks-ai-gateway`).
    TokenBlock,
    /// Orbital `@champion` lock ring (`uc-model-registry`).
    ChampionRing,
}

/// Complete visual, typographic, and queueing parameterization for a Stage 1 skin.
#[derive(Debug, Clone, Copy)]
pub struct StageSkin {
    pub id: StageSkinId,
    pub slug: &'static str,
    pub beat_title: &'static str,
    pub core_label: &'static str,
    pub tier2_labels: [&'static str; 3],
    pub payload_tag: &'static str,
    pub payload_shape: PayloadShape,
    pub primary_color: [f32; 4],
    pub secondary_color: [f32; 4],
    pub payload_primary: [f32; 4],
    pub payload_secondary: [f32; 4],
    pub rim_tint: [f32; 3],
    pub accent_hex: &'static str,
    pub secondary_hex: &'static str,
    pub arrival_rate: f64,
    pub service_rate_per_target: f64,
    pub target_height_scale: f32,
}

const SKIN_ALIASES: &[(&[&str], StageSkinId)] = &[
    (&["aws-alb", "alb"], StageSkinId::AwsAlb),
    (&["aws-alb-jar", "jar", "java"], StageSkinId::AwsAlbJar),
    (
        &["aws-alb-python", "python", "py"],
        StageSkinId::AwsAlbPython,
    ),
    (&["aws-alb-rust", "rust", "rs"], StageSkinId::AwsAlbRust),
    (
        &["databricks-ai-gateway", "ai-gateway", "gateway"],
        StageSkinId::DatabricksAiGateway,
    ),
    (
        &["uc-model-registry", "uc", "unity-catalog", "registry"],
        StageSkinId::UcModelRegistry,
    ),
    (
        &["mlflow-lineage", "mlflow", "lineage", "tracking"],
        StageSkinId::MlflowLineage,
    ),
    (
        &["pmat-tdg-gate", "pmat-tdg", "pmat", "tdg"],
        StageSkinId::PmatTdgGate,
    ),
    (&["ai-playground", "playground"], StageSkinId::AiPlayground),
    (
        &["rag-pipeline", "rag", "ai-search"],
        StageSkinId::RagPipeline,
    ),
    (
        &["pmat-rag-fusion", "pmat-rag", "rrf"],
        StageSkinId::PmatRagFusion,
    ),
    (
        &["tokenization-bpe", "tokenization", "bpe"],
        StageSkinId::TokenizationBpe,
    ),
    (
        &["lakehouse-medallion", "lakehouse", "medallion"],
        StageSkinId::LakehouseMedallion,
    ),
    (
        &["databricks-planes", "control-plane", "compute-planes"],
        StageSkinId::DatabricksPlanes,
    ),
    (
        &["delta-lake-acid", "delta-acid", "delta-log"],
        StageSkinId::DeltaLakeAcid,
    ),
];

const SKIN_PRESETS: [StageSkin; 15] = [
    StageSkin {
        id: StageSkinId::AwsAlbJar,
        slug: "aws-alb-jar",
        beat_title: "AWS ALB · Java Microservices",
        core_label: "AWS ALB",
        tier2_labels: ["us-east-1a", "us-east-1b", "us-east-1c"],
        payload_tag: "app.jar",
        payload_shape: PayloadShape::HexPrism,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [1.0, 0.478, 0.271, 1.0],
        payload_primary: [1.0, 0.690, 0.0, 1.0],
        payload_secondary: [1.0, 0.478, 0.271, 1.0],
        rim_tint: [1.0, 0.84, 0.62],
        accent_hex: "#ffb000",
        secondary_hex: "#ff7a45",
        arrival_rate: 16.0,
        service_rate_per_target: 3.4,
        target_height_scale: 1.25,
    },
    StageSkin {
        id: StageSkinId::AwsAlbPython,
        slug: "aws-alb-python",
        beat_title: "AWS ALB · Python FastAPI Fleet",
        core_label: "AWS ALB",
        tier2_labels: ["us-east-1a", "us-east-1b", "us-east-1c"],
        payload_tag: "fastapi.py",
        payload_shape: PayloadShape::TwinRingCapsule,
        primary_color: [0.486, 0.769, 1.0, 1.0],
        secondary_color: [1.0, 0.690, 0.0, 1.0],
        payload_primary: [0.486, 0.769, 1.0, 1.0],
        payload_secondary: [1.0, 0.76, 0.18, 1.0],
        rim_tint: [0.76, 0.90, 1.0],
        accent_hex: "#7cc4ff",
        secondary_hex: "#ffb000",
        arrival_rate: 19.0,
        service_rate_per_target: 4.2,
        target_height_scale: 1.0,
    },
    StageSkin {
        id: StageSkinId::AwsAlbRust,
        slug: "aws-alb-rust",
        beat_title: "AWS ALB · Rust Axum Fleet",
        core_label: "AWS ALB",
        tier2_labels: ["us-east-1a", "us-east-1b", "us-east-1c"],
        payload_tag: "axum.rs",
        payload_shape: PayloadShape::AerodynamicChevron,
        primary_color: [1.0, 0.624, 0.110, 1.0],
        secondary_color: [0.420, 0.851, 0.408, 1.0],
        payload_primary: [1.0, 0.690, 0.0, 1.0],
        payload_secondary: [0.420, 0.851, 0.408, 1.0],
        rim_tint: [1.0, 0.86, 0.64],
        accent_hex: "#ff9f1c",
        secondary_hex: "#6bd968",
        arrival_rate: 28.0,
        service_rate_per_target: 11.0,
        target_height_scale: 0.68,
    },
    StageSkin {
        id: StageSkinId::DatabricksAiGateway,
        slug: "databricks-ai-gateway",
        beat_title: "Databricks AI Gateway",
        core_label: "AI Gateway",
        tier2_labels: ["Rate Limit", "Guardrails", "Usage Log"],
        payload_tag: "prompt · tok",
        payload_shape: PayloadShape::TokenBlock,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [0.420, 0.851, 0.408, 1.0],
        payload_primary: [1.0, 0.78, 0.25, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [1.0, 0.88, 0.68],
        accent_hex: "#ffb000",
        secondary_hex: "#6bd968",
        arrival_rate: 22.0,
        service_rate_per_target: 5.5,
        target_height_scale: 0.95,
    },
    StageSkin {
        id: StageSkinId::UcModelRegistry,
        slug: "uc-model-registry",
        beat_title: "Unity Catalog Model Registry",
        core_label: "main.ml.fare_model",
        tier2_labels: ["v1 · retired", "v2 · @champion", "v3 · @challenger"],
        payload_tag: "@champion",
        payload_shape: PayloadShape::ChampionRing,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [0.486, 0.769, 1.0, 1.0],
        payload_primary: [1.0, 0.690, 0.0, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [0.92, 0.88, 0.74],
        accent_hex: "#ffb000",
        secondary_hex: "#7cc4ff",
        arrival_rate: 18.0,
        service_rate_per_target: 5.0,
        target_height_scale: 0.90,
    },
    StageSkin {
        id: StageSkinId::MlflowLineage,
        slug: "mlflow-lineage",
        beat_title: "MLflow Experiment Lineage",
        core_label: "MLflow Tracking",
        tier2_labels: ["Delta Datasets", "Feature Pipeline", "Trained Models"],
        payload_tag: "run · trace",
        payload_shape: PayloadShape::TokenBlock,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [0.486, 0.769, 1.0, 1.0],
        payload_primary: [1.0, 0.78, 0.25, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [0.88, 0.92, 1.0],
        accent_hex: "#ffb000",
        secondary_hex: "#7cc4ff",
        arrival_rate: 20.0,
        service_rate_per_target: 5.2,
        target_height_scale: 0.92,
    },
    StageSkin {
        id: StageSkinId::PmatTdgGate,
        slug: "pmat-tdg-gate",
        beat_title: "PMAT TDG Quality Gate",
        core_label: "PMAT TDG Gate",
        tier2_labels: ["Complexity", "Coverage", "SATD = 0"],
        payload_tag: "TDG A+",
        payload_shape: PayloadShape::AerodynamicChevron,
        primary_color: [0.420, 0.851, 0.408, 1.0],
        secondary_color: [1.0, 0.690, 0.0, 1.0],
        payload_primary: [0.420, 0.851, 0.408, 1.0],
        payload_secondary: [1.0, 0.690, 0.0, 1.0],
        rim_tint: [0.80, 1.0, 0.82],
        accent_hex: "#6bd968",
        secondary_hex: "#ffb000",
        arrival_rate: 24.0,
        service_rate_per_target: 8.0,
        target_height_scale: 0.82,
    },
    StageSkin {
        id: StageSkinId::AiPlayground,
        slug: "ai-playground",
        beat_title: "Databricks AI Playground",
        core_label: "AI Playground",
        tier2_labels: ["Model Compare", "System Prompt", "UC Tools"],
        payload_tag: "prompt · tool",
        payload_shape: PayloadShape::TokenBlock,
        primary_color: [0.486, 0.769, 1.0, 1.0],
        secondary_color: [1.0, 0.690, 0.0, 1.0],
        payload_primary: [0.486, 0.769, 1.0, 1.0],
        payload_secondary: [1.0, 0.78, 0.25, 1.0],
        rim_tint: [0.78, 0.92, 1.0],
        accent_hex: "#7cc4ff",
        secondary_hex: "#ffb000",
        arrival_rate: 20.0,
        service_rate_per_target: 5.5,
        target_height_scale: 0.92,
    },
    StageSkin {
        id: StageSkinId::RagPipeline,
        slug: "rag-pipeline",
        beat_title: "Databricks RAG Pipeline",
        core_label: "RAG Orchestrator",
        tier2_labels: ["LLM Grounding", "Chunk & Embed", "AI Search L2"],
        payload_tag: "vec · chunk",
        payload_shape: PayloadShape::HexPrism,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [0.486, 0.769, 1.0, 1.0],
        payload_primary: [1.0, 0.690, 0.0, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [1.0, 0.88, 0.70],
        accent_hex: "#ffb000",
        secondary_hex: "#7cc4ff",
        arrival_rate: 19.0,
        service_rate_per_target: 4.8,
        target_height_scale: 0.96,
    },
    StageSkin {
        id: StageSkinId::PmatRagFusion,
        slug: "pmat-rag-fusion",
        beat_title: "PMAT-RAG Hybrid Fusion",
        core_label: "RRF Fusion Core",
        tier2_labels: ["TDG Weight", "Code AST", "Git History"],
        payload_tag: "RRF · AST",
        payload_shape: PayloadShape::AerodynamicChevron,
        primary_color: [0.420, 0.851, 0.408, 1.0],
        secondary_color: [0.486, 0.769, 1.0, 1.0],
        payload_primary: [1.0, 0.690, 0.0, 1.0],
        payload_secondary: [0.420, 0.851, 0.408, 1.0],
        rim_tint: [0.80, 0.98, 0.86],
        accent_hex: "#6bd968",
        secondary_hex: "#7cc4ff",
        arrival_rate: 25.0,
        service_rate_per_target: 8.5,
        target_height_scale: 0.84,
    },
    StageSkin {
        id: StageSkinId::TokenizationBpe,
        slug: "tokenization-bpe",
        beat_title: "BPE Tokenization Pipeline",
        core_label: "BPE Tokenizer",
        tier2_labels: ["Vocab IDs", "Byte Pairs", "Merge Table"],
        payload_tag: "subword · id",
        payload_shape: PayloadShape::TokenBlock,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [1.0, 0.478, 0.271, 1.0],
        payload_primary: [1.0, 0.78, 0.25, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [1.0, 0.86, 0.68],
        accent_hex: "#ffb000",
        secondary_hex: "#ff7a45",
        arrival_rate: 23.0,
        service_rate_per_target: 6.2,
        target_height_scale: 0.88,
    },
    StageSkin {
        id: StageSkinId::LakehouseMedallion,
        slug: "lakehouse-medallion",
        beat_title: "Lakehouse Medallion Architecture",
        core_label: "Delta Lakehouse",
        tier2_labels: ["Gold Curated", "Bronze Raw", "Silver Clean"],
        payload_tag: "parquet · acid",
        payload_shape: PayloadShape::HexPrism,
        primary_color: [1.0, 0.690, 0.0, 1.0],
        secondary_color: [0.486, 0.769, 1.0, 1.0],
        payload_primary: [1.0, 0.78, 0.25, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [1.0, 0.88, 0.68],
        accent_hex: "#ffb000",
        secondary_hex: "#7cc4ff",
        arrival_rate: 20.0,
        service_rate_per_target: 5.5,
        target_height_scale: 0.94,
    },
    StageSkin {
        id: StageSkinId::DatabricksPlanes,
        slug: "databricks-planes",
        beat_title: "Databricks Control & Compute Planes",
        core_label: "Control Plane",
        tier2_labels: ["Cloud Storage", "Classic Compute", "Serverless"],
        payload_tag: "job · cluster",
        payload_shape: PayloadShape::TwinRingCapsule,
        primary_color: [0.486, 0.769, 1.0, 1.0],
        secondary_color: [0.420, 0.851, 0.408, 1.0],
        payload_primary: [0.486, 0.769, 1.0, 1.0],
        payload_secondary: [1.0, 0.690, 0.0, 1.0],
        rim_tint: [0.80, 0.94, 1.0],
        accent_hex: "#7cc4ff",
        secondary_hex: "#6bd968",
        arrival_rate: 21.0,
        service_rate_per_target: 6.0,
        target_height_scale: 0.90,
    },
    StageSkin {
        id: StageSkinId::DeltaLakeAcid,
        slug: "delta-lake-acid",
        beat_title: "Delta Lake ACID Transactions",
        core_label: "_delta_log",
        tier2_labels: ["Schema Guard", "Atomic Commit", "MVCC Isolation"],
        payload_tag: "txn · commit",
        payload_shape: PayloadShape::AerodynamicChevron,
        primary_color: [0.420, 0.851, 0.408, 1.0],
        secondary_color: [1.0, 0.690, 0.0, 1.0],
        payload_primary: [0.420, 0.851, 0.408, 1.0],
        payload_secondary: [0.486, 0.769, 1.0, 1.0],
        rim_tint: [0.82, 1.0, 0.88],
        accent_hex: "#6bd968",
        secondary_hex: "#ffb000",
        arrival_rate: 24.0,
        service_rate_per_target: 7.5,
        target_height_scale: 0.86,
    },
    StageSkin {
        id: StageSkinId::AwsAlb,
        slug: "aws-alb",
        beat_title: "AWS ALB · Multi-AZ",
        core_label: "AWS ALB",
        tier2_labels: ["us-east-1a", "us-east-1b", "us-east-1c"],
        payload_tag: "request",
        payload_shape: PayloadShape::AerodynamicChevron,
        primary_color: [1.0, 0.624, 0.110, 1.0],
        secondary_color: [0.420, 0.851, 0.408, 1.0],
        payload_primary: [1.0, 0.690, 0.0, 1.0],
        payload_secondary: [0.420, 0.851, 0.408, 1.0],
        rim_tint: [1.0, 0.86, 0.64],
        accent_hex: "#ff9f1c",
        secondary_hex: "#6bd968",
        arrival_rate: 18.0,
        service_rate_per_target: 4.5,
        target_height_scale: 0.85,
    },
];

impl StageSkin {
    /// Parses a URL query value (`?skin=...`) into a canonical [`StageSkin`].
    #[must_use]
    pub fn from_query(raw: &str) -> Self {
        let key = raw.trim().to_ascii_lowercase();
        let id = SKIN_ALIASES
            .iter()
            .find_map(|(names, skin_id)| names.contains(&key.as_str()).then_some(*skin_id))
            .unwrap_or(StageSkinId::AwsAlb);
        Self::for_id(id)
    }

    /// Returns the curated Pixar look-dev skin preset for `id`.
    #[must_use]
    pub const fn for_id(id: StageSkinId) -> Self {
        SKIN_PRESETS[id as usize]
    }

    /// Formats the spotlight metric pill text for the current simulation telemetry.
    #[must_use]
    pub fn format_spotlight(&self, p99_ms: f64, rps: f64, promo: &ChampionPromotion) -> String {
        match self.id {
            // Every number is the simulation's own measurement, as in the page readouts.
            StageSkinId::AwsAlb => format!("p99 {p99_ms:.0} ms"),
            StageSkinId::AwsAlbJar | StageSkinId::AwsAlbPython | StageSkinId::AwsAlbRust => {
                format!("{} · p99 {p99_ms:.0} ms", self.payload_tag)
            }
            StageSkinId::DatabricksAiGateway => format!("{rps:.1} req/s · guardrails"),
            StageSkinId::UcModelRegistry => format_uc_spotlight(promo),
            _ => static_spotlight(self.id).to_string(),
        }
    }

    /// Returns dynamic Tier-2 labels accounting for live `@champion` promotion state.
    #[must_use]
    pub fn effective_tier2_labels(&self, promo: &ChampionPromotion) -> [&'static str; 3] {
        if self.id == StageSkinId::UcModelRegistry && promo.target_az == 2 && promo.progress >= 0.85
        {
            ["v1 · retired", "v2 · prior", "v3 · @champion"]
        } else {
            self.tier2_labels
        }
    }
}

const STATIC_SPOTLIGHTS: &[(StageSkinId, &str)] = &[
    (StageSkinId::MlflowLineage, "runs · params · metrics"),
    (StageSkinId::PmatTdgGate, "complexity · coverage · SATD"),
    (StageSkinId::AiPlayground, "side-by-side · UC tools"),
    (StageSkinId::RagPipeline, "L2 dist · 1/(1+d^2)"),
    (StageSkinId::PmatRagFusion, "reciprocal rank fusion"),
    (StageSkinId::TokenizationBpe, "Llama 2 32K · Llama 3 128K"),
    (
        StageSkinId::LakehouseMedallion,
        "ACID · Schema · Open Parquet",
    ),
    (StageSkinId::DatabricksPlanes, "AWS · Azure · GCP"),
    (StageSkinId::DeltaLakeAcid, "Delta Default · Time Travel"),
];

fn static_spotlight(id: StageSkinId) -> &'static str {
    STATIC_SPOTLIGHTS
        .iter()
        .find_map(|&(skin, label)| (skin == id).then_some(label))
        .unwrap_or("Delta Default · Time Travel")
}

fn format_uc_spotlight(promo: &ChampionPromotion) -> String {
    if promo.target_az == 2 && promo.progress >= 0.99 {
        "@champion -> v3".to_string()
    } else if promo.in_flight() {
        "Promoting @champion -> v3".to_string()
    } else {
        "@champion -> v2".to_string()
    }
}

impl Default for StageSkin {
    fn default() -> Self {
        Self::for_id(StageSkinId::AwsAlb)
    }
}

/// Deterministic choreography state for `uc-model-registry` `@champion` alias promotion.
#[derive(Debug, Clone, Copy)]
pub struct ChampionPromotion {
    pub source_az: usize,
    pub target_az: usize,
    /// `0.0` at start of anticipation, `1.0` once locked onto `target_az`.
    pub progress: f32,
    pub elapsed_s: f32,
    pub active: bool,
    pub lock_flash: f32,
}

impl ChampionPromotion {
    /// Anticipation lift duration before horizontal arc begins (180ms).
    pub const ANTICIPATION_S: f32 = 0.18;
    /// Smooth cubic-eased arc duration (`380ms`).
    pub const ARC_S: f32 = 0.38;
    /// Lock-in specular flash decay (`0.16s`, ~4–5 frames @ 30fps).
    pub const FLASH_S: f32 = 0.16;

    /// Initial steady state: `@champion` rests on `v2` (AZ index 1).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            source_az: 1,
            target_az: 1,
            progress: 1.0,
            elapsed_s: 0.0,
            active: false,
            lock_flash: 0.0,
        }
    }

    /// Triggers promotion of `@champion` from `v2` (index 1) to `v3` (index 2).
    pub fn trigger_promote(&mut self) {
        self.source_az = 1;
        self.target_az = 2;
        self.progress = 0.0;
        self.elapsed_s = 0.0;
        self.active = true;
        self.lock_flash = 0.0;
    }

    /// Returns `true` while the ring is mid-anticipation or mid-arc.
    #[must_use]
    pub fn in_flight(&self) -> bool {
        self.active && self.progress < 1.0
    }

    /// Advances the promotion curve by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.active {
            self.elapsed_s += dt;
            let total = Self::ANTICIPATION_S + Self::ARC_S;
            if self.elapsed_s <= Self::ANTICIPATION_S {
                self.progress = 0.0;
            } else if self.elapsed_s < total {
                let raw = (self.elapsed_s - Self::ANTICIPATION_S) / Self::ARC_S;
                self.progress = ease_in_out_cubic(raw);
            } else {
                self.progress = 1.0;
                self.active = false;
                self.lock_flash = 1.0;
            }
        } else if self.lock_flash > 0.0 {
            self.lock_flash = (self.lock_flash - dt / Self::FLASH_S).max(0.0);
        }
    }

    /// Computes the world-space position of the glowing `@champion` orbital ring.
    #[must_use]
    pub fn ring_world_pos(&self, az_positions: [Vec3; 3]) -> Vec3 {
        let from = az_positions[self.source_az.min(2)];
        let to = az_positions[self.target_az.min(2)];
        if self.active && self.elapsed_s <= Self::ANTICIPATION_S {
            let lift_t = (self.elapsed_s / Self::ANTICIPATION_S).clamp(0.0, 1.0);
            let lift = 0.28 * ease_in_out_cubic(lift_t);
            return from + Vec3::new(0.0, lift, 0.0);
        }
        let base = from.lerp(to, self.progress);
        let arc_h = if self.in_flight() {
            0.28 + 0.85 * (self.progress * std::f32::consts::PI).sin()
        } else {
            0.0
        };
        base + Vec3::new(0.0, arc_h, 0.0)
    }
}

impl Default for ChampionPromotion {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_query_parses_every_preset_and_fallback() {
        assert_eq!(
            StageSkin::from_query("aws-alb-jar").id,
            StageSkinId::AwsAlbJar
        );
        assert_eq!(StageSkin::from_query("JAR").id, StageSkinId::AwsAlbJar);
        assert_eq!(
            StageSkin::from_query("aws-alb-python").id,
            StageSkinId::AwsAlbPython
        );
        assert_eq!(StageSkin::from_query("py").id, StageSkinId::AwsAlbPython);
        assert_eq!(
            StageSkin::from_query("aws-alb-rust").id,
            StageSkinId::AwsAlbRust
        );
        assert_eq!(
            StageSkin::from_query("databricks-ai-gateway").id,
            StageSkinId::DatabricksAiGateway
        );
        assert_eq!(
            StageSkin::from_query("uc-model-registry").id,
            StageSkinId::UcModelRegistry
        );
        assert_eq!(
            StageSkin::from_query("mlflow-lineage").id,
            StageSkinId::MlflowLineage
        );
        assert_eq!(
            StageSkin::from_query("pmat-tdg-gate").id,
            StageSkinId::PmatTdgGate
        );
        assert_eq!(
            StageSkin::from_query("ai-playground").id,
            StageSkinId::AiPlayground
        );
        assert_eq!(
            StageSkin::from_query("rag-pipeline").id,
            StageSkinId::RagPipeline
        );
        assert_eq!(
            StageSkin::from_query("pmat-rag-fusion").id,
            StageSkinId::PmatRagFusion
        );
        assert_eq!(
            StageSkin::from_query("tokenization-bpe").id,
            StageSkinId::TokenizationBpe
        );
        assert_eq!(
            StageSkin::from_query("lakehouse-medallion").id,
            StageSkinId::LakehouseMedallion
        );
        assert_eq!(
            StageSkin::from_query("databricks-planes").id,
            StageSkinId::DatabricksPlanes
        );
        assert_eq!(
            StageSkin::from_query("delta-lake-acid").id,
            StageSkinId::DeltaLakeAcid
        );
        assert_eq!(StageSkin::from_query("rust").id, StageSkinId::AwsAlbRust);
        assert_eq!(StageSkin::from_query("alb").id, StageSkinId::AwsAlb);
        assert_eq!(StageSkin::from_query("unknown").id, StageSkinId::AwsAlb);
        assert_eq!(StageSkin::default().id, StageSkinId::AwsAlb);
        for (idx, preset) in SKIN_PRESETS.iter().enumerate() {
            assert_eq!(preset.id as usize, idx, "{} is out of order", preset.slug);
            assert_eq!(StageSkin::from_query(preset.slug).id, preset.id);
        }
    }

    #[test]
    fn spotlight_and_labels_cover_every_skin_and_promotion_phase() {
        let mut promo = ChampionPromotion::default();
        assert!(!promo.in_flight());
        // Spotlight numbers are the measured inputs, never scaled or clamped.
        assert_eq!(
            StageSkin::default().format_spotlight(812.4, 18.0, &promo),
            "p99 812 ms"
        );
        assert_eq!(
            StageSkin::for_id(StageSkinId::AwsAlbJar).format_spotlight(812.4, 16.0, &promo),
            "app.jar · p99 812 ms"
        );
        assert!(StageSkin::for_id(StageSkinId::AwsAlbPython)
            .format_spotlight(34.0, 19.0, &promo)
            .contains("fastapi.py"));
        assert!(StageSkin::for_id(StageSkinId::AwsAlbRust)
            .format_spotlight(24.0, 28.0, &promo)
            .contains("axum.rs"));
        assert!(StageSkin::for_id(StageSkinId::DatabricksAiGateway)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("20.0 req/s"));
        assert!(StageSkin::for_id(StageSkinId::MlflowLineage)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("params"));
        assert!(StageSkin::for_id(StageSkinId::PmatTdgGate)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("coverage"));
        assert!(StageSkin::for_id(StageSkinId::AiPlayground)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("UC tools"));
        assert!(StageSkin::for_id(StageSkinId::RagPipeline)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("1/(1+d^2)"));
        assert!(StageSkin::for_id(StageSkinId::PmatRagFusion)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("rank fusion"));
        assert!(StageSkin::for_id(StageSkinId::TokenizationBpe)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("128K"));
        assert!(StageSkin::for_id(StageSkinId::LakehouseMedallion)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("Open Parquet"));
        assert!(StageSkin::for_id(StageSkinId::DatabricksPlanes)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("AWS"));
        assert!(StageSkin::for_id(StageSkinId::DeltaLakeAcid)
            .format_spotlight(20.0, 20.0, &promo)
            .contains("Time Travel"));

        let uc = StageSkin::for_id(StageSkinId::UcModelRegistry);
        assert_eq!(uc.format_spotlight(20.0, 18.0, &promo), "@champion -> v2");
        assert_eq!(uc.effective_tier2_labels(&promo)[1], "v2 · @champion");

        let positions = [
            Vec3::new(2.0, 0.35, 0.0),
            Vec3::new(-1.0, 0.35, 2.0),
            Vec3::new(-1.0, 0.35, -2.0),
        ];
        let rest_pos = promo.ring_world_pos(positions);
        assert!((rest_pos.y - 0.35).abs() < 1e-5);

        promo.trigger_promote();
        assert!(promo.in_flight());
        assert_eq!(
            uc.format_spotlight(20.0, 18.0, &promo),
            "Promoting @champion -> v3"
        );
        promo.step(f32::NAN);
        promo.step(-0.1);
        promo.step(0.10);
        let lift_pos = promo.ring_world_pos(positions);
        assert!(lift_pos.y > 0.35);

        promo.step(0.25);
        let arc_pos = promo.ring_world_pos(positions);
        assert!(arc_pos.y > 0.65);

        promo.step(0.30);
        assert!(!promo.in_flight());
        assert!(promo.lock_flash > 0.0);
        assert_eq!(uc.format_spotlight(20.0, 18.0, &promo), "@champion -> v3");
        assert_eq!(uc.effective_tier2_labels(&promo)[2], "v3 · @champion");

        promo.step(0.25);
        assert_eq!(promo.lock_flash, 0.0);
        promo.step(0.10);
        assert_eq!(promo.lock_flash, 0.0);
    }
}
