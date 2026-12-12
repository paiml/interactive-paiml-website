//! `mlops-web`: Live browser WASM adapter for the GPU Silicon & Memory Theater.

#![forbid(unsafe_code)]

pub mod scene;

#[cfg(target_arch = "wasm32")]
mod dom;

use mlops_core::{
    compute_distributed_plan, compute_eval_leakage, compute_feature_store,
    compute_inference_roofline, compute_training_vram, find_gpu, find_model, parse_hf_config_json,
    ActivationCheckpoint, MlopsPreFlightSim, OptimizerKind, QuantFormat, ShardingMode, TrainMethod,
};
use scene::{build_mlops_scene, DrawOp};
use sim_contract_core::{
    decode_url, digest_hex, encode_url_or_file, sha256_hex, EncodedState, SimProduct,
};

/// Five curated LLM Pre-Flight calibration scenarios.
pub const MLOPS_SCENARIOS: &[(&str, &str)] = &[
    ("qwen7b-qlora", "Qwen2.5-7B QLoRA on A100"),
    ("qwen7b-fullft-oom", "7B Full FT OOM on 1xA100"),
    ("qwen32b-q4km", "Qwen2.5-32B Q4_K_M + FP8 KV"),
    ("deepseek-v3-mla", "DeepSeek-V3 MoE+MLA on B200"),
    ("llama70b-fsdp8", "Llama-3.1-70B 8xH100 FSDP"),
];

/// Pre-flight settings of one scenario.
struct ScenarioSpec {
    model: &'static str,
    gpu: &'static str,
    method: &'static str,
    quant: &'static str,
    sharding: &'static str,
    dp: usize,
    pp: usize,
    micro_batch_size: usize,
    seq_len: usize,
}

/// Settings for each `MLOPS_SCENARIOS` entry, in the same order.
const SCENARIO_SPECS: [ScenarioSpec; 5] = [
    ScenarioSpec {
        model: "qwen2.5-7b",
        gpu: "a100-80gb",
        method: "qlora",
        quant: "q4_k_m",
        sharding: "zero3",
        dp: 1,
        pp: 1,
        micro_batch_size: 4,
        seq_len: 4096,
    },
    ScenarioSpec {
        model: "qwen2.5-7b",
        gpu: "a100-80gb",
        method: "full-ft",
        quant: "bf16",
        sharding: "none",
        dp: 1,
        pp: 1,
        micro_batch_size: 4,
        seq_len: 4096,
    },
    ScenarioSpec {
        model: "qwen2.5-32b",
        gpu: "a100-80gb",
        method: "qlora",
        quant: "q4_k_m",
        sharding: "zero3",
        dp: 1,
        pp: 1,
        micro_batch_size: 4,
        seq_len: 32_768,
    },
    ScenarioSpec {
        model: "deepseek-v3",
        gpu: "b200-192gb",
        method: "qlora",
        quant: "fp8",
        sharding: "zero3",
        dp: 8,
        pp: 2,
        micro_batch_size: 2,
        seq_len: 8192,
    },
    ScenarioSpec {
        model: "llama-3.1-70b",
        gpu: "h100-80gb",
        method: "lora",
        quant: "fp8",
        sharding: "zero3",
        dp: 8,
        pp: 2,
        micro_batch_size: 2,
        seq_len: 8192,
    },
];

/// Normalize HF badge short aliases (e.g. `qwen25-7b`) to canonical preset IDs (`qwen2.5-7b`).
#[must_use]
pub fn normalize_model_alias(id: &str) -> &str {
    const ALIASES: [(&str, &str); 7] = [
        ("qwen25-7b", "qwen2.5-7b"),
        ("qwen25-32b", "qwen2.5-32b"),
        ("qwen25-72b", "qwen2.5-72b"),
        ("llama31-8b", "llama-3.1-8b"),
        ("llama31-70b", "llama-3.1-70b"),
        ("mistral7b", "mistral-7b-v0.3"),
        ("gemma2-9b", "gemma-2-9b"),
    ];
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == id)
        .map_or(id, |(_, canonical)| canonical)
}

