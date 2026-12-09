//! `mlops-core`: "GPU Silicon & Memory Theater" — zero-toy-math LLM + Classic MLOps Pre-Flight simulator.

#![forbid(unsafe_code)]

pub mod classic_mlops;
pub mod ingest_export;
pub mod llm_math;
pub mod presets;

pub use classic_mlops::{
    compute_ab_test, compute_drift_metrics, compute_eval_leakage, compute_feature_store,
    compute_pr_metrics, compute_serving_sla, AbPowerReport, DriftReport, EvalLeakageReport,
    FeatureStoreReport, PrCostReport, ServingSlaReport,
};
pub use ingest_export::{
    generate_export_run_pack, parse_gguf_header, parse_hf_config_json, ExportRunPack,
    GgufHeaderSummary,
};
pub use llm_math::{
    compute_chinchilla_lifecycle, compute_distributed_plan, compute_inference_roofline,
    compute_training_vram, lora_trainable_params, ActivationCheckpoint, ChinchillaReport,
    DistributedConfig, DistributedPlanReport, InferenceConfig, InferenceRooflineReport,
    Interconnect, KvCacheDtype, OptimizerKind, PipelineSchedule, ShardingMode, TrainMethod,
    TrainingConfig, TrainingVramReport, CUDA_WORKSPACE_GIB, GIB,
};
pub use presets::{
    find_gpu, find_model, gpu_presets, model_presets, GpuSpec, ModelSpec, QuantFormat,
};

use sim_contract_core::{
    sha256, CheckResult, ContractError, ControlSpec, ManifestCap, ManifestDiff, ProductMeta,
    SimProduct, SimStateV1,
};

/// Pixar GPU Silicon & Memory Theater telemetry snapshot rendered at 60 fps.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuTheaterSnapshot {
    pub hbm_weights_ratio: f64,
    pub hbm_kv_or_act_ratio: f64,
    pub hbm_opt_grad_ratio: f64,
    pub hbm_workspace_ratio: f64,
    pub hbm_total_ratio: f64,
    pub is_oom: bool,
    pub roofline_ai_flops_per_byte: f64,
    pub roofline_achieved_tflops: f64,
    pub roofline_ridge_flops_per_byte: f64,
    pub sm_utilization: f64,
    pub pipeline_bubble_fraction: f64,
}

/// Stateful MLOps Pre-Flight simulation engine implementing `SimProduct` + `ManifestCap`.
#[derive(Clone, Debug)]
pub struct MlopsPreFlightSim {
    pub seed: u64,
    pub model: ModelSpec,
    pub gpu: GpuSpec,
    pub train_cfg: TrainingConfig,
    pub dist_cfg: DistributedConfig,
    pub infer_cfg: InferenceConfig,
    pub sim_tick: u64,
}

impl Default for MlopsPreFlightSim {
    fn default() -> Self {
        Self::new(42)
    }
}

impl MlopsPreFlightSim {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            model: find_model("qwen2.5-7b").expect("qwen2.5-7b preset"),
            gpu: find_gpu("a100-80gb").expect("a100-80gb preset"),
            train_cfg: TrainingConfig {
                method: TrainMethod::QLoRa {
                    rank: 16,
                    target_all_linear: true,
                    double_quant: true,
                },
                optimizer: OptimizerKind::AdamW8Bit,
                checkpoint: ActivationCheckpoint::Full,
                chunked_ce: true,
                micro_batch_size: 4,
                seq_len: 4096,
            },
            dist_cfg: DistributedConfig {
                dp: 1,
                tp: 1,
                pp: 1,
                cp: 1,
                sharding: ShardingMode::Zero3Fsdp,
                schedule: PipelineSchedule::OneF1B,
                num_microbatches: 4,
                interconnect: Interconnect::NvLink,
            },
            infer_cfg: InferenceConfig {
                weight_quant: QuantFormat::Q4KM,
                kv_dtype: KvCacheDtype::Fp8,
                batch_size: 4,
                prompt_tokens: 2048,
                seq_len: 4096,
                paged_block_size: 16,
            },
            sim_tick: 0,
        }
    }

    #[must_use]
    pub fn export_run_pack(&self) -> ExportRunPack {
        generate_export_run_pack(
            &self.model,
            &self.gpu,
            &self.train_cfg,
            &self.dist_cfg,
            &self.infer_cfg,
        )
    }

    /// Compute the synchronized Pixar 3D HBM Tower + SM Compute Grid + Roofline telemetry snapshot.
    #[must_use]
    pub fn snapshot(&self) -> GpuTheaterSnapshot {
        let tr = compute_training_vram(&self.model, &self.gpu, &self.train_cfg);
        let dist =
            compute_distributed_plan(&self.model, &self.gpu, &self.train_cfg, &self.dist_cfg);
        let inf = compute_inference_roofline(&self.model, &self.gpu, &self.infer_cfg);
        let cap = self.gpu.vram_gib.max(1.0);
        let peak_tflops = self.gpu.effective_tflops(self.infer_cfg.weight_quant);
        let bw_tb_s = self.gpu.hbm_bw_gb_s / 1000.0;
        let achieved_tflops = peak_tflops.min(inf.decode_intensity * bw_tb_s);
        let sm_utilization = (achieved_tflops / peak_tflops.max(1e-6)).clamp(0.0, 1.0);

        GpuTheaterSnapshot {
            hbm_weights_ratio: (tr.weights_gib + tr.ref_model_gib) / cap,
            hbm_kv_or_act_ratio: (tr.activations_gib + tr.vocab_logits_gib) / cap,
            hbm_opt_grad_ratio: (tr.grads_gib + tr.optimizer_gib) / cap,
            hbm_workspace_ratio: tr.workspace_gib / cap,
            hbm_total_ratio: tr.total_gib / cap,
            is_oom: !tr.fits_gpu,
            roofline_ai_flops_per_byte: inf.decode_intensity,
            roofline_achieved_tflops: achieved_tflops,
            roofline_ridge_flops_per_byte: inf.ridge_flops_per_byte,
            sm_utilization,
            pipeline_bubble_fraction: dist.pipeline_bubble_fraction,
        }
    }
}

fn method_slug(m: TrainMethod) -> &'static str {
    match m {
        TrainMethod::FullFt => "full-ft",
        TrainMethod::LoRa { .. } => "lora",
        TrainMethod::QLoRa { .. } => "qlora",
        TrainMethod::Dpo { .. } => "dpo",
        TrainMethod::Grpo { .. } => "grpo",
    }
}

fn quant_slug(q: QuantFormat) -> &'static str {
    match q {
        QuantFormat::Bf16 | QuantFormat::F16 => "bf16",
        QuantFormat::Fp8 => "fp8",
        QuantFormat::Q8_0 => "q8_0",
        QuantFormat::Iq4Xs => "iq4_xs",
        _ => "q4_k_m",
    }
}

fn sharding_slug(s: ShardingMode) -> &'static str {
    match s {
        ShardingMode::None => "none",
        ShardingMode::Zero1 => "zero1",
        ShardingMode::Zero2 => "zero2",
        ShardingMode::Zero3Fsdp => "zero3",
    }
}

fn apply_method_slug(cfg: &mut TrainingConfig, slug: &str) {
    match slug {
        "full-ft" => {
            cfg.method = TrainMethod::FullFt;
            cfg.optimizer = OptimizerKind::AdamW { fp32_grads: false };
            cfg.checkpoint = ActivationCheckpoint::Selective;
            cfg.chunked_ce = false;
        }
        "lora" => {
            cfg.method = TrainMethod::LoRa {
                rank: 16,
                target_all_linear: true,
            };
            cfg.optimizer = OptimizerKind::AdamW { fp32_grads: false };
            cfg.checkpoint = ActivationCheckpoint::Full;
            cfg.chunked_ce = true;
        }
        "dpo" => {
            cfg.method = TrainMethod::Dpo {
                rank: 16,
                use_lora_ref_disable: true,
            };
            cfg.optimizer = OptimizerKind::AdamW8Bit;
            cfg.checkpoint = ActivationCheckpoint::Full;
            cfg.chunked_ce = true;
        }
        "grpo" => {
            cfg.method = TrainMethod::Grpo {
                rank: 16,
                group_size: 8,
                use_lora_ref_disable: true,
            };
            cfg.optimizer = OptimizerKind::AdamW8Bit;
            cfg.checkpoint = ActivationCheckpoint::Full;
            cfg.chunked_ce = true;
        }
        _ => {
            cfg.method = TrainMethod::QLoRa {
                rank: 16,
                target_all_linear: true,
                double_quant: true,
            };
            cfg.optimizer = OptimizerKind::AdamW8Bit;
            cfg.checkpoint = ActivationCheckpoint::Full;
            cfg.chunked_ce = true;
        }
    }
}

