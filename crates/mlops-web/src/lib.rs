//! `mlops-web`: Live browser WASM adapter for the GPU Silicon & Memory Theater.

#![forbid(unsafe_code)]

pub mod scene;

#[cfg(target_arch = "wasm32")]
mod dom;

use mlops_core::{
    compute_distributed_plan, compute_inference_roofline, compute_training_vram, find_gpu,
    find_model, parse_hf_config_json, ActivationCheckpoint, MlopsPreFlightSim, OptimizerKind,
    QuantFormat, ShardingMode, TrainMethod,
};
use scene::{build_mlops_scene, DrawOp};
use sim_contract_core::{decode_url, digest_hex, encode_url_or_file, EncodedState, SimProduct};

/// Five curated LLM Pre-Flight calibration scenarios.
pub const MLOPS_SCENARIOS: &[(&str, &str)] = &[
    ("qwen7b-qlora", "Qwen2.5-7B QLoRA on A100"),
    ("qwen7b-fullft-oom", "7B Full FT OOM on 1xA100"),
    ("qwen32b-q4km", "Qwen2.5-32B Q4_K_M + FP8 KV"),
    ("deepseek-v3-mla", "DeepSeek-V3 MoE+MLA on B200"),
    ("llama70b-fsdp8", "Llama-3.1-70B 8xH100 FSDP"),
];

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
}

impl MlopsApp {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            sim: MlopsPreFlightSim::new(seed),
            playing: true,
            anim_t: 0.0,
            steps: 0,
            scenario_idx: 0,
            export_kind: "accelerate".into(),
            hf_status: "Ready: paste Hugging Face config.json to inspect custom models.".into(),
        }
    }

    pub fn apply_scenario(&mut self, idx: usize) {
        self.scenario_idx = idx % MLOPS_SCENARIOS.len();
        match self.scenario_idx {
            0 => {
                self.set_model("qwen2.5-7b");
                self.set_gpu("a100-80gb");
                self.set_method("qlora");
                self.set_quant("q4_k_m");
                self.set_sharding("zero3");
                self.sim.dist_cfg.dp = 1;
                self.sim.dist_cfg.pp = 1;
                self.sim.train_cfg.micro_batch_size = 4;
                self.sim.train_cfg.seq_len = 4096;
                self.sim.infer_cfg.seq_len = 4096;
            }
            1 => {
                self.set_model("qwen2.5-7b");
                self.set_gpu("a100-80gb");
                self.set_method("full-ft");
                self.set_quant("bf16");
                self.set_sharding("none");
                self.sim.dist_cfg.dp = 1;
                self.sim.dist_cfg.pp = 1;
                self.sim.train_cfg.micro_batch_size = 4;
                self.sim.train_cfg.seq_len = 4096;
                self.sim.infer_cfg.seq_len = 4096;
            }
            2 => {
                self.set_model("qwen2.5-32b");
                self.set_gpu("a100-80gb");
                self.set_method("qlora");
                self.set_quant("q4_k_m");
                self.set_sharding("zero3");
                self.sim.dist_cfg.dp = 1;
                self.sim.dist_cfg.pp = 1;
                self.sim.train_cfg.micro_batch_size = 4;
                self.sim.train_cfg.seq_len = 32_768;
                self.sim.infer_cfg.seq_len = 32_768;
            }
            3 => {
                self.set_model("deepseek-v3");
                self.set_gpu("b200-192gb");
                self.set_method("qlora");
                self.set_quant("fp8");
                self.set_sharding("zero3");
                self.sim.dist_cfg.dp = 8;
                self.sim.dist_cfg.pp = 2;
                self.sim.train_cfg.micro_batch_size = 2;
                self.sim.train_cfg.seq_len = 8192;
                self.sim.infer_cfg.seq_len = 8192;
            }
            _ => {
                self.set_model("llama-3.1-70b");
                self.set_gpu("h100-80gb");
                self.set_method("lora");
                self.set_quant("fp8");
                self.set_sharding("zero3");
                self.sim.dist_cfg.dp = 8;
                self.sim.dist_cfg.pp = 2;
                self.sim.train_cfg.micro_batch_size = 2;
                self.sim.train_cfg.seq_len = 8192;
                self.sim.infer_cfg.seq_len = 8192;
            }
        }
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
        if let Some(m) = find_model(id) {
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

    /// Generate one of the 6 actionable Run Pack export artifacts from the current state.
    #[must_use]
    pub fn export_artifact(&self, kind: &str) -> String {
        let pack = self.sim.export_run_pack();
        match kind {
            "trl" => pack.trl_sft_python,
            "vllm" => pack.vllm_serve_cmd,
            "entrenar" => pack.entrenar_apr_toml,
            "k8s" => pack.k8s_gpu_job_yaml,
            "receipt" => pack.finops_receipt_md,
            _ => pack.accelerate_config_yaml,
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
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "scenario" | "preset" => {
                    if let Ok(i) = val.parse::<usize>() {
                        self.apply_scenario(i);
                    } else if let Some(i) = MLOPS_SCENARIOS.iter().position(|(s, _)| *s == val) {
                        self.apply_scenario(i);
                    }
                }
                "model" => self.set_model(val),
                "gpu" => self.set_gpu(val),
                "method" => self.set_method(val),
                "quant" => self.set_quant(val),
                "sharding" => self.set_sharding(val),
                "batch" => {
                    if let Ok(b) = val.parse::<usize>() {
                        self.set_batch(b);
                    }
                }
                "seq_len" => {
                    if let Ok(s) = val.parse::<usize>() {
                        self.set_seq_len(s);
                    }
                }
                "dp" => {
                    if let Ok(d) = val.parse::<usize>() {
                        self.set_dp(d);
                    }
                }
                _ => {}
            }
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
            self.anim_t,
        )
    }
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
        for kind in ["accelerate", "trl", "vllm", "entrenar", "k8s", "receipt"] {
            assert!(!app.export_artifact(kind).is_empty());
        }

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
        app.apply_params("preset=0");
        assert_eq!(app.sim.model.id, "qwen2.5-7b");
    }
}