/// Pure-Rust interactive state controller for the GPU Silicon & Memory Theater.
#[derive(Clone, Debug)]
pub struct MlopsApp {
    pub sim: MlopsPreFlightSim,
    pub playing: bool,
    pub anim_t: f64,
    pub steps: u64,
    pub scenario_idx: usize,
    pub export_kind: String,
    pub hf_status: String,
    pub damped_hbm: [f64; 4],
}

impl MlopsApp {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let sim = MlopsPreFlightSim::new(seed);
        let snap = sim.snapshot();
        Self {
            damped_hbm: [
                snap.hbm_weights_ratio,
                snap.hbm_opt_grad_ratio,
                snap.hbm_kv_or_act_ratio,
                snap.hbm_workspace_ratio,
            ],
            sim,
            playing: true,
            anim_t: 0.0,
            steps: 0,
            scenario_idx: 0,
            export_kind: "accelerate".into(),
            hf_status: "Ready: paste Hugging Face config.json to inspect custom models.".into(),
        }
    }

    fn damp_hbm(&mut self, alpha: f64) {
        let snap = self.sim.snapshot();
        let target = [
            snap.hbm_weights_ratio,
            snap.hbm_opt_grad_ratio,
            snap.hbm_kv_or_act_ratio,
            snap.hbm_workspace_ratio,
        ];
        let a = alpha.clamp(0.05, 1.0);
        for i in 0..4 {
            self.damped_hbm[i] += (target[i] - self.damped_hbm[i]) * a;
        }
    }

    pub fn apply_scenario(&mut self, idx: usize) {
        self.scenario_idx = idx % MLOPS_SCENARIOS.len();
        let s = &SCENARIO_SPECS[self.scenario_idx];
        self.set_model(s.model);
        self.set_gpu(s.gpu);
        self.set_method(s.method);
        self.set_quant(s.quant);
        self.set_sharding(s.sharding);
        self.sim.dist_cfg.dp = s.dp;
        self.sim.dist_cfg.pp = s.pp;
        self.sim.train_cfg.micro_batch_size = s.micro_batch_size;
        self.sim.train_cfg.seq_len = s.seq_len;
        self.sim.infer_cfg.seq_len = s.seq_len;
        self.steps += 1;
    }

    pub fn cycle_scenario(&mut self) {
        self.apply_scenario(self.scenario_idx + 1);
    }

    #[must_use]
    pub fn scenario_label(&self) -> String {
        let (slug, _) = MLOPS_SCENARIOS[self.scenario_idx % MLOPS_SCENARIOS.len()];
        format!("Scenario: {slug}")
    }

    pub fn set_model(&mut self, id: &str) {
        if let Some(m) = find_model(normalize_model_alias(id)) {
            self.sim.model = m;
            self.steps += 1;
        }
    }

    pub fn set_gpu(&mut self, id: &str) {
        if let Some(g) = find_gpu(id) {
            self.sim.gpu = g;
            self.steps += 1;
        }
    }

    pub fn set_method(&mut self, method: &str) {
        match method {
            "full-ft" => {
                self.sim.train_cfg.method = TrainMethod::FullFt;
                self.sim.train_cfg.optimizer = OptimizerKind::AdamW { fp32_grads: false };
                self.sim.train_cfg.checkpoint = ActivationCheckpoint::Selective;
                self.sim.train_cfg.chunked_ce = false;
            }
            "lora" => {
                self.sim.train_cfg.method = TrainMethod::LoRa {
                    rank: 16,
                    target_all_linear: true,
                };
                self.sim.train_cfg.optimizer = OptimizerKind::AdamW { fp32_grads: false };
                self.sim.train_cfg.checkpoint = ActivationCheckpoint::Full;
                self.sim.train_cfg.chunked_ce = true;
            }
            "dpo" => {
                self.sim.train_cfg.method = TrainMethod::Dpo {
                    rank: 16,
                    use_lora_ref_disable: true,
                };
                self.sim.train_cfg.optimizer = OptimizerKind::AdamW8Bit;
                self.sim.train_cfg.checkpoint = ActivationCheckpoint::Full;
                self.sim.train_cfg.chunked_ce = true;
            }
            _ => {
                self.sim.train_cfg.method = TrainMethod::QLoRa {
                    rank: 16,
                    target_all_linear: true,
                    double_quant: true,
                };
                self.sim.train_cfg.optimizer = OptimizerKind::AdamW8Bit;
                self.sim.train_cfg.checkpoint = ActivationCheckpoint::Full;
                self.sim.train_cfg.chunked_ce = true;
            }
        }
        self.steps += 1;
    }

    pub fn set_quant(&mut self, quant: &str) {
        self.sim.infer_cfg.weight_quant = match quant {
            "bf16" => QuantFormat::Bf16,
            "fp8" => QuantFormat::Fp8,
            "q8_0" => QuantFormat::Q8_0,
            "iq4_xs" => QuantFormat::Iq4Xs,
            _ => QuantFormat::Q4KM,
        };
        self.steps += 1;
    }

    pub fn set_sharding(&mut self, shard: &str) {
        self.sim.dist_cfg.sharding = match shard {
            "none" => ShardingMode::None,
            "zero1" => ShardingMode::Zero1,
            "zero2" => ShardingMode::Zero2,
            _ => ShardingMode::Zero3Fsdp,
        };
        self.steps += 1;
    }

    pub fn set_batch(&mut self, batch: usize) {
        let b = batch.clamp(1, 64);
        self.sim.train_cfg.micro_batch_size = b;
        self.sim.infer_cfg.batch_size = b;
        self.steps += 1;
    }

    pub fn set_seq_len(&mut self, seq: usize) {
        let s = seq.clamp(512, 131_072);
        self.sim.train_cfg.seq_len = s;
        self.sim.infer_cfg.seq_len = s;
        self.steps += 1;
    }

    pub fn set_dp(&mut self, dp: usize) {
        self.sim.dist_cfg.dp = dp.clamp(1, 64);
        self.steps += 1;
    }

    /// Ingest a pasted Hugging Face `config.json` string into the active model.
    pub fn ingest_hf_json(&mut self, json: &str) -> Result<String, String> {
        let spec = parse_hf_config_json(json)?;
        let msg = format!(
            "Loaded {} ({:.2}B total / {:.2}B active, L={}, H={}, V={})",
            spec.display_name,
            spec.total_params_b,
            spec.active_params_b,
            spec.num_layers,
            spec.hidden_size,
            spec.vocab_size
        );
        self.sim.model = spec;
        self.hf_status = msg.clone();
        self.steps += 1;
        Ok(msg)
    }

    /// Summarize Classic MLOps Pre-Flight checks: Evaluation Leakage Lab & Feature Store Skew/Fan-out.
    #[must_use]
    pub fn classic_preflight_summary(&self) -> String {
        let leak = compute_eval_leakage(0.76, 12_000, 50_000, 0.20, 0.35, 0.70);
        let fstore =
            compute_feature_store(10_000_000, 64, 8, 2, 16.0, 6.0, 0.05, 8, 2.0, 12.0, 0.95);
        format!(
            concat!(
                "# Classic MLOps Pre-Flight Diagnostics\n",
                "## Evaluation Leakage & Temporal Split Lab\n",
                "leaky_val_auc:     {:.4}\n",
                "honest_prod_auc:   {:.4}\n",
                "optimism_bias:     +{:.4} ({})\n",
                "target_leak_gain:  +{:.4}\n\n",
                "## Feature Store Online/Offline Skew & Cache Budget\n",
                "online_ram_gib:    {:.2} GiB (exceeds_16GiB={})\n",
                "ttl_staleness_err: {:.3} (freshness={:.3})\n",
                "fanout_p99_breach: {:.2}% across K=8 groups\n",
                "hydrated_p99_ms:   {:.2} ms\n"
            ),
            leak.leaky_val_auc,
            leak.honest_prod_auc,
            leak.optimism_bias,
            leak.leakage_severity,
            leak.effective_target_leak_gain,
            fstore.online_ram_gib,
            fstore.exceeds_ram_budget,
            fstore.ttl_staleness_error,
            fstore.freshness_score,
            fstore.fanout_p99_breach_prob * 100.0,
            fstore.hydrated_p99_ms,
        )
    }

    /// Generate one of the actionable Run Pack / Classic MLOps export artifacts from current state.
    #[must_use]
    pub fn export_artifact(&self, kind: &str) -> String {
        let pack = self.sim.export_run_pack();
        match kind {
            "trl" => pack.trl_sft_python,
            "vllm" => pack.vllm_serve_cmd,
            "entrenar" => pack.entrenar_apr_toml,
            "k8s" => pack.k8s_gpu_job_yaml,
            _ => self.export_report(kind, pack.finops_receipt_md, pack.accelerate_config_yaml),
        }
    }

    fn export_report(&self, kind: &str, receipt: String, accelerate: String) -> String {
        match kind {
            "receipt" => receipt,
            "classic" => self.classic_preflight_summary(),
            _ => accelerate,
        }
    }

    /// Parse browser URL query string (`?model=qwen25-7b&quant=q4_k_m&gpu=a100-80gb&method=qlora&sharding=zero3`).
    pub fn apply_query_string(&mut self, query: &str) {
        let trimmed = query.trim().trim_start_matches('?');
        if !trimmed.is_empty() {
            self.apply_params(trimmed);
            self.damp_hbm(1.0);
        }
    }

    #[must_use]
    pub fn current_method_slug(&self) -> &'static str {
        match self.sim.train_cfg.method {
            TrainMethod::FullFt => "full-ft",
            TrainMethod::LoRa { .. } => "lora",
            TrainMethod::Dpo { .. } | TrainMethod::Grpo { .. } => "dpo",
            TrainMethod::QLoRa { .. } => "qlora",
        }
    }

    #[must_use]
    pub fn current_quant_slug(&self) -> &'static str {
        match self.sim.infer_cfg.weight_quant {
            QuantFormat::Bf16 | QuantFormat::F16 => "bf16",
            QuantFormat::Fp8 => "fp8",
            QuantFormat::Q8_0 => "q8_0",
            QuantFormat::Iq4Xs => "iq4_xs",
            _ => "q4_k_m",
        }
    }

    #[must_use]
    pub fn current_sharding_slug(&self) -> &'static str {
        match self.sim.dist_cfg.sharding {
            ShardingMode::None => "none",
            ShardingMode::Zero1 => "zero1",
            ShardingMode::Zero2 => "zero2",
            ShardingMode::Zero3Fsdp => "zero3",
        }
    }

    pub fn reset(&mut self) {
        let seed = self.sim.seed;
        *self = Self::new(seed);
    }

    pub fn step_deterministic(&mut self, dt_s: f64) {
        let dt = dt_s.clamp(0.0, 0.25);
        self.anim_t += dt;
        self.sim.step_tick(dt);
        self.damp_hbm(1.0 - (-10.0 * dt).exp());
        self.steps += 1;
    }

    pub fn step_to(&mut self, t_s: f64) {
        self.reset();
        let ticks = (t_s.max(0.0) * 60.0).round() as usize;
        for _ in 0..ticks.min(1800) {
            self.step_deterministic(1.0 / 60.0);
        }
    }

    pub fn apply_params(&mut self, spec: &str) {
        for part in spec.split([';', '&', '\n']) {
            if let Some((k, v)) = part.split_once('=') {
                self.apply_param(k.trim(), v.trim());
            }
        }
    }

    fn apply_param(&mut self, key: &str, val: &str) {
        match key {
            "scenario" | "preset" => {
                let by_slug = || MLOPS_SCENARIOS.iter().position(|(s, _)| *s == val);
                if let Some(i) = val.parse::<usize>().ok().or_else(by_slug) {
                    self.apply_scenario(i);
                }
            }
            "model" => self.set_model(val),
            "gpu" => self.set_gpu(val),
            _ => self.apply_config_param(key, val),
        }
    }

    fn apply_config_param(&mut self, key: &str, val: &str) {
        match key {
            "method" => self.set_method(val),
            "quant" => self.set_quant(val),
            "sharding" => self.set_sharding(val),
            _ => {
                if let Ok(n) = val.parse::<usize>() {
                    self.apply_count_param(key, n);
                }
            }
        }
    }

    fn apply_count_param(&mut self, key: &str, n: usize) {
        match key {
            "batch" => self.set_batch(n),
            "seq_len" => self.set_seq_len(n),
            "dp" => self.set_dp(n),
            _ => {}
        }
    }

    #[must_use]
    pub fn export_url_hash(&self) -> String {
        encoded_to_hash(encode_url_or_file(&self.sim.export_state()).expect("canonical state"))
    }

    pub fn import_url_hash(&mut self, hash: &str) -> Result<(), sim_contract_core::ContractError> {
        let state = decode_url(hash)?;
        self.sim.import_state(&state)
    }

    #[must_use]
    pub fn state_hash_hex(&self) -> String {
        digest_hex(&self.sim.state_hash())
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let tr = compute_training_vram(&self.sim.model, &self.sim.gpu, &self.sim.train_cfg);
        if tr.fits_gpu {
            format!(
                "OK: {:.1}/{:.1} GiB | sha={}",
                tr.total_gib,
                self.sim.gpu.vram_gib,
                &self.state_hash_hex()[..10]
            )
        } else {
            format!(
                "OOM: {:.1}/{:.1} GiB (+{:.1} GiB over)",
                tr.total_gib,
                self.sim.gpu.vram_gib,
                tr.total_gib - self.sim.gpu.vram_gib
            )
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let inf = compute_inference_roofline(&self.sim.model, &self.sim.gpu, &self.sim.infer_cfg);
        format!(
            "decode={:.1} tok/s ttft={:.0}ms kv={:.2}GiB",
            inf.decode_tok_per_s, inf.ttft_ms, inf.kv_cache_gib
        )
    }

    #[must_use]
    pub fn scene(&self) -> Vec<DrawOp> {
        let snap = self.sim.snapshot();
        let tr = compute_training_vram(&self.sim.model, &self.sim.gpu, &self.sim.train_cfg);
        let inf = compute_inference_roofline(&self.sim.model, &self.sim.gpu, &self.sim.infer_cfg);
        let dist = compute_distributed_plan(
            &self.sim.model,
            &self.sim.gpu,
            &self.sim.train_cfg,
            &self.sim.dist_cfg,
        );
        let header = format!(
            "GPU THEATER // {} on {} ({}x DP)",
            self.sim.model.display_name, self.sim.gpu.display_name, self.sim.dist_cfg.dp
        );
        build_mlops_scene(
            &snap,
            &tr,
            &inf,
            &dist,
            &header,
            self.sim.gpu.vram_gib,
            self.damped_hbm,
            self.anim_t,
        )
    }
}