fn apply_quant_slug(cfg: &mut InferenceConfig, slug: &str) {
    cfg.weight_quant = match slug {
        "bf16" | "f16" => QuantFormat::Bf16,
        "fp8" => QuantFormat::Fp8,
        "q8_0" => QuantFormat::Q8_0,
        "iq4_xs" => QuantFormat::Iq4Xs,
        _ => QuantFormat::Q4KM,
    };
}

fn apply_sharding_slug(cfg: &mut DistributedConfig, slug: &str) {
    cfg.sharding = match slug {
        "none" => ShardingMode::None,
        "zero1" => ShardingMode::Zero1,
        "zero2" => ShardingMode::Zero2,
        _ => ShardingMode::Zero3Fsdp,
    };
}

fn apply_patches(
    sim: &mut MlopsPreFlightSim,
    patches: &std::collections::BTreeMap<String, String>,
) {
    if let Some(g) = patches.get("gpu").and_then(|id| find_gpu(id)) {
        sim.gpu = g;
    }
    if let Some(m) = patches.get("method") {
        apply_method_slug(&mut sim.train_cfg, m);
    }
    if let Some(q) = patches.get("quant") {
        apply_quant_slug(&mut sim.infer_cfg, q);
    }
    if let Some(sh) = patches.get("sharding") {
        apply_sharding_slug(&mut sim.dist_cfg, sh);
    }
    if let Some(ce) = patches.get("chunked_ce") {
        sim.train_cfg.chunked_ce = ce != "false";
    }
}

impl SimProduct for MlopsPreFlightSim {
    fn meta(&self) -> ProductMeta {
        ProductMeta {
            page_id: "mlops-gpu-theater",
            title: "GPU Silicon & Memory Theater — LLM & Classic MLOps Pre-Flight",
            domain: "mlops",
            default_preset: "qwen2.5-7b-qlora",
        }
    }

    fn controls(&self) -> Vec<ControlSpec> {
        vec![
            ControlSpec {
                key: "micro_batch_size",
                label: "Micro-Batch Size",
                min: 1.0,
                max: 64.0,
                step: 1.0,
                default: 4.0,
                unit: "seqs",
            },
            ControlSpec {
                key: "seq_len",
                label: "Sequence Length",
                min: 512.0,
                max: 131_072.0,
                step: 512.0,
                default: 4096.0,
                unit: "tok",
            },
            ControlSpec {
                key: "dp",
                label: "Data Parallel (DP)",
                min: 1.0,
                max: 64.0,
                step: 1.0,
                default: 1.0,
                unit: "gpus",
            },
        ]
    }

    fn export_state(&self) -> SimStateV1 {
        let mut s = SimStateV1::new("mlops-gpu-theater", &self.model.id, self.seed);
        s.params.insert(
            "micro_batch_size".into(),
            self.train_cfg.micro_batch_size as f64,
        );
        s.params
            .insert("seq_len".into(), self.train_cfg.seq_len as f64);
        s.params.insert("dp".into(), self.dist_cfg.dp as f64);
        let mut patches = std::collections::BTreeMap::new();
        patches.insert("gpu".into(), self.gpu.id.to_string());
        patches.insert("method".into(), method_slug(self.train_cfg.method).into());
        patches.insert(
            "quant".into(),
            quant_slug(self.infer_cfg.weight_quant).into(),
        );
        patches.insert(
            "sharding".into(),
            sharding_slug(self.dist_cfg.sharding).into(),
        );
        patches.insert(
            "chunked_ce".into(),
            if self.train_cfg.chunked_ce {
                "true"
            } else {
                "false"
            }
            .into(),
        );
        s.patches = Some(patches);
        s
    }

    fn import_state(&mut self, state: &SimStateV1) -> Result<(), ContractError> {
        let mut clamped = state.clone();
        clamped.clamp_params(&self.controls());
        self.seed = clamped.seed;
        if let Some(m) = find_model(&clamped.preset_id) {
            self.model = m;
        }
        if let Some(&v) = clamped.params.get("micro_batch_size") {
            self.train_cfg.micro_batch_size = (v.round() as usize).max(1);
            self.infer_cfg.batch_size = self.train_cfg.micro_batch_size;
        }
        if let Some(&v) = clamped.params.get("seq_len") {
            self.train_cfg.seq_len = (v.round() as usize).max(512);
            self.infer_cfg.seq_len = self.train_cfg.seq_len;
        }
        if let Some(&v) = clamped.params.get("dp") {
            self.dist_cfg.dp = (v.round() as usize).max(1);
        }
        if let Some(patches) = &clamped.patches {
            apply_patches(self, patches);
        }
        Ok(())
    }

    fn state_hash(&self) -> [u8; 32] {
        let pack = self.export_run_pack();
        sha256(format!("{}:{}:{}", self.seed, self.sim_tick, pack.receipt_sha256).as_bytes())
    }

    fn step_tick(&mut self, _dt_s: f64) {
        self.sim_tick += 1;
    }

    fn checks(&self) -> Vec<CheckResult> {
        let tr = compute_training_vram(&self.model, &self.gpu, &self.train_cfg);
        let inf = compute_inference_roofline(&self.model, &self.gpu, &self.infer_cfg);
        vec![
            CheckResult {
                id: "train-vram-fit".into(),
                passed: tr.fits_gpu,
                detail: format!("{:.2} / {:.0} GiB", tr.total_gib, self.gpu.vram_gib),
            },
            CheckResult {
                id: "infer-vram-fit".into(),
                passed: inf.fits_gpu,
                detail: format!("{:.2} / {:.0} GiB", inf.total_vram_gib, self.gpu.vram_gib),
            },
            CheckResult {
                id: "logits-peak-bounded".into(),
                passed: tr.vocab_logits_gib <= 2.0,
                detail: format!("{:.2} GiB logits", tr.vocab_logits_gib),
            },
        ]
    }
}

/// Build the Track E Coursera Lab Pack for `llm-gpu-theater` (broken 32B Full-FT OOM
/// starter state -> fixed QLoRA + Q4_K_M + chunked CE solution state).
#[must_use]
pub fn flagship_lab_pack() -> sim_contract_core::LabPackV1 {
    use sim_contract_core::{LabPackV1, LabTask, SeededQuizItem};
    use std::collections::BTreeMap;

    let mut starter = SimStateV1::new("mlops-gpu-theater", "qwen2.5-32b", 4201);
    starter.params.insert("micro_batch_size".into(), 8.0);
    starter.params.insert("seq_len".into(), 32_768.0);
    starter.params.insert("dp".into(), 1.0);
    starter.patches = Some(BTreeMap::from([
        ("gpu".into(), "a100-80gb".into()),
        ("method".into(), "full-ft".into()),
        ("quant".into(), "bf16".into()),
        ("sharding".into(), "none".into()),
        ("chunked_ce".into(), "false".into()),
    ]));

    let mut solution = SimStateV1::new("mlops-gpu-theater", "qwen2.5-32b", 4201);
    solution.params.insert("micro_batch_size".into(), 2.0);
    solution.params.insert("seq_len".into(), 4096.0);
    solution.params.insert("dp".into(), 1.0);
    solution.patches = Some(BTreeMap::from([
        ("gpu".into(), "a100-80gb".into()),
        ("method".into(), "qlora".into()),
        ("quant".into(), "q4_k_m".into()),
        ("sharding".into(), "none".into()),
        ("chunked_ce".into(), "true".into()),
    ]));

    let mut probe = MlopsPreFlightSim::new(4201);
    probe.import_state(&solution).expect("solution state valid");
    let tr = compute_training_vram(&probe.model, &probe.gpu, &probe.train_cfg);
    let inf = compute_inference_roofline(&probe.model, &probe.gpu, &probe.infer_cfg);

    LabPackV1 {
        id: "lab-mlops-oom-to-qlora".into(),
        page_id: "mlops-gpu-theater".into(),
        route_slug: "llm-gpu-theater".into(),
        title: "Rescue a 32B LLM Run from A100 OOM to Production QLoRA + Q4_K_M".into(),
        learning_objective: "Eliminate training OOM, inference KV-cache OOM, and FP32 vocab logits spikes on a single A100 80GB GPU.".into(),
        starter_state: starter,
        solution_state: solution,
        tasks: vec![
            LabTask {
                id: "fit-training-vram".into(),
                prompt: "Switch Qwen2.5-32B from Full FT to NF4 QLoRA so training fits inside 79.15 GiB HBM.".into(),
                hint: "Select method=qlora and reduce seq_len from 32768 to 4096 with micro_batch_size=2.".into(),
                check_id: "train-vram-fit".into(),
            },
            LabTask {
                id: "fit-inference-vram".into(),
                prompt: "Quantize serving weights to Q4_K_M so inference weights + KV cache fit inside A100 HBM.".into(),
                hint: "Switch serving quantization from bf16 to q4_k_m.".into(),
                check_id: "infer-vram-fit".into(),
            },
            LabTask {
                id: "bound-logits-peak".into(),
                prompt: "Enable chunked cross-entropy (Liger-style) to keep FP32 vocabulary logits peak <= 2.0 GiB.".into(),
                hint: "Set chunked_ce=true to avoid materializing the full [B, S, 152064] FP32 logits tensor.".into(),
                check_id: "logits-peak-bounded".into(),
            },
        ],
        quiz_bank: vec![
            SeededQuizItem {
                id: "mlops-q1-train-gib".into(),
                seed: 4201,
                question: "With Qwen2.5-32B QLoRA (B=2, S=4096, chunked CE) on A100 80GB, what is the total training VRAM in GiB?".into(),
                expected_value: tr.total_gib,
                tolerance: 0.25,
                unit: "GiB".into(),
                explanation: "NF4 base weights plus BF16 embeddings/lm_head, LoRA adapters, and selective checkpointing fit well below 79.15 GiB.".into(),
            },
            SeededQuizItem {
                id: "mlops-q2-decode-tps".into(),
                seed: 4211,
                question: "Under seed 4211 for Qwen2.5-32B Q4_K_M (B=2, S=4096) on A100 80GB, what is the HBM-bandwidth-bound decode throughput in tok/s?".into(),
                expected_value: inf.decode_tok_per_s,
                tolerance: 1.0,
                unit: "tok/s".into(),
                explanation: "Decode throughput is governed by HBM bandwidth divided by per-step weight + KV bytes read.".into(),
            },
        ],
    }
}