fn domain_hash_list(domain: &str, items: &[String]) -> String {
    let mut buf = Vec::with_capacity(64 + items.len() * 72);
    buf.extend_from_slice(domain.as_bytes());
    buf.push(0u8);
    buf.extend_from_slice(&(items.len() as u64).to_le_bytes());
    for item in items {
        buf.extend_from_slice(&(item.len() as u64).to_le_bytes());
        buf.extend_from_slice(item.as_bytes());
        buf.push(0u8);
    }
    sha256_hex(&buf)
}

/// Compute deterministic TF-1 `(behavior_state_hash, behavior_frame_hash)` for an MLOps scenario.
#[must_use]
pub fn behavioral_hashes(
    seed: u64,
    scenario_idx: usize,
    beat_times: &[f64],
    duration_s: f64,
) -> (String, String) {
    let mut beats = Vec::with_capacity(beat_times.len());
    for &t in beat_times {
        let mut app = MlopsApp::new(seed);
        app.apply_scenario(scenario_idx);
        let ticks = (t.max(0.0) * 10.0).round() as usize;
        for _ in 0..ticks {
            app.step_deterministic(0.1);
        }
        beats.push(app.state_hash_hex());
    }
    let mut frames = Vec::with_capacity(5);
    for frac in [0.1, 0.3, 0.5, 0.7, 0.9] {
        let mut app = MlopsApp::new(seed);
        app.apply_scenario(scenario_idx);
        let ticks = (duration_s * frac * 10.0).round() as usize;
        for _ in 0..ticks {
            app.step_deterministic(0.1);
        }
        frames.push(sha256_hex(format!("{:?}", app.scene()).as_bytes()));
    }
    (
        domain_hash_list("sim-behavior-state-v1", &beats),
        domain_hash_list("sim-behavior-frame-v1", &frames),
    )
}

fn encoded_to_hash(enc: EncodedState) -> String {
    match enc {
        EncodedState::Url(frag) => frag,
        EncodedState::File(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mlops_scenarios_hf_ingest_exports_and_url_round_trip() {
        let mut app = MlopsApp::new(7003);
        assert!(app.invariant_readout().starts_with("OK:"));
        assert!(app.invariant_readout().is_ascii());
        assert!(app.metric_readout().is_ascii());
        assert_eq!(app.scenario_label(), "Scenario: qwen7b-qlora");

        // All 5 curated scenarios + OOM verification
        for i in 0..MLOPS_SCENARIOS.len() {
            app.apply_scenario(i);
            let ops = app.scene();
            assert!(!ops.is_empty());
        }
        app.apply_scenario(1);
        assert!(app.invariant_readout().starts_with("OOM:"));
        app.cycle_scenario();

        // All setters and all 6 export artifacts
        app.set_model("gemma-2-9b");
        app.set_gpu("m4-max-128gb");
        app.set_method("dpo");
        app.set_quant("q8_0");
        app.set_quant("iq4_xs");
        app.set_sharding("zero1");
        app.set_sharding("zero2");
        app.set_batch(2);
        app.set_seq_len(2048);
        app.set_dp(4);
        for kind in [
            "accelerate",
            "trl",
            "vllm",
            "entrenar",
            "k8s",
            "receipt",
            "classic",
        ] {
            assert!(!app.export_artifact(kind).is_empty());
        }
        assert!(app.classic_preflight_summary().contains("optimism_bias:"));
        assert!(app
            .classic_preflight_summary()
            .contains("fanout_p99_breach:"));

        // Deep-link URL query string + model aliases + slug accessors
        app.apply_query_string("");
        app.apply_query_string(
            "?model=qwen25-7b&quant=q4_k_m&gpu=rtx-4090&method=qlora&sharding=zero3",
        );
        assert_eq!(app.sim.model.id, "qwen2.5-7b");
        assert_eq!(app.sim.gpu.id, "rtx-4090");
        assert_eq!(app.current_method_slug(), "qlora");
        assert_eq!(app.current_quant_slug(), "q4_k_m");
        assert_eq!(app.current_sharding_slug(), "zero3");
        assert_eq!(normalize_model_alias("qwen25-32b"), "qwen2.5-32b");
        assert_eq!(normalize_model_alias("qwen25-72b"), "qwen2.5-72b");
        assert_eq!(normalize_model_alias("llama31-8b"), "llama-3.1-8b");
        assert_eq!(normalize_model_alias("llama31-70b"), "llama-3.1-70b");
        assert_eq!(normalize_model_alias("mistral7b"), "mistral-7b-v0.3");
        assert_eq!(normalize_model_alias("gemma2-9b"), "gemma-2-9b");
        app.set_method("full-ft");
        assert_eq!(app.current_method_slug(), "full-ft");
        app.set_method("lora");
        assert_eq!(app.current_method_slug(), "lora");
        app.set_method("dpo");
        assert_eq!(app.current_method_slug(), "dpo");
        app.set_quant("bf16");
        assert_eq!(app.current_quant_slug(), "bf16");
        app.set_quant("fp8");
        assert_eq!(app.current_quant_slug(), "fp8");
        app.set_quant("q8_0");
        assert_eq!(app.current_quant_slug(), "q8_0");
        app.set_quant("iq4_xs");
        assert_eq!(app.current_quant_slug(), "iq4_xs");
        app.set_sharding("none");
        assert_eq!(app.current_sharding_slug(), "none");
        app.set_sharding("zero1");
        assert_eq!(app.current_sharding_slug(), "zero1");
        app.set_sharding("zero2");
        assert_eq!(app.current_sharding_slug(), "zero2");

        // HF config.json ingestion (valid + invalid)
        let ok = app.ingest_hf_json(
            r#"{"model_type":"qwen2","num_hidden_layers":28,"hidden_size":3584,"num_attention_heads":28,"num_key_value_heads":4,"intermediate_size":18944,"vocab_size":152064}"#,
        );
        assert!(ok.is_ok());
        assert!(app.ingest_hf_json("{}").is_err());

        // Deterministic step_to & URL hash round-trip
        app.step_to(0.5);
        let h1 = app.state_hash_hex();
        app.step_to(0.5);
        assert_eq!(h1, app.state_hash_hex());

        let frag = app.export_url_hash();
        assert!(frag.starts_with("#s="));
        assert!(encoded_to_hash(EncodedState::File(vec![1])).is_empty());
        app.import_url_hash(&frag).expect("valid hash");
        assert!(app.import_url_hash("#s=bad!!!").is_err());

        // Param dispatch + invalid values
        app.apply_params(
            "scenario=qwen32b-q4km;scenario=nonexistent;model=mistral-7b-v0.3;model=missing;gpu=rtx-4090;gpu=missing;method=lora;quant=bf16;sharding=none;batch=2;batch=bad;seq_len=4096;seq_len=bad;dp=2;dp=bad;unknown=x;bare",
        );
        app.apply_params("preset=0;unknown=1");
        assert_eq!(app.sim.model.id, "qwen2.5-7b");

        // TF-1 behavioral fingerprint determinism & scenario isolation
        let (bs1, bf1) = behavioral_hashes(7003, 0, &[0.0, 6.0, 12.0], 12.0);
        let (bs2, bf2) = behavioral_hashes(7003, 0, &[0.0, 6.0, 12.0], 12.0);
        let (fs1, ff1) = behavioral_hashes(7003, 1, &[0.0, 5.0, 10.0], 10.0);
        assert_eq!((&bs1, &bf1), (&bs2, &bf2));
        assert_ne!(bs1, fs1);
        assert_ne!(bf1, ff1);
        eprintln!("FP mlops baseline={bs1}:{bf1} probe={fs1}:{ff1}");
    }
}

#[cfg(test)]
mod clamp_edge_pins {
    use super::*;

    #[test]
    fn batch_clamps_to_one_through_sixty_four() {
        let mut app = MlopsApp::new(7001);
        app.set_batch(0);
        assert_eq!(app.sim.train_cfg.micro_batch_size, 1);
        assert_eq!(app.sim.infer_cfg.batch_size, 1);
        app.set_batch(64);
        assert_eq!(app.sim.train_cfg.micro_batch_size, 64);
        assert_eq!(app.sim.infer_cfg.batch_size, 64);
        app.set_batch(65);
        assert_eq!(app.sim.train_cfg.micro_batch_size, 64);
        assert_eq!(app.sim.infer_cfg.batch_size, 64);
    }

    #[test]
    fn seq_len_clamps_to_512_through_131_072() {
        let mut app = MlopsApp::new(7001);
        app.set_seq_len(511);
        assert_eq!(app.sim.train_cfg.seq_len, 512);
        assert_eq!(app.sim.infer_cfg.seq_len, 512);
        app.set_seq_len(131_072);
        assert_eq!(app.sim.train_cfg.seq_len, 131_072);
        assert_eq!(app.sim.infer_cfg.seq_len, 131_072);
        app.set_seq_len(131_073);
        assert_eq!(app.sim.train_cfg.seq_len, 131_072);
        assert_eq!(app.sim.infer_cfg.seq_len, 131_072);
    }

    #[test]
    fn dp_clamps_to_one_through_sixty_four() {
        let mut app = MlopsApp::new(7001);
        app.set_dp(0);
        assert_eq!(app.sim.dist_cfg.dp, 1);
        app.set_dp(64);
        assert_eq!(app.sim.dist_cfg.dp, 64);
        app.set_dp(65);
        assert_eq!(app.sim.dist_cfg.dp, 64);
    }
}