impl MlopsPreFlightSim {
    fn apply_manifest_kv(&mut self, key: &str, val: &str) -> Option<String> {
        match key {
            "model" => {
                let m = find_model(val)?;
                self.model = m;
                Some(format!("model={val}"))
            }
            "gpu" => {
                let g = find_gpu(val)?;
                self.gpu = g;
                Some(format!("gpu={val}"))
            }
            "seq_len" => {
                let n = val.parse::<usize>().ok()?;
                self.train_cfg.seq_len = n.clamp(512, 131_072);
                self.infer_cfg.seq_len = self.train_cfg.seq_len;
                Some(format!("seq_len={}", self.train_cfg.seq_len))
            }
            _ => None,
        }
    }
}

impl ManifestCap for MlopsPreFlightSim {
    fn apply_manifest(&mut self, manifest: &str) -> Result<ManifestDiff, String> {
        let mut applied = Vec::new();
        let mut rejected = Vec::new();
        for raw in manifest.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let res = line
                .split_once('=')
                .and_then(|(k, v)| self.apply_manifest_kv(k.trim(), v.trim()));
            if let Some(entry) = res {
                applied.push(entry);
            } else {
                rejected.push(line.to_string());
            }
        }
        if applied.is_empty() && !rejected.is_empty() {
            return Err(format!("invalid mlops manifest entry: {}", rejected[0]));
        }
        Ok(ManifestDiff { applied, rejected })
    }

    fn export_manifest(&self) -> String {
        format!(
            "model={}\ngpu={}\nseq_len={}\n",
            self.model.id, self.gpu.id, self.train_cfg.seq_len
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Calibration 1: 7B Full FT AMP AdamW OOMs 1x A100 80GB (> 112 GiB BEFORE activations!).
    #[test]
    fn calibration_1_7b_full_ft_amp_adamw_ooms_a100_80gb() {
        let model = find_model("qwen2.5-7b").unwrap();
        let a100 = find_gpu("a100-80gb").unwrap();
        let cfg = TrainingConfig {
            method: TrainMethod::FullFt,
            optimizer: OptimizerKind::AdamW { fp32_grads: false },
            checkpoint: ActivationCheckpoint::Full,
            chunked_ce: true,
            micro_batch_size: 1,
            seq_len: 2048,
        };
        let rep = compute_training_vram(&model, &a100, &cfg);
        let static_gib = rep.weights_gib + rep.grads_gib + rep.optimizer_gib;
        assert!(
            static_gib > 112.0,
            "7B AMP AdamW static weights+grads+opt must exceed 112 GiB, got {static_gib:.2} GiB"
        );
        assert!(!rep.fits_gpu, "7B Full FT AMP AdamW must OOM 1x A100 80GB");
    }

    /// Calibration 2: Qwen2.5-7B raw FP32 logits peak at B=4, S=4096 adds ~9.28 GiB (9.97 GB),
    /// dropping to < 0.4 GiB with chunked/Liger CE!
    #[test]
    fn calibration_2_qwen25_7b_raw_fp32_logits_peak_vs_chunked_ce() {
        let model = find_model("qwen2.5-7b").unwrap();
        let a100 = find_gpu("a100-80gb").unwrap();
        let raw_cfg = TrainingConfig {
            method: TrainMethod::QLoRa {
                rank: 16,
                target_all_linear: true,
                double_quant: true,
            },
            optimizer: OptimizerKind::AdamW8Bit,
            checkpoint: ActivationCheckpoint::Full,
            chunked_ce: false,
            micro_batch_size: 4,
            seq_len: 4096,
        };
        let raw = compute_training_vram(&model, &a100, &raw_cfg);
        assert!(
            (raw.vocab_logits_gib - 9.281_25).abs() < 0.05,
            "expected ~9.28 GiB (9.97 GB) raw FP32 logits peak, got {:.3} GiB",
            raw.vocab_logits_gib
        );

        let mut chunked_cfg = raw_cfg;
        chunked_cfg.chunked_ce = true;
        let chunked = compute_training_vram(&model, &a100, &chunked_cfg);
        assert!(
            chunked.vocab_logits_gib < 0.4,
            "chunked CE must drop logits below 0.4 GiB, got {:.3} GiB",
            chunked.vocab_logits_gib
        );
    }

    /// Calibration 3: Qwen2.5-32B BF16 OOMs 1x A100 at 4x32k ctx, fits cleanly with Q4_K_M + FP8 KV!
    #[test]
    fn calibration_3_qwen25_32b_bf16_ooms_a100_fits_q4km_fp8_kv() {
        let model = find_model("qwen2.5-32b").unwrap();
        let a100 = find_gpu("a100-80gb").unwrap();
        let bf16 = compute_inference_roofline(
            &model,
            &a100,
            &InferenceConfig {
                weight_quant: QuantFormat::Bf16,
                kv_dtype: KvCacheDtype::Fp16,
                batch_size: 4,
                prompt_tokens: 4096,
                seq_len: 32_768,
                paged_block_size: 16,
            },
        );
        assert!(!bf16.fits_gpu, "Qwen2.5-32B BF16 @ 4x32k must OOM 1x A100");
        assert!(bf16.total_vram_gib > 80.0);

        let q4_fp8 = compute_inference_roofline(
            &model,
            &a100,
            &InferenceConfig {
                weight_quant: QuantFormat::Q4KM,
                kv_dtype: KvCacheDtype::Fp8,
                batch_size: 4,
                prompt_tokens: 4096,
                seq_len: 32_768,
                paged_block_size: 16,
            },
        );
        assert!(
            q4_fp8.fits_gpu,
            "Qwen2.5-32B Q4_K_M + FP8 KV must fit 1x A100: {:.2} GiB",
            q4_fp8.total_vram_gib
        );
        assert!(q4_fp8.decode_is_memory_bound);
    }

    /// Calibration 4: DeepSeek-V3 MLA KV-cache is > 10x smaller than naive MHA!
    #[test]
    fn calibration_4_deepseek_v3_mla_kv_over_10x_smaller_than_mha() {
        let ds = find_model("deepseek-v3").unwrap();
        let b200 = find_gpu("b200-192gb").unwrap();
        let rep = compute_inference_roofline(
            &ds,
            &b200,
            &InferenceConfig {
                weight_quant: QuantFormat::Fp8,
                kv_dtype: KvCacheDtype::Fp16,
                batch_size: 8,
                prompt_tokens: 2048,
                seq_len: 16_384,
                paged_block_size: 16,
            },
        );
        let savings = rep.naive_mha_kv_gib / rep.kv_cache_gib;
        assert!(
            savings > 10.0,
            "DeepSeek-V3 MLA KV must be >10x smaller than naive MHA, got {savings:.2}x"
        );
    }

    /// Calibration 5: Step-function AP is strictly <= trapezoidal PR-AUC on non-trivial PR curves!
    #[test]
    fn calibration_5_step_ap_strictly_le_trapezoidal_pr_auc() {
        let scored = vec![
            (0.95, true),
            (0.90, false),
            (0.85, false),
            (0.80, true),
            (0.70, false),
            (0.60, true),
            (0.40, false),
            (0.20, true),
        ];
        let pr = compute_pr_metrics(&scored, 0.75, 10.0, 50.0);
        assert!(
            pr.step_ap < pr.trapezoidal_pr_auc,
            "step AP ({:.4}) must be strictly < trapezoidal PR-AUC ({:.4})",
            pr.step_ap,
            pr.trapezoidal_pr_auc
        );
        assert!(pr.expected_cost_at_threshold > 0.0);
    }

    /// Calibration 6: HF `config.json` & GGUF v3 header parsing + deterministic `state_hash()` + exports!
    #[test]
    fn calibration_6_hf_config_gguf_header_exports_and_determinism() {
        let hf_json = r#"{
            "model_type": "qwen2",
            "num_hidden_layers": 28,
            "hidden_size": 3584,
            "num_attention_heads": 28,
            "num_key_value_heads": 4,
            "intermediate_size": 18944,
            "vocab_size": 152064,
            "tie_word_embeddings": false
        }"#;
        let parsed = parse_hf_config_json(hf_json).expect("parse hf config");
        assert_eq!(parsed.num_layers, 28);
        assert_eq!(parsed.num_kv_heads, 4);
        assert!(parsed.total_params_b > 6.5 && parsed.total_params_b < 8.5);

        // Build synthetic GGUF v3 binary header with 3 metadata entries
        let mut gguf = Vec::new();
        gguf.extend_from_slice(b"GGUF");
        gguf.extend_from_slice(&3u32.to_le_bytes()); // version 3
        gguf.extend_from_slice(&291u64.to_le_bytes()); // tensor_count
        gguf.extend_from_slice(&3u64.to_le_bytes()); // kv_count
        let push_str = |buf: &mut Vec<u8>, s: &str| {
            buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
            buf.extend_from_slice(s.as_bytes());
        };
        push_str(&mut gguf, "general.architecture");
        gguf.extend_from_slice(&8u32.to_le_bytes()); // STRING
        push_str(&mut gguf, "qwen2");
        push_str(&mut gguf, "qwen2.block_count");
        gguf.extend_from_slice(&4u32.to_le_bytes()); // UINT32
        gguf.extend_from_slice(&28u32.to_le_bytes());
        push_str(&mut gguf, "qwen2.rope.freq_base");
        gguf.extend_from_slice(&6u32.to_le_bytes()); // FLOAT32
        gguf.extend_from_slice(&1_000_000.0f32.to_bits().to_le_bytes());

        let hdr = parse_gguf_header(&gguf).expect("parse gguf");
        assert_eq!(hdr.version, 3);
        assert_eq!(hdr.tensor_count, 291);
        assert_eq!(hdr.architecture, "qwen2");
        assert_eq!(
            hdr.metadata.get("qwen2.block_count").map(String::as_str),
            Some("28")
        );

        // Deterministic state_hash & Export Run Packs
        let mut a = MlopsPreFlightSim::default();
        let mut b = MlopsPreFlightSim::new(42);
        assert_eq!(a.state_hash(), b.state_hash());
        let pack = a.export_run_pack();
        assert!(pack.accelerate_config_yaml.contains("FSDP"));
        assert!(pack.trl_sft_python.contains("LoraConfig"));
        assert!(pack.vllm_serve_cmd.contains("vllm serve"));
        assert!(pack.entrenar_apr_toml.contains("[training]"));
        assert!(pack.k8s_gpu_job_yaml.contains("/dev/shm"));
        assert!(pack.k8s_gpu_job_yaml.contains("NCCL_DEBUG"));
        assert_eq!(pack.receipt_sha256.len(), 64);

        // Verify all 10 model presets & 7 GPU presets present
        assert_eq!(model_presets().len(), 10);
        assert_eq!(gpu_presets().len(), 7);
        assert!(a.checks().iter().all(|c| c.passed));
        let st = a.export_state();
        b.import_state(&st).expect("import");
        a.step_tick(0.016);
        b.step_tick(0.016);
        assert_eq!(a.state_hash(), b.state_hash());
    }

    #[test]
    fn distributed_chinchilla_and_classic_mlops_suite() {
        let model = find_model("llama-3.1-70b").unwrap();
        let h100 = find_gpu("h100-80gb").unwrap();
        let train_cfg = TrainingConfig {
            method: TrainMethod::Dpo {
                rank: 16,
                use_lora_ref_disable: true,
            },
            optimizer: OptimizerKind::GaLore { rank_ratio: 0.25 },
            checkpoint: ActivationCheckpoint::Selective,
            chunked_ce: true,
            micro_batch_size: 2,
            seq_len: 4096,
        };
        let dist = compute_distributed_plan(
            &model,
            &h100,
            &train_cfg,
            &DistributedConfig {
                dp: 4,
                tp: 4,
                pp: 2,
                cp: 1,
                sharding: ShardingMode::Zero3Fsdp,
                schedule: PipelineSchedule::OneF1B,
                num_microbatches: 8,
                interconnect: Interconnect::NvLink,
            },
        );
        assert_eq!(dist.world_size, 32);
        assert!((dist.pipeline_bubble_fraction - (1.0 / 9.0)).abs() < 1e-6);
        assert!(dist.fits_per_gpu);

        let ch = compute_chinchilla_lifecycle(8.0, 15.0, &h100, 0.45, 70.0);
        assert!(ch.overtrain_ratio > 90.0);
        assert!(ch.training_cost_usd > 0.0);
        assert!(ch.breakeven_billion_infer_tokens.is_finite());

        let sla = compute_serving_sla(40.0, 20.0, 2, 1.0, 1.0);
        assert!(!sla.saturated);
        assert!(sla.p99_ms > sla.mean_total_ms);
        assert!(compute_serving_sla(500.0, 20.0, 2, 1.0, 1.0).saturated);

        let drift = compute_drift_metrics(
            &[0.5, 0.3, 0.2],
            &[0.15, 0.35, 0.50],
            &[0.85, 0.70, 0.60],
            &[0.65, 0.68, 0.55],
            7.0,
        );
        assert!(drift.retrain_recommended);

        let ab = compute_ab_test(0.10, 0.01, 0.7, 5200, 4800);
        assert!(ab.cuped_n_per_arm < ab.raw_n_per_arm);
        assert!(ab.srm_detected);
    }

    #[test]
    fn complete_branch_and_error_coverage() {
        // All 14 QuantFormat variants
        for q in [
            QuantFormat::F16,
            QuantFormat::Bf16,
            QuantFormat::Fp8,
            QuantFormat::Q8_0,
            QuantFormat::Q6K,
            QuantFormat::Q5KM,
            QuantFormat::Q4KM,
            QuantFormat::Iq4Xs,
            QuantFormat::Iq3S,
            QuantFormat::Iq2Xxs,
            QuantFormat::Mxfp4,
            QuantFormat::Nvfp4,
            QuantFormat::Nf4,
            QuantFormat::Nf4DoubleQuant,
        ] {
            assert!(q.bits_per_param() > 0.0);
            assert!(!q.label().is_empty());
        }

        let gemma = find_model("gemma-2-9b").unwrap();
        let rtx = find_gpu("rtx-4090").unwrap();
        assert!(find_model("nonexistent").is_none());
        assert!(find_gpu("nonexistent").is_none());

        // Exercise all OptimizerKind, TrainMethod, ActivationCheckpoint variants
        for (method, opt, ckpt) in [
            (
                TrainMethod::LoRa {
                    rank: 8,
                    target_all_linear: false,
                },
                OptimizerKind::AdamW { fp32_grads: true },
                ActivationCheckpoint::NoneStandard,
            ),
            (
                TrainMethod::QLoRa {
                    rank: 8,
                    target_all_linear: true,
                    double_quant: false,
                },
                OptimizerKind::Adafactor,
                ActivationCheckpoint::NoneFlash,
            ),
            (
                TrainMethod::Dpo {
                    rank: 8,
                    use_lora_ref_disable: false,
                },
                OptimizerKind::SgdMomentum,
                ActivationCheckpoint::Selective,
            ),
            (
                TrainMethod::Grpo {
                    rank: 8,
                    group_size: 4,
                    use_lora_ref_disable: true,
                },
                OptimizerKind::AdamW8Bit,
                ActivationCheckpoint::Full,
            ),
            (
                TrainMethod::Grpo {
                    rank: 8,
                    group_size: 4,
                    use_lora_ref_disable: false,
                },
                OptimizerKind::AdamW8Bit,
                ActivationCheckpoint::Full,
            ),
        ] {
            let rep = compute_training_vram(
                &gemma,
                &rtx,
                &TrainingConfig {
                    method,
                    optimizer: opt,
                    checkpoint: ckpt,
                    chunked_ce: false,
                    micro_batch_size: 1,
                    seq_len: 512,
                },
            );
            assert!(rep.total_gib > 0.0);
        }
    }

    #[test]
    fn sharding_and_inference_edge_coverage() {
        let gemma = find_model("gemma-2-9b").unwrap();
        let rtx = find_gpu("rtx-4090").unwrap();
        // Exercise all ShardingMode, PipelineSchedule, Interconnect, pp=1, dp=1, tp=1
        let tcfg = TrainingConfig {
            method: TrainMethod::FullFt,
            optimizer: OptimizerKind::AdamW { fp32_grads: false },
            checkpoint: ActivationCheckpoint::Full,
            chunked_ce: false,
            micro_batch_size: 1,
            seq_len: 512,
        };
        for (sharding, sched, ic, dp, tp, pp) in [
            (
                ShardingMode::None,
                PipelineSchedule::GPipe,
                Interconnect::InfiniBand,
                1,
                1,
                1,
            ),
            (
                ShardingMode::Zero1,
                PipelineSchedule::OneF1B,
                Interconnect::Pcie4,
                2,
                1,
                1,
            ),
            (
                ShardingMode::Zero2,
                PipelineSchedule::GPipe,
                Interconnect::NvLink,
                2,
                2,
                2,
            ),
        ] {
            let d = compute_distributed_plan(
                &gemma,
                &rtx,
                &tcfg,
                &DistributedConfig {
                    dp,
                    tp,
                    pp,
                    cp: 1,
                    sharding,
                    schedule: sched,
                    num_microbatches: 4,
                    interconnect: ic,
                },
            );
            assert!(d.per_gpu_vram_gib > 0.0);
        }

        // Sliding window + Int8 KV + seq_len=0 edge + Chinchilla equal-size breakeven
        let inf_gemma = compute_inference_roofline(
            &gemma,
            &rtx,
            &InferenceConfig {
                weight_quant: QuantFormat::Q4KM,
                kv_dtype: KvCacheDtype::Int8,
                batch_size: 1,
                prompt_tokens: 512,
                seq_len: 8192,
                paged_block_size: 16,
            },
        );
        assert!(inf_gemma.kv_cache_gib > 0.0);
        let inf_zero = compute_inference_roofline(
            &gemma,
            &rtx,
            &InferenceConfig {
                weight_quant: QuantFormat::Q4KM,
                kv_dtype: KvCacheDtype::Fp16,
                batch_size: 1,
                prompt_tokens: 0,
                seq_len: 0,
                paged_block_size: 16,
            },
        );
        assert_eq!(inf_zero.max_batch_before_oom, 0);
        assert!(compute_chinchilla_lifecycle(7.0, 1.0, &rtx, 0.4, 7.0)
            .breakeven_billion_infer_tokens
            .is_infinite());
    }

    #[test]
    fn classic_config_and_gguf_error_coverage() {
        // Classic MLOps edge cases
        let no_pos = compute_pr_metrics(&[(0.2, false)], 0.5, 1.0, 1.0);
        assert_eq!(no_pos.step_ap, 0.0);
        let hi_thr = compute_pr_metrics(&[(0.4, true), (0.3, false)], 0.99, 1.0, 1.0);
        assert_eq!(hi_thr.precision_at_threshold, 0.0);
        let zero_ab = compute_ab_test(0.1, 0.01, 0.5, 0, 0);
        assert_eq!(zero_ab.srm_chi2, 0.0);

        // HF config.json error & tie_word_embeddings=true paths
        assert!(parse_hf_config_json("{}").is_err());
        assert!(parse_hf_config_json(r#"{"num_hidden_layers": 12}"#).is_err());
        assert!(parse_hf_config_json(r#"{"num_hidden_layers": 12, "hidden_size": 768}"#).is_err());
        assert!(parse_hf_config_json(
            r#"{"num_hidden_layers": "bad", "hidden_size": 768, "num_attention_heads": 12}"#
        )
        .is_err());
        let tied = parse_hf_config_json(
            r#"{"num_hidden_layers": 12, "hidden_size": 768, "num_attention_heads": 12, "tie_word_embeddings": true, "kv_lora_rank": 512, "qk_rope_head_dim": 64}"#,
        )
        .expect("tied hf config");
        assert!(tied.tie_word_embeddings);
        assert_eq!(tied.mla_kv_dim, Some(576));

        // GGUF error & UINT64 / unknown-type / truncated KV paths
        assert!(parse_gguf_header(b"short").is_err());
        assert!(parse_gguf_header(&[0u8; 24]).is_err());
        let mut bad_ver = b"GGUF".to_vec();
        bad_ver.extend_from_slice(&1u32.to_le_bytes());
        bad_ver.extend_from_slice(&[0u8; 16]);
        assert!(parse_gguf_header(&bad_ver).is_err());

        // GGUF v2 with UINT64 + unknown vtype + truncated key/vtype
        let mut g2 = b"GGUF".to_vec();
        g2.extend_from_slice(&2u32.to_le_bytes());
        g2.extend_from_slice(&10u64.to_le_bytes());
        g2.extend_from_slice(&3u64.to_le_bytes());
        let k1 = b"k_u64";
        g2.extend_from_slice(&(k1.len() as u64).to_le_bytes());
        g2.extend_from_slice(k1);
        g2.extend_from_slice(&10u32.to_le_bytes()); // UINT64
        g2.extend_from_slice(&999u64.to_le_bytes());
        let k2 = b"k_unk";
        g2.extend_from_slice(&(k2.len() as u64).to_le_bytes());
        g2.extend_from_slice(k2);
        g2.extend_from_slice(&99u32.to_le_bytes()); // unknown -> break
        let h2 = parse_gguf_header(&g2).expect("gguf v2");
        assert_eq!(h2.architecture, "unknown");
        assert_eq!(h2.metadata.get("k_u64").map(String::as_str), Some("999"));

        let mut g_trunc = b"GGUF".to_vec();
        g_trunc.extend_from_slice(&3u32.to_le_bytes());
        g_trunc.extend_from_slice(&0u64.to_le_bytes());
        g_trunc.extend_from_slice(&2u64.to_le_bytes());
        assert!(parse_gguf_header(&g_trunc).is_ok());
        // Key present but vtype missing
        g_trunc.extend_from_slice(&1u64.to_le_bytes());
        g_trunc.push(b'x');
        assert!(parse_gguf_header(&g_trunc).is_ok());
    }

    #[test]
    fn export_manifest_and_import_coverage() {
        // ExportRunPack with chunked_ce=false, Fp16, Int8
        let mut sim = MlopsPreFlightSim::default();
        assert_eq!(sim.meta().domain, "mlops");
        sim.train_cfg.chunked_ce = false;
        sim.infer_cfg.kv_dtype = KvCacheDtype::Fp16;
        assert!(sim.export_run_pack().vllm_serve_cmd.contains("auto"));
        sim.infer_cfg.kv_dtype = KvCacheDtype::Int8;
        assert!(sim
            .export_run_pack()
            .vllm_serve_cmd
            .contains("--kv-cache-dtype auto"));

        // ManifestCap full coverage
        let diff = sim
            .apply_manifest("# comment\n\nmodel=llama-3.1-8b\ngpu=h100-80gb\nseq_len=8192\nmodel=nope\ngpu=nope\nseq_len=bad\nother=1\nnoequals\n")
            .expect("manifest");
        assert_eq!(diff.applied.len(), 3);
        assert_eq!(diff.rejected.len(), 5);
        assert!(sim.export_manifest().contains("model=llama-3.1-8b"));
        assert!(sim.apply_manifest("invalid_only").is_err());

        // Import state with unknown preset_id
        let mut st = sim.export_state();
        st.preset_id = "custom-unknown".into();
        st.params.clear();
        sim.import_state(&st).expect("import");

        // Verify Pixar GpuTheaterSnapshot
        let snap = sim.snapshot();
        assert!(snap.hbm_total_ratio > 0.0);
        assert!(snap.roofline_ridge_flops_per_byte > 0.0);
        assert!(snap.sm_utilization >= 0.0 && snap.sm_utilization <= 1.0);
    }

    #[test]
    fn audit_fixes_physics_gguf_vtypes_moe_and_dynamic_exports() {
        // 1. Hardware specs: A100/H100 79.15 GiB, M4 Max 96 GiB/36 TFLOPS, M3 Ultra 144 GiB/54 TFLOPS, FP8 fallback
        let a100 = find_gpu("a100-80gb").unwrap();
        let h100 = find_gpu("h100-80gb").unwrap();
        let m4 = find_gpu("m4-max-128gb").unwrap();
        let m3 = find_gpu("m3-ultra-192gb").unwrap();
        assert!((a100.vram_gib - 79.15).abs() < 1e-6);
        assert!((h100.vram_gib - 79.15).abs() < 1e-6);
        assert!((m4.vram_gib - 96.0).abs() < 1e-6 && (m4.bf16_tflops - 36.0).abs() < 1e-6);
        assert!((m3.vram_gib - 144.0).abs() < 1e-6 && (m3.bf16_tflops - 54.0).abs() < 1e-6);
        assert!((a100.effective_tflops(QuantFormat::Fp8) - 312.0).abs() < 1e-6);
        assert!((h100.effective_tflops(QuantFormat::Fp8) - 1979.0).abs() < 1e-6);

        // 2. 1F1B activations are NOT divided by pp, and LoRA dp_comm scales by trainable_params
        let q7 = find_model("qwen2.5-7b").unwrap();
        let lora_cfg = TrainingConfig {
            method: TrainMethod::LoRa {
                rank: 16,
                target_all_linear: true,
            },
            optimizer: OptimizerKind::AdamW { fp32_grads: false },
            checkpoint: ActivationCheckpoint::Full,
            chunked_ce: true,
            micro_batch_size: 2,
            seq_len: 2048,
        };
        let d_pp1 = compute_distributed_plan(
            &q7,
            &h100,
            &lora_cfg,
            &DistributedConfig {
                dp: 4,
                tp: 1,
                pp: 1,
                cp: 1,
                sharding: ShardingMode::Zero1,
                schedule: PipelineSchedule::OneF1B,
                num_microbatches: 4,
                interconnect: Interconnect::NvLink,
            },
        );
        let d_pp2 = compute_distributed_plan(
            &q7,
            &h100,
            &lora_cfg,
            &DistributedConfig {
                dp: 4,
                tp: 1,
                pp: 2,
                cp: 1,
                sharding: ShardingMode::Zero1,
                schedule: PipelineSchedule::OneF1B,
                num_microbatches: 4,
                interconnect: Interconnect::NvLink,
            },
        );
        // LoRA dp_comm is tiny (< 0.5 GB/step, NOT 15 GB/step) and halves with pp=2
        assert!(d_pp1.collective_comm_gb_per_step < 0.5);
        assert!(d_pp2.collective_comm_gb_per_step < d_pp1.collective_comm_gb_per_step);
    }

    #[test]
    fn audit_fixes_moe_ties_and_hf_config() {
        let h100 = find_gpu("h100-80gb").unwrap();
        // 3. MoE batch decode scales weights read smoothly with batch size B; Gemma-2 50% sliding/50% global KV
        let ds = find_model("deepseek-v3").unwrap();
        let inf_b1 = compute_inference_roofline(
            &ds,
            &h100,
            &InferenceConfig {
                weight_quant: QuantFormat::Fp8,
                kv_dtype: KvCacheDtype::Fp8,
                batch_size: 1,
                prompt_tokens: 512,
                seq_len: 2048,
                paged_block_size: 16,
            },
        );
        let inf_b16 = compute_inference_roofline(
            &ds,
            &h100,
            &InferenceConfig {
                weight_quant: QuantFormat::Fp8,
                kv_dtype: KvCacheDtype::Fp8,
                batch_size: 16,
                prompt_tokens: 512,
                seq_len: 2048,
                paged_block_size: 16,
            },
        );
        assert!(inf_b16.tpot_ms > inf_b1.tpot_ms);

        // 4. Tied-score grouping in compute_pr_metrics (sklearn parity) & multi-server Sakasegawa Kingman
        let tied = vec![(0.8, true), (0.8, false), (0.5, true), (0.5, false)];
        let pr_tied = compute_pr_metrics(&tied, 0.5, 1.0, 1.0);
        // At score 0.8: TP=1, FP=1 -> R=0.5, P=0.5. At score 0.5: TP=2, FP=2 -> R=1.0, P=0.5. Step AP = 0.5!
        assert!((pr_tied.step_ap - 0.5).abs() < 1e-9);
        let s1 = compute_serving_sla(40.0, 20.0, 1, 1.0, 1.0);
        let s4 = compute_serving_sla(160.0, 20.0, 4, 1.0, 1.0);
        // Same rho=0.80, but 4 servers have strictly lower Sakasegawa queueing delay than 1 server!
        assert!(s4.mean_queue_ms < s1.mean_queue_ms);

        // 5. HF config.json MoE keys (`num_local_experts` + `num_experts_per_tok`) & `n_routed_experts`
        let mixtral_json = r#"{
            "model_type": "mixtral",
            "num_hidden_layers": 32,
            "hidden_size": 4096,
            "num_attention_heads": 32,
            "num_key_value_heads": 8,
            "intermediate_size": 14336,
            "vocab_size": 32000,
            "num_local_experts": 8,
            "num_experts_per_tok": 2
        }"#;
        let mix = parse_hf_config_json(mixtral_json).expect("parse mixtral moe");
        assert!(mix.total_params_b > 40.0 && mix.active_params_b < 16.0);
    }

    #[test]
    fn audit_fixes_gguf_vtypes() {
        // 6. GGUF header parsing across ALL vtypes 0..=12 (UINT8..FLOAT64 + STRING + ARRAY of fixed & strings)
        let mut gguf = b"GGUF".to_vec();
        gguf.extend_from_slice(&3u32.to_le_bytes());
        gguf.extend_from_slice(&12u64.to_le_bytes());
        gguf.extend_from_slice(&17u64.to_le_bytes());
        let push_str = |buf: &mut Vec<u8>, s: &str| {
            buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
            buf.extend_from_slice(s.as_bytes());
        };
        // vtype 0 UINT8
        push_str(&mut gguf, "k0");
        gguf.extend_from_slice(&0u32.to_le_bytes());
        gguf.push(7u8);
        // vtype 1 INT8
        push_str(&mut gguf, "k1");
        gguf.extend_from_slice(&1u32.to_le_bytes());
        gguf.push((-3i8) as u8);
        // vtype 2 UINT16
        push_str(&mut gguf, "k2");
        gguf.extend_from_slice(&2u32.to_le_bytes());
        gguf.extend_from_slice(&42u16.to_le_bytes());
        // vtype 3 INT16
        push_str(&mut gguf, "k3");
        gguf.extend_from_slice(&3u32.to_le_bytes());
        gguf.extend_from_slice(&(-9i16).to_le_bytes());
        // vtype 5 INT32
        push_str(&mut gguf, "k5");
        gguf.extend_from_slice(&5u32.to_le_bytes());
        gguf.extend_from_slice(&(-123i32).to_le_bytes());
        // vtype 7 BOOL
        push_str(&mut gguf, "k7");
        gguf.extend_from_slice(&7u32.to_le_bytes());
        gguf.push(1u8);
        // vtype 9 ARRAY of UINT32 (2 elems)
        push_str(&mut gguf, "k9_u32");
        gguf.extend_from_slice(&9u32.to_le_bytes());
        gguf.extend_from_slice(&4u32.to_le_bytes());
        gguf.extend_from_slice(&2u64.to_le_bytes());
        gguf.extend_from_slice(&10u32.to_le_bytes());
        gguf.extend_from_slice(&20u32.to_le_bytes());
        // vtype 9 ARRAY of UINT8, UINT16, UINT64 (1 elem each)
        push_str(&mut gguf, "k9_u8");
        gguf.extend_from_slice(&9u32.to_le_bytes());
        gguf.extend_from_slice(&0u32.to_le_bytes());
        gguf.extend_from_slice(&1u64.to_le_bytes());
        gguf.push(5u8);
        push_str(&mut gguf, "k9_u16");
        gguf.extend_from_slice(&9u32.to_le_bytes());
        gguf.extend_from_slice(&2u32.to_le_bytes());
        gguf.extend_from_slice(&1u64.to_le_bytes());
        gguf.extend_from_slice(&5u16.to_le_bytes());
        push_str(&mut gguf, "k9_u64");
        gguf.extend_from_slice(&9u32.to_le_bytes());
        gguf.extend_from_slice(&10u32.to_le_bytes());
        gguf.extend_from_slice(&1u64.to_le_bytes());
        gguf.extend_from_slice(&5u64.to_le_bytes());
        // vtype 9 ARRAY of STRING (2 elems)
        push_str(&mut gguf, "k9_str");
        gguf.extend_from_slice(&9u32.to_le_bytes());
        gguf.extend_from_slice(&8u32.to_le_bytes());
        gguf.extend_from_slice(&2u64.to_le_bytes());
        push_str(&mut gguf, "tok0");
        push_str(&mut gguf, "tok1");
        // vtype 11 INT64
        push_str(&mut gguf, "k11");
        gguf.extend_from_slice(&11u32.to_le_bytes());
        gguf.extend_from_slice(&(-555i64).to_le_bytes());
        // vtype 12 FLOAT64
        push_str(&mut gguf, "k12");
        gguf.extend_from_slice(&12u32.to_le_bytes());
        gguf.extend_from_slice(&3.5f64.to_bits().to_le_bytes());
        // general.architecture AFTER arrays (proves arrays did NOT abort early!)
        push_str(&mut gguf, "general.architecture");
        gguf.extend_from_slice(&8u32.to_le_bytes());
        push_str(&mut gguf, "llama");
        // vtype 9 ARRAY of unsupported nested elem_type 99 -> breaks cleanly
        push_str(&mut gguf, "k9_bad");
        gguf.extend_from_slice(&9u32.to_le_bytes());
        gguf.extend_from_slice(&99u32.to_le_bytes());
        gguf.extend_from_slice(&1u64.to_le_bytes());

        let hdr = parse_gguf_header(&gguf).expect("parse full gguf vtypes");
        assert_eq!(hdr.architecture, "llama");
        assert_eq!(hdr.metadata.get("k7").map(String::as_str), Some("true"));
        assert_eq!(
            hdr.metadata.get("k9_str").map(String::as_str),
            Some("[array:2]")
        );
    }

    #[test]
    fn audit_fixes_dynamic_exports() {
        // 7. Dynamic accelerate, trl, and Indexed K8s Job (> 8 GPUs) exports
        let mut sim = MlopsPreFlightSim::default();
        for (sharding, expect_acc) in [
            (ShardingMode::None, "MULTI_GPU"),
            (ShardingMode::Zero1, "zero_stage: 1"),
            (ShardingMode::Zero2, "zero_stage: 2"),
            (ShardingMode::Zero3Fsdp, "FULL_SHARD"),
        ] {
            sim.dist_cfg.sharding = sharding;
            assert!(sim
                .export_run_pack()
                .accelerate_config_yaml
                .contains(expect_acc));
        }
        sim.train_cfg.method = TrainMethod::FullFt;
        sim.train_cfg.checkpoint = ActivationCheckpoint::NoneFlash;
        let p_full = sim.export_run_pack();
        assert!(p_full.trl_sft_python.contains("Full fine-tuning"));
        assert!(p_full
            .trl_sft_python
            .contains("gradient_checkpointing=False"));

        sim.train_cfg.method = TrainMethod::LoRa {
            rank: 32,
            target_all_linear: false,
        };
        assert!(sim
            .export_run_pack()
            .trl_sft_python
            .contains("r=32, lora_alpha=64"));
        sim.train_cfg.method = TrainMethod::LoRa {
            rank: 16,
            target_all_linear: true,
        };
        assert!(sim
            .export_run_pack()
            .trl_sft_python
            .contains("\"all-linear\""));
        sim.train_cfg.method = TrainMethod::QLoRa {
            rank: 8,
            target_all_linear: false,
            double_quant: false,
        };
        assert!(sim
            .export_run_pack()
            .trl_sft_python
            .contains("r=8, lora_alpha=16"));
        sim.train_cfg.method = TrainMethod::Dpo {
            rank: 16,
            use_lora_ref_disable: true,
        };
        assert!(sim
            .export_run_pack()
            .trl_sft_python
            .contains("r=16, lora_alpha=32"));

        // World size 16 -> Indexed Job with parallelism: 2 and nvidia.com/gpu: "8"
        sim.dist_cfg.dp = 4;
        sim.dist_cfg.tp = 4;
        let p_idx = sim.export_run_pack();
        assert!(p_idx.k8s_gpu_job_yaml.contains("completionMode: Indexed"));
        assert!(p_idx.k8s_gpu_job_yaml.contains("parallelism: 2"));
        assert!(p_idx.k8s_gpu_job_yaml.contains("nvidia.com/gpu: \"8\""));
    }

    #[test]
    fn eval_leakage_and_feature_store_falsifiers_and_state_patches_round_trip() {
        // Evaluation Leakage Lab: zero leakage vs moderate vs severe vs catastrophic
        let clean = compute_eval_leakage(0.78, 0, 50_000, 0.0, 0.0, 0.5);
        assert_eq!(clean.leakage_severity, "NONE");
        assert!(clean.optimism_bias < 1e-9);
        assert!((clean.leaky_val_auc - clean.honest_prod_auc).abs() < 1e-9);

        let moderate = compute_eval_leakage(0.78, 2_000, 50_000, 0.05, 0.1, 0.5);
        assert_eq!(moderate.leakage_severity, "MODERATE");
        assert!(moderate.leaky_val_auc > moderate.honest_prod_auc);

        let severe = compute_eval_leakage(0.75, 10_000, 50_000, 0.20, 0.25, 0.6);
        assert_eq!(severe.leakage_severity, "SEVERE");

        let cat = compute_eval_leakage(0.72, 40_000, 50_000, 0.50, 0.80, 0.85);
        assert_eq!(cat.leakage_severity, "CATASTROPHIC");
        assert!(cat.optimism_bias >= 0.10);
        assert!(cat.effective_target_leak_gain > moderate.effective_target_leak_gain);

        // Feature Store Online/Offline Skew & Cache Budget: RAM scaling, TTL skew, 1-(1-p)^K fanout
        let fs_1 = compute_feature_store(10_000_000, 64, 8, 2, 16.0, 1.0, 0.05, 1, 2.0, 10.0, 0.98);
        let fs_20 =
            compute_feature_store(20_000_000, 64, 8, 2, 16.0, 24.0, 0.05, 20, 2.0, 10.0, 0.90);
        assert!((fs_20.online_ram_gib / fs_1.online_ram_gib - 2.0).abs() < 1e-6);
        assert!(fs_20.exceeds_ram_budget);
        assert!(!fs_1.exceeds_ram_budget);
        assert!(fs_20.ttl_staleness_error > fs_1.ttl_staleness_error);
        assert!(fs_20.freshness_score < fs_1.freshness_score);
        assert!((fs_1.fanout_p99_breach_prob - 0.01).abs() < 1e-9);
        assert!((fs_20.fanout_p99_breach_prob - (1.0 - 0.99_f64.powi(20))).abs() < 1e-9);
        assert!(fs_20.hydrated_p99_ms > fs_1.hydrated_p99_ms);

        // Full sim-state-v1 patches round-trip across gpu, method, quant, sharding
        let mut sim = MlopsPreFlightSim::new(55);
        for (method, quant, sharding, gpu_id) in [
            (
                TrainMethod::FullFt,
                QuantFormat::Bf16,
                ShardingMode::None,
                "h100-80gb",
            ),
            (
                TrainMethod::LoRa {
                    rank: 16,
                    target_all_linear: true,
                },
                QuantFormat::Fp8,
                ShardingMode::Zero1,
                "h200-141gb",
            ),
            (
                TrainMethod::Dpo {
                    rank: 16,
                    use_lora_ref_disable: true,
                },
                QuantFormat::Q8_0,
                ShardingMode::Zero2,
                "b200-192gb",
            ),
            (
                TrainMethod::Grpo {
                    rank: 16,
                    group_size: 8,
                    use_lora_ref_disable: true,
                },
                QuantFormat::Iq4Xs,
                ShardingMode::Zero3Fsdp,
                "rtx-4090",
            ),
            (
                TrainMethod::QLoRa {
                    rank: 16,
                    target_all_linear: true,
                    double_quant: true,
                },
                QuantFormat::Q4KM,
                ShardingMode::Zero3Fsdp,
                "a100-80gb",
            ),
        ] {
            sim.train_cfg.method = method;
            sim.infer_cfg.weight_quant = quant;
            sim.dist_cfg.sharding = sharding;
            sim.gpu = find_gpu(gpu_id).expect("gpu");
            let exported = sim.export_state();
            let mut restored = MlopsPreFlightSim::new(1);
            restored.import_state(&exported).expect("import patches");
            assert_eq!(restored.gpu.id, gpu_id);
            assert_eq!(restored.dist_cfg.sharding, sharding);
            assert_eq!(restored.infer_cfg.weight_quant, quant);
        }
        let mut empty_patches = sim.export_state();
        empty_patches.patches = Some(std::collections::BTreeMap::new());
        sim.import_state(&empty_patches).expect("empty patches ok");
        empty_patches.patches = None;
        sim.import_state(&empty_patches).expect("none patches ok");
    }

    #[test]
    fn track_e_mlops_lab_pack_verifies_and_exports_coursera() {
        let pack = flagship_lab_pack();
        let mut starter = MlopsPreFlightSim::new(4201);
        let mut solution = MlopsPreFlightSim::new(4201);
        let rep = sim_contract_core::verify_lab_pack(&pack, &mut starter, &mut solution)
            .expect("mlops lab pack must verify starter-fail and solution-pass");
        assert!(rep.passed);
        assert_eq!(rep.starter_failed_checks.len(), 3);
        assert_eq!(rep.solution_passed_checks.len(), 3);
        let md =
            sim_contract_core::export_coursera_markdown(&pack, "https://interactive.paiml.com")
                .expect("coursera export");
        assert!(md.contains("lab-mlops-oom-to-qlora"));
        assert!(md.contains("https://interactive.paiml.com/simulations/llm-gpu-theater/#s="));
        assert!(md.contains("mlops-q1-train-gib"));
        assert!(starter
            .export_state()
            .patches
            .as_ref()
            .is_some_and(|p| p.get("chunked_ce").map(String::as_str) == Some("false")));
        assert!(solution
            .export_state()
            .patches
            .as_ref()
            .is_some_and(|p| p.get("chunked_ce").map(String::as_str) == Some("true")));
    }

    #[test]
    fn hf_config_sizes_out_of_range_are_refused() {
        let cfg = |layers: &str, extra: &str| {
            parse_hf_config_json(&format!(
                r#"{{"num_hidden_layers": {layers}, "hidden_size": 4096, "num_attention_heads": 32{extra}}}"#
            ))
        };
        assert!(cfg("32", "").is_ok());
        for bad in [
            "4000000000",
            "18446744073709551615",
            "99999999999999999999999",
        ] {
            let err = cfg(bad, "").expect_err(bad);
            assert!(err.contains("num_hidden_layers"), "{err}");
            let err = cfg("32", &format!(", \"vocab_size\": {bad}")).expect_err(bad);
            assert!(err.contains("vocab_size"), "{err}");
            let err = cfg("32", &format!(", \"kv_lora_rank\": {bad}")).expect_err(bad);
            assert!(err.contains("kv_lora_rank"), "{err}");
        }
        // The largest accepted sizes go through every estimate without overflow.
        let max = r#"16777216"#;
        let big = parse_hf_config_json(&format!(
            r#"{{"num_hidden_layers":{max},"hidden_size":{max},"num_attention_heads":{max},"head_dim":{max},"intermediate_size":{max},"vocab_size":{max},"num_local_experts":{max},"num_experts_per_tok":{max}}}"#
        ))
        .expect("largest sizes");
        let mut sim = MlopsPreFlightSim::new(1);
        sim.model = big;
        assert!(sim.export_run_pack().finops_receipt_md.contains("SHA-256"));
    }

    #[test]
    fn exported_commands_use_values_their_tools_accept() {
        let mut sim = MlopsPreFlightSim::new(1);
        // vLLM serves a Hugging Face repository; `--kv-cache-dtype` has no `int8`.
        let pack = sim.export_run_pack();
        assert!(pack.vllm_serve_cmd.starts_with("vllm serve Qwen/Qwen2.5-"));
        sim.infer_cfg.kv_dtype = KvCacheDtype::Int8;
        assert!(sim
            .export_run_pack()
            .vllm_serve_cmd
            .contains("--kv-cache-dtype auto "));
        for m in model_presets() {
            sim.model = m;
            assert!(sim.export_run_pack().vllm_serve_cmd.contains('/'));
        }
        // A Kubernetes name holds only lower-case letters, digits and '-'.
        sim.model = parse_hf_config_json(
            r#"{"model_type": "Qwen2_MoE\n", "num_hidden_layers": 2, "hidden_size": 64, "num_attention_heads": 4}"#,
        )
        .expect("config");
        let pack = sim.export_run_pack();
        let name = pack
            .k8s_gpu_job_yaml
            .lines()
            .find_map(|l| l.strip_prefix("  name: "))
            .expect("name");
        assert!(name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
        assert!(pack.vllm_serve_cmd.starts_with("vllm serve path/to/model "));
        // The image is a placeholder: there is no public training image.
        assert!(pack
            .k8s_gpu_job_yaml
            .contains("image: registry.example.com/"));
        // Each training method names its own TRL trainer.
        sim.train_cfg.method = TrainMethod::FullFt;
        assert!(sim.export_run_pack().trl_sft_python.contains("SFTConfig("));
        sim.train_cfg.method = TrainMethod::Dpo {
            rank: 8,
            use_lora_ref_disable: true,
        };
        let dpo = sim.export_run_pack().trl_sft_python;
        assert!(dpo.contains("DPOConfig(") && dpo.contains("    max_length="));
        sim.train_cfg.method = TrainMethod::Grpo {
            rank: 8,
            group_size: 2,
            use_lora_ref_disable: true,
        };
        let grpo = sim.export_run_pack().trl_sft_python;
        assert!(grpo.contains("GRPOConfig(") && grpo.contains("    max_completion_length="));
    }

    fn config_with(extra: &str) -> Result<crate::presets::ModelSpec, String> {
        parse_hf_config_json(&format!(
            r#"{{{extra}"num_hidden_layers": 2, "hidden_size": 64, "num_attention_heads": 4}}"#
        ))
    }

    /// Whatever `model_type` says, the exported Job has a valid Kubernetes name and image.
    #[test]
    fn exported_kubernetes_names_are_valid() {
        let long = "x".repeat(200);
        let hyphen = format!("{}-----tail", "x".repeat(41));
        for model_type in ["", "___", "日本", "-a-", "Qwen2.5", &long, &hyphen] {
            let mut sim = MlopsPreFlightSim::new(1);
            sim.model = config_with(&format!(r#""model_type": "{model_type}", "#)).expect("config");
            let yaml = sim.export_run_pack().k8s_gpu_job_yaml;
            let name = yaml
                .lines()
                .find_map(|l| l.strip_prefix("  name: "))
                .expect("job name");
            assert!(
                name.len() <= 63 && name.starts_with("preflight-hf-"),
                "{name}"
            );
            assert!(!name.ends_with('-'), "{name}");
            assert!(
                name.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{name}"
            );
            let image = yaml
                .lines()
                .find_map(|l| l.trim().strip_prefix("image: "))
                .expect("image");
            assert!(!image.bytes().any(|b| b.is_ascii_uppercase()), "{image}");
        }
    }

    /// Only the config's own keys count, and a size is a whole number or an error.
    #[test]
    fn hf_config_reads_whole_numbers_at_the_top_level() {
        let m = config_with(
            r#""vision_config": {"hidden_size": 9, "model_type": "clip", "vocab_size": 7, "tie_word_embeddings": true, "x": [{"head_dim": 3}]}, "note": "say \"vocab_size\": 5, ok", "model_type": "llava", "head_dim": null, "#,
        )
        .expect("nested config");
        assert_eq!((m.hidden_size, m.vocab_size, m.head_dim), (64, 32_000, 16));
        assert_eq!(m.id, "hf-llava");
        assert!(!m.tie_word_embeddings);
        for bad in ["1e9", "4096.5", "-1", "\"12\"", "true", "{\"n\": 1}", "[3]"] {
            let err = config_with(&format!(r#""vocab_size": {bad}, "#)).expect_err(bad);
            assert!(err.contains("vocab_size"), "{bad}: {err}");
        }
        for broken in ["", "[]", "{\"num_hidden_layers", "{\"hidden_size\": \"é"] {
            assert!(parse_hf_config_json(broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn world_size_does_not_overflow() {
        let mut sim = MlopsPreFlightSim::new(1);
        sim.dist_cfg.dp = usize::MAX;
        sim.dist_cfg.tp = 2;
        sim.dist_cfg.cp = usize::MAX;
        assert!(sim.export_run_pack().finops_receipt_md.contains("SHA-256"));
    }

    /// A multimodal config keeps its language model under `text_config`.
    #[test]
    fn hf_config_reads_text_config() {
        let m = parse_hf_config_json(
            r#"{"vision_config": {"num_hidden_layers": 27, "vocab_size": 9, "text_config": {"hidden_size": 1}},
                "text_config": {"model_type": "gemma3_text", "num_hidden_layers": 34, "hidden_size": 2560,
                    "num_attention_heads": 8, "rope": {"vocab_size": 3}, "vocab_size": 262208, "head_dim": 256},
                "head_dim": null, "num_attention_heads": 16, "model_type": "gemma3", "intermediate_size": 7}"#,
        )
        .expect("gemma3 config");
        assert_eq!((m.num_layers, m.hidden_size, m.num_heads), (34, 2560, 16));
        assert_eq!((m.vocab_size, m.head_dim), (262_208, 256));
        assert_eq!(m.id, "hf-gemma3");
        let err = parse_hf_config_json(
            r#"{"vision_config": {"num_hidden_layers": 2, "hidden_size": 8, "num_attention_heads": 2}, "text_config": null}"#,
        )
        .expect_err("vision only");
        assert!(err.contains("num_hidden_layers"), "{err}");
    }
}
