//! Zero-toy-math LLM Fine-Tuning/Training VRAM, Distributed Parallelism (DP/TP/PP/CP/ZeRO/FSDP),
//! Inference Roofline + PagedAttention KV-Cache, and Chinchilla Lifecycle Cost (`GiB` internal math).

use crate::presets::{GpuSpec, ModelSpec, QuantFormat};

/// Exact binary Gibibyte (`1024^3` bytes).
pub const GIB: f64 = 1_073_741_824.0;
/// Fixed CUDA / cuBLAS / NCCL runtime workspace reserve (`1.5 GiB`).
pub const CUDA_WORKSPACE_GIB: f64 = 1.5;

/// Optimizer state byte-budget model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OptimizerKind {
    /// AMP AdamW: FP32 master (4B) + m (4B) + v (4B) = 12B opt + 2B or 4B grads + 2B weights = 16-18 B/param.
    AdamW { fp32_grads: bool },
    /// 8-bit AdamW: FP32 master (4B) + 8-bit m/v (2B) = 6 B/param opt states.
    AdamW8Bit,
    /// Adafactor factored second moments: 4 B/param opt states.
    Adafactor,
    /// SGD with FP32 master + momentum: 8 B/param opt states.
    SgdMomentum,
    /// GaLore low-rank gradient projection (`rank_ratio` in `(0, 1]`).
    GaLore { rank_ratio: f64 },
}

impl OptimizerKind {
    #[must_use]
    pub fn opt_bytes_per_param(self) -> f64 {
        match self {
            Self::AdamW { .. } => 12.0,
            Self::AdamW8Bit => 6.0,
            Self::Adafactor => 4.0,
            Self::SgdMomentum => 8.0,
            Self::GaLore { rank_ratio } => 4.0 + 8.0 * rank_ratio.clamp(0.05, 1.0),
        }
    }

    #[must_use]
    pub fn grad_bytes_per_param(self) -> f64 {
        match self {
            Self::AdamW { fp32_grads: true } => 4.0,
            _ => 2.0,
        }
    }
}

/// Megatron-LM (Korthikanti et al. MLSys '23) activation checkpointing modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationCheckpoint {
    /// `L * S * B * H * (34 + 5 * a * S / H)`
    NoneStandard,
    /// FlashAttention drops `5 * a * S / H` -> `34 * L * S * B * H`
    NoneFlash,
    /// Selective recomputation -> `14 * L * S * B * H`
    Selective,
    /// Full layer checkpointing -> `2 * L * S * B * H`
    Full,
}

/// Fine-tuning / alignment training method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainMethod {
    FullFt,
    LoRa {
        rank: usize,
        target_all_linear: bool,
    },
    QLoRa {
        rank: usize,
        target_all_linear: bool,
        double_quant: bool,
    },
    Dpo {
        rank: usize,
        use_lora_ref_disable: bool,
    },
    Grpo {
        rank: usize,
        group_size: usize,
        use_lora_ref_disable: bool,
    },
}

/// Training VRAM pre-flight request.
#[derive(Clone, Debug, PartialEq)]
pub struct TrainingConfig {
    pub method: TrainMethod,
    pub optimizer: OptimizerKind,
    pub checkpoint: ActivationCheckpoint,
    pub chunked_ce: bool,
    pub micro_batch_size: usize,
    pub seq_len: usize,
}

/// Detailed GiB breakdown of training / fine-tuning VRAM.
#[derive(Clone, Debug, PartialEq)]
pub struct TrainingVramReport {
    pub weights_gib: f64,
    pub ref_model_gib: f64,
    pub trainable_params: f64,
    pub grads_gib: f64,
    pub optimizer_gib: f64,
    pub activations_gib: f64,
    pub vocab_logits_gib: f64,
    pub workspace_gib: f64,
    pub total_gib: f64,
    pub fits_gpu: bool,
}

/// Exact GQA + optional all-linear LoRA trainable parameter count:
/// `L * sum_{m in targets} (d_in_m + d_out_m) * r`.
#[must_use]
pub fn lora_trainable_params(model: &ModelSpec, rank: usize, target_all_linear: bool) -> f64 {
    // f64 throughout: these products pass 2^32, where `usize` wraps on wasm32.
    let h = model.hidden_size as f64;
    let rank = rank as f64;
    let q_dim = model.num_heads as f64 * model.head_dim as f64;
    let kv_dim = model.num_kv_heads as f64 * model.head_dim as f64;
    let attn_per_layer = ((h + q_dim) + (h + kv_dim) + (h + kv_dim) + (q_dim + h)) * rank;
    let mlp_per_layer = if target_all_linear {
        3.0 * (h + model.intermediate_size as f64) * rank
    } else {
        0.0
    };
    model.num_layers as f64 * (attn_per_layer + mlp_per_layer)
}

/// What a training method loads and trains.
struct MethodFootprint {
    weights_bytes: f64,
    ref_bytes: f64,
    trainable_params: f64,
    batch_mult: usize,
}

/// Bytes of the frozen reference model, or none when it is the base with LoRA disabled.
fn reference_bytes(total_params: f64, use_lora_ref_disable: bool) -> f64 {
    if use_lora_ref_disable {
        0.0
    } else {
        total_params * 2.0
    }
}

fn method_footprint(
    model: &ModelSpec,
    cfg: &TrainingConfig,
    total_params: f64,
    embed_norm_params: f64,
) -> MethodFootprint {
    let (weights_bytes, ref_bytes, trainable_params, batch_mult) = match cfg.method {
        TrainMethod::FullFt => (total_params * 2.0, 0.0, total_params, 1usize),
        TrainMethod::LoRa {
            rank,
            target_all_linear,
        } => {
            let lora_p = lora_trainable_params(model, rank, target_all_linear);
            ((total_params + lora_p) * 2.0, 0.0, lora_p, 1)
        }
        TrainMethod::QLoRa {
            rank,
            target_all_linear,
            double_quant,
        } => {
            let bpp = if double_quant {
                QuantFormat::Nf4DoubleQuant.bits_per_param()
            } else {
                QuantFormat::Nf4.bits_per_param()
            };
            let lora_p = lora_trainable_params(model, rank, target_all_linear);
            let quant_body = (total_params - embed_norm_params).max(0.0) * (bpp / 8.0);
            let unquant_bf16 = (embed_norm_params + lora_p) * 2.0;
            (quant_body + unquant_bf16, 0.0, lora_p, 1)
        }
        TrainMethod::Dpo {
            rank,
            use_lora_ref_disable,
        } => {
            let lora_p = lora_trainable_params(model, rank, true);
            let ref_b = reference_bytes(total_params, use_lora_ref_disable);
            // DPO processes chosen + rejected pair
            ((total_params + lora_p) * 2.0, ref_b, lora_p, 2)
        }
        TrainMethod::Grpo {
            rank,
            group_size,
            use_lora_ref_disable,
        } => {
            let lora_p = lora_trainable_params(model, rank, true);
            let ref_b = reference_bytes(total_params, use_lora_ref_disable);
            (
                (total_params + lora_p) * 2.0,
                ref_b,
                lora_p,
                group_size.max(1),
            )
        }
    };
    MethodFootprint {
        weights_bytes,
        ref_bytes,
        trainable_params,
        batch_mult,
    }
}

/// Megatron-LM activations (Korthikanti et al. MLSys '23) for `b` sequences.
fn activation_bytes(model: &ModelSpec, cfg: &TrainingConfig, b: f64) -> f64 {
    let l = model.num_layers as f64;
    let s = cfg.seq_len as f64;
    let h = model.hidden_size as f64;
    let a = model.num_heads as f64;
    match cfg.checkpoint {
        ActivationCheckpoint::NoneStandard => l * s * b * h * (34.0 + 5.0 * a * s / h),
        ActivationCheckpoint::NoneFlash => 34.0 * l * s * b * h,
        ActivationCheckpoint::Selective => 14.0 * l * s * b * h,
        ActivationCheckpoint::Full => 2.0 * l * s * b * h,
    }
}

/// Estimate the training / fine-tuning VRAM breakdown in GiB.
#[must_use]
pub fn compute_training_vram(
    model: &ModelSpec,
    gpu: &GpuSpec,
    cfg: &TrainingConfig,
) -> TrainingVramReport {
    let total_params = model.total_params_b * 1e9;
    let embed_norm_params = (model.embed_and_head_params() + model.norm_params()).min(total_params);
    let footprint = method_footprint(model, cfg, total_params, embed_norm_params);
    let MethodFootprint {
        weights_bytes,
        ref_bytes,
        trainable_params,
        batch_mult,
    } = footprint;

    let grads_bytes = trainable_params * cfg.optimizer.grad_bytes_per_param();
    let opt_bytes = trainable_params * cfg.optimizer.opt_bytes_per_param();

    let s = cfg.seq_len as f64;
    let b = (cfg.micro_batch_size * batch_mult) as f64;
    let act_bytes = activation_bytes(model, cfg, b);

    // Vocab logits peak: raw FP32 CE = 4 * B * S * V vs chunked/Liger CE (512-token chunks)
    let v = model.vocab_size as f64;
    let logits_bytes = if cfg.chunked_ce {
        let chunk_tokens = (b * s).min(512.0);
        4.0 * chunk_tokens * v
    } else {
        4.0 * b * s * v
    };

    let weights_gib = weights_bytes / GIB;
    let ref_model_gib = ref_bytes / GIB;
    let grads_gib = grads_bytes / GIB;
    let optimizer_gib = opt_bytes / GIB;
    let activations_gib = act_bytes / GIB;
    let vocab_logits_gib = logits_bytes / GIB;
    let workspace_gib = CUDA_WORKSPACE_GIB;
    let total_gib = weights_gib
        + ref_model_gib
        + grads_gib
        + optimizer_gib
        + activations_gib
        + vocab_logits_gib
        + workspace_gib;

    TrainingVramReport {
        weights_gib,
        ref_model_gib,
        trainable_params,
        grads_gib,
        optimizer_gib,
        activations_gib,
        vocab_logits_gib,
        workspace_gib,
        total_gib,
        fits_gpu: total_gib <= gpu.vram_gib,
    }
}

/// ZeRO / FSDP sharding stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShardingMode {
    None,
    Zero1,
    Zero2,
    Zero3Fsdp,
}

/// Pipeline schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipelineSchedule {
    OneF1B,
    GPipe,
}

/// Cluster interconnect fabric.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interconnect {
    NvLink,
    InfiniBand,
    Pcie4,
}

impl Interconnect {
    #[must_use]
    pub fn bw_gb_s(self) -> f64 {
        match self {
            Self::NvLink => 900.0,
            Self::InfiniBand => 50.0,
            Self::Pcie4 => 32.0,
        }
    }
}

/// Distributed parallelism layout (`DP * TP * PP * CP` GPUs).
#[derive(Clone, Debug, PartialEq)]
pub struct DistributedConfig {
    pub dp: usize,
    pub tp: usize,
    pub pp: usize,
    pub cp: usize,
    pub sharding: ShardingMode,
    pub schedule: PipelineSchedule,
    pub num_microbatches: usize,
    pub interconnect: Interconnect,
}

/// Per-GPU sharded memory, pipeline bubble, collective comm volume, and MFU estimate.
#[derive(Clone, Debug, PartialEq)]
pub struct DistributedPlanReport {
    pub world_size: usize,
    pub per_gpu_vram_gib: f64,
    pub fits_per_gpu: bool,
    pub pipeline_bubble_fraction: f64,
    pub collective_comm_gb_per_step: f64,
    pub estimated_mfu: f64,
}

/// Per-GPU divisors for (weights, gradients, optimizer state) under a sharding mode.
fn shard_divisors(mode: ShardingMode, tp_pp: f64, dp: f64) -> (f64, f64, f64) {
    match mode {
        ShardingMode::None => (tp_pp, tp_pp, tp_pp),
        ShardingMode::Zero1 => (tp_pp, tp_pp, tp_pp * dp),
        ShardingMode::Zero2 => (tp_pp, tp_pp * dp, tp_pp * dp),
        ShardingMode::Zero3Fsdp => (tp_pp * dp, tp_pp * dp, tp_pp * dp),
    }
}

/// Under 1F1B, stage 0 holds up to `pp` in-flight microbatches each with `1/pp` of the layers
/// -> `pp * (act / (tp * pp * cp)) = act / (tp * cp)` (do NOT divide by `pp`!).
/// Under GPipe, stage 0 buffers all `m` microbatches -> scales by `(m / pp).max(1.0)`.
fn in_flight_factor(schedule: PipelineSchedule, pp: f64, m: f64) -> f64 {
    if pp <= 1.0 {
        return 1.0;
    }
    match schedule {
        PipelineSchedule::OneF1B => 1.0,
        PipelineSchedule::GPipe => (m / pp).max(1.0),
    }
}

/// Collective communication volume (GB/step): DP AllReduce/ReduceScatter over trainable params
/// sharded per TP*PP rank + TP AllReduce.
fn collective_comm_gb(
    model: &ModelSpec,
    train_cfg: &TrainingConfig,
    dist: &DistributedConfig,
    trainable_params: f64,
) -> f64 {
    let dp = dist.dp.max(1) as f64;
    let tp = dist.tp.max(1) as f64;
    let pp = dist.pp.max(1) as f64;
    let m = dist.num_microbatches.max(1) as f64;
    let dp_comm_mult = match dist.sharding {
        ShardingMode::Zero3Fsdp => 3.0,
        _ => 2.0,
    };
    let dp_comm_gb = if dp > 1.0 {
        dp_comm_mult * ((trainable_params * 2.0 / 1e9) / (tp * pp)) * ((dp - 1.0) / dp)
    } else {
        0.0
    };
    let tp_comm_gb = if tp > 1.0 {
        4.0 * model.num_layers as f64
            * (train_cfg.micro_batch_size as f64
                * train_cfg.seq_len as f64
                * model.hidden_size as f64)
            * 2.0
            / 1e9
            * m
    } else {
        0.0
    };
    dp_comm_gb + tp_comm_gb
}

/// Compute distributed DP+TP+PP+CP+ZeRO/FSDP memory sharding, 1F1B/GPipe bubble, and MFU.
#[must_use]
pub fn compute_distributed_plan(
    model: &ModelSpec,
    gpu: &GpuSpec,
    train_cfg: &TrainingConfig,
    dist: &DistributedConfig,
) -> DistributedPlanReport {
    let base = compute_training_vram(model, gpu, train_cfg);
    let dp = dist.dp.max(1) as f64;
    let tp = dist.tp.max(1) as f64;
    let pp = dist.pp.max(1) as f64;
    let cp = dist.cp.max(1) as f64;
    let m = dist.num_microbatches.max(1) as f64;
    let world_size = [dist.tp, dist.pp, dist.cp]
        .iter()
        .fold(dist.dp.max(1), |n, &axis| n.saturating_mul(axis.max(1)));

    let (w_div, g_div, o_div) = shard_divisors(dist.sharding, tp * pp, dp);

    let in_flight_factor = in_flight_factor(dist.schedule, pp, m);
    let act_per_gpu = (base.activations_gib / (tp * cp)) * in_flight_factor;
    let logits_per_gpu = base.vocab_logits_gib / (tp * cp);
    let per_gpu_vram_gib = (base.weights_gib + base.ref_model_gib) / w_div
        + base.grads_gib / g_div
        + base.optimizer_gib / o_div
        + act_per_gpu
        + logits_per_gpu
        + base.workspace_gib;

    let bubble = if pp <= 1.0 {
        0.0
    } else {
        (pp - 1.0) / (m + pp - 1.0)
    };

    let collective_comm_gb_per_step =
        collective_comm_gb(model, train_cfg, dist, base.trainable_params);

    // Estimate MFU from compute time vs comm time + pipeline bubble
    let step_flops = 6.0
        * (model.active_params_b * 1e9)
        * (train_cfg.micro_batch_size as f64 * train_cfg.seq_len as f64 * m * dp);
    let ideal_compute_s = step_flops / (world_size as f64 * gpu.bf16_tflops * 1e12).max(1.0);
    let comm_s = collective_comm_gb_per_step / dist.interconnect.bw_gb_s();
    let compute_eff = (ideal_compute_s / (ideal_compute_s + comm_s * 0.45)).clamp(0.10, 0.72);
    let estimated_mfu = (compute_eff * (1.0 - bubble)).clamp(0.05, 0.72);

    DistributedPlanReport {
        world_size,
        per_gpu_vram_gib,
        fits_per_gpu: per_gpu_vram_gib <= gpu.vram_gib,
        pipeline_bubble_fraction: bubble,
        collective_comm_gb_per_step,
        estimated_mfu,
    }
}

/// KV-Cache quantization precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvCacheDtype {
    Fp16,
    Fp8,
    Int8,
}

impl KvCacheDtype {
    #[must_use]
    pub fn bytes_per_elem(self) -> f64 {
        match self {
            Self::Fp16 => 2.0,
            Self::Fp8 | Self::Int8 => 1.0,
        }
    }
}

/// LLM inference serving configuration for Roofline + PagedAttention KV-Cache.
#[derive(Clone, Debug, PartialEq)]
pub struct InferenceConfig {
    pub weight_quant: QuantFormat,
    pub kv_dtype: KvCacheDtype,
    pub batch_size: usize,
    pub prompt_tokens: usize,
    pub seq_len: usize,
    pub paged_block_size: usize,
}

/// Roofline & PagedAttention KV-Cache inference analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct InferenceRooflineReport {
    pub weights_gib: f64,
    pub kv_cache_gib: f64,
    pub naive_mha_kv_gib: f64,
    pub paged_waste_fraction: f64,
    pub total_vram_gib: f64,
    pub fits_gpu: bool,
    pub ridge_flops_per_byte: f64,
    pub prefill_intensity: f64,
    pub decode_intensity: f64,
    pub decode_is_memory_bound: bool,
    pub ttft_ms: f64,
    pub tpot_ms: f64,
    pub decode_tok_per_s: f64,
    pub max_batch_before_oom: usize,
}

/// Layer-averaged (effective, page-allocated) sequence tokens.
fn avg_seq_tokens(model: &ModelSpec, cfg: &InferenceConfig) -> (f64, f64) {
    let blk = cfg.paged_block_size.max(1);
    let full_alloc_tokens = cfg.seq_len.div_ceil(blk) * blk;
    match model.sliding_window {
        // Gemma-2 alternates 50% sliding-window + 50% global attention layers
        Some(win) => {
            let win_seq = cfg.seq_len.min(win);
            let win_alloc = win_seq.div_ceil(blk) * blk;
            let local_layers = (model.num_layers / 2) as f64;
            let global_layers = (model.num_layers - model.num_layers / 2) as f64;
            let total_l = model.num_layers.max(1) as f64;
            (
                (local_layers * win_seq as f64 + global_layers * cfg.seq_len as f64) / total_l,
                (local_layers * win_alloc as f64 + global_layers * full_alloc_tokens as f64)
                    / total_l,
            )
        }
        None => (cfg.seq_len as f64, full_alloc_tokens as f64),
    }
}

/// Exact GQA / MQA / DeepSeek-MLA KV-cache bytes per token across all layers.
fn kv_bytes_per_token(model: &ModelSpec, cfg: &InferenceConfig) -> f64 {
    let elems = match model.mla_kv_dim {
        Some(mla_dim) => model.num_layers as f64 * mla_dim as f64,
        None => 2.0 * model.num_layers as f64 * model.num_kv_heads as f64 * model.head_dim as f64,
    };
    elems * cfg.kv_dtype.bytes_per_elem()
}

/// Estimate the inference Roofline (Prefill TTFT vs Decode TPOT) & PagedAttention KV-Cache.
#[must_use]
pub fn compute_inference_roofline(
    model: &ModelSpec,
    gpu: &GpuSpec,
    cfg: &InferenceConfig,
) -> InferenceRooflineReport {
    // Keep embed_tokens + lm_head + norms in BF16 (2 B/param); quantize transformer body weights.
    let total_params = model.total_params_b * 1e9;
    let unquant_params = (model.embed_and_head_params() + model.norm_params()).min(total_params);
    let body_params = (total_params - unquant_params).max(0.0);
    let bpp_bytes = cfg.weight_quant.bits_per_param() / 8.0;
    let weights_bytes = body_params * bpp_bytes + unquant_params * 2.0;
    let weights_gib = weights_bytes / GIB;

    let (avg_eff_seq, avg_alloc_tokens) = avg_seq_tokens(model, cfg);
    let paged_waste_fraction = if avg_alloc_tokens <= 0.0 {
        0.0
    } else {
        (avg_alloc_tokens - avg_eff_seq) / avg_alloc_tokens
    };

    // Exact GQA / MQA / DeepSeek-MLA KV-cache bytes per token across all layers
    let kv_bytes_per_token = kv_bytes_per_token(model, cfg);
    let kv_bytes = (cfg.batch_size as f64) * avg_alloc_tokens * kv_bytes_per_token;
    let kv_cache_gib = kv_bytes / GIB;

    // Naive MHA baseline (for MLA / GQA savings comparison)
    let naive_mha_kv_bytes = (cfg.batch_size as f64)
        * avg_alloc_tokens
        * (2.0 * model.num_layers as f64 * model.num_heads as f64 * model.head_dim as f64)
        * cfg.kv_dtype.bytes_per_elem();
    let naive_mha_kv_gib = naive_mha_kv_bytes / GIB;

    let total_vram_gib = weights_gib + kv_cache_gib + CUDA_WORKSPACE_GIB;
    let fits_gpu = total_vram_gib <= gpu.vram_gib;

    // Hardware Roofline ridge I* = Peak FLOP/s / HBM BW (uses FP8 TFLOPS when weight_quant == Fp8)
    let peak_flops = gpu.effective_tflops(cfg.weight_quant) * 1e12;
    let hbm_bw_bytes_s = gpu.hbm_bw_gb_s * 1e9;
    let ridge_flops_per_byte = peak_flops / hbm_bw_bytes_s.max(1.0);

    // MoE decode scales effective weights read from active_params toward total_params with batch B:
    // E[params_read] = total * (1 - (1 - active/total)^B)
    let eff_decode_params = if model.active_params_b < model.total_params_b {
        let p_act = (model.active_params_b / model.total_params_b).clamp(0.0, 1.0);
        let frac = 1.0 - (1.0 - p_act).powi(cfg.batch_size.max(1) as i32);
        total_params * frac
    } else {
        total_params
    };
    let decode_weight_bytes = eff_decode_params * bpp_bytes;

    // Prefill FLOPs: linear GEMM (2 * active_params * B * S) + causal O(S^2) attention (2 * L * B * S^2 * n_q * d_head)
    let b_f = cfg.batch_size as f64;
    let s_p = cfg.prompt_tokens as f64;
    let attn_prefill_flops = 2.0
        * (model.num_layers as f64)
        * b_f
        * s_p
        * s_p
        * (model.num_heads as f64)
        * (model.head_dim as f64);
    let prefill_flops = 2.0 * (model.active_params_b * 1e9) * b_f * s_p + attn_prefill_flops;
    let prefill_intensity = prefill_flops / (weights_bytes + kv_bytes).max(1.0);
    let prefill_eff_flops = (peak_flops * 0.65).min(prefill_intensity * hbm_bw_bytes_s);
    let ttft_ms = (prefill_flops / prefill_eff_flops.max(1.0)) * 1000.0;

    let decode_flops = 2.0 * (model.active_params_b * 1e9) * b_f;
    let decode_bytes_read = decode_weight_bytes + kv_bytes;
    let decode_intensity = decode_flops / decode_bytes_read.max(1.0);
    let decode_is_memory_bound = decode_intensity < ridge_flops_per_byte;
    let tpot_s =
        (decode_bytes_read / (hbm_bw_bytes_s * 0.80)).max(decode_flops / (peak_flops * 0.65));
    let tpot_ms = tpot_s * 1000.0;
    let decode_tok_per_s = b_f / tpot_s.max(1e-9);

    let per_seq_kv_gib = (avg_alloc_tokens * kv_bytes_per_token) / GIB;
    let free_for_kv = (gpu.vram_gib - weights_gib - CUDA_WORKSPACE_GIB).max(0.0);
    let max_batch_before_oom = if per_seq_kv_gib <= 0.0 {
        0
    } else {
        (free_for_kv / per_seq_kv_gib).floor() as usize
    };

    InferenceRooflineReport {
        weights_gib,
        kv_cache_gib,
        naive_mha_kv_gib,
        paged_waste_fraction,
        total_vram_gib,
        fits_gpu,
        ridge_flops_per_byte,
        prefill_intensity,
        decode_intensity,
        decode_is_memory_bound,
        ttft_ms,
        tpot_ms,
        decode_tok_per_s,
        max_batch_before_oom,
    }
}

/// Chinchilla & Over-Training lifecycle cost analysis (`C = 6 N D` + inference amortization).
#[derive(Clone, Debug, PartialEq)]
pub struct ChinchillaReport {
    pub training_flops: f64,
    pub chinchilla_optimal_tokens_t: f64,
    pub overtrain_ratio: f64,
    pub training_gpu_hours: f64,
    pub training_cost_usd: f64,
    pub inference_cost_per_million_tok_usd: f64,
    pub breakeven_billion_infer_tokens: f64,
}

/// Compute Chinchilla `6 N D` training budget and Sardana et al. over-training amortization.
#[must_use]
pub fn compute_chinchilla_lifecycle(
    params_b: f64,
    tokens_t: f64,
    gpu: &GpuSpec,
    mfu: f64,
    larger_alt_params_b: f64,
) -> ChinchillaReport {
    let n = params_b * 1e9;
    let d = tokens_t * 1e12;
    let training_flops = 6.0 * n * d;
    let chinchilla_optimal_tokens_t = (20.0 * n) / 1e12;
    let overtrain_ratio = tokens_t / chinchilla_optimal_tokens_t.max(1e-9);

    let eff_flops_s = (gpu.bf16_tflops * 1e12 * mfu.clamp(0.05, 0.85)).max(1.0);
    let training_gpu_hours = training_flops / eff_flops_s / 3600.0;
    let training_cost_usd = training_gpu_hours * gpu.hourly_usd;

    // Amortized inference cost per 1M tokens (~2N FLOPs/token at 30% serving util)
    let infer_gpu_hrs_per_1m = (2.0 * n * 1e6) / (gpu.bf16_tflops * 1e12 * 0.30) / 3600.0;
    let inference_cost_per_million_tok_usd = infer_gpu_hrs_per_1m * gpu.hourly_usd;

    // Compare delta training cost (over-trained - Chinchilla-optimal larger model) vs per-token inference savings
    let larger_n = larger_alt_params_b.max(params_b) * 1e9;
    let chinchilla_alt_flops = 6.0 * larger_n * (20.0 * larger_n);
    let chinchilla_alt_train_usd = (chinchilla_alt_flops / eff_flops_s / 3600.0) * gpu.hourly_usd;
    let delta_train_usd = (training_cost_usd - chinchilla_alt_train_usd).max(0.0);
    let alt_infer_cost_per_1m =
        ((2.0 * larger_n * 1e6) / (gpu.bf16_tflops * 1e12 * 0.30) / 3600.0) * gpu.hourly_usd;
    let savings_per_1b_tok = (alt_infer_cost_per_1m - inference_cost_per_million_tok_usd) * 1000.0;
    let breakeven_billion_infer_tokens = if savings_per_1b_tok > 1e-9 {
        delta_train_usd / savings_per_1b_tok
    } else {
        f64::INFINITY
    };

    ChinchillaReport {
        training_flops,
        chinchilla_optimal_tokens_t,
        overtrain_ratio,
        training_gpu_hours,
        training_cost_usd,
        inference_cost_per_million_tok_usd,
        breakeven_billion_infer_tokens,
    }
}

#[cfg(test)]
mod lora_kv_exact_tests {
    use super::*;

    #[rustfmt::skip]
    fn spec(layers: usize, heads: usize, kv_heads: usize, head_dim: usize, mla: Option<usize>) -> ModelSpec {
        ModelSpec { id: String::new(), display_name: String::new(), total_params_b: 1.0, active_params_b: 1.0, num_layers: layers, hidden_size: 4, num_heads: heads, num_kv_heads: kv_heads, head_dim, intermediate_size: 8, vocab_size: 1, tie_word_embeddings: true, mla_kv_dim: mla, sliding_window: None }
    }

    #[rustfmt::skip]
    fn cfg(kv_dtype: KvCacheDtype) -> InferenceConfig {
        InferenceConfig { weight_quant: QuantFormat::F16, kv_dtype, batch_size: 1, prompt_tokens: 1, seq_len: 1, paged_block_size: 1 }
    }

    #[test]
    fn lora_params_attn_only_and_all_linear() {
        let m = spec(3, 2, 1, 2, None);
        assert!((lora_trainable_params(&m, 2, false) - 168.0).abs() < 1e-9);
        assert!((lora_trainable_params(&m, 2, true) - 384.0).abs() < 1e-9);
    }

    #[test]
    fn kv_bytes_mla_and_gqa() {
        let mla = spec(61, 8, 8, 128, Some(576));
        let gqa = spec(28, 8, 4, 128, None);
        assert!((kv_bytes_per_token(&mla, &cfg(KvCacheDtype::Fp16)) - 70_272.0).abs() < 1e-9);
        assert!((kv_bytes_per_token(&gqa, &cfg(KvCacheDtype::Int8)) - 28_672.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod chinchilla_lifecycle_hand_derived_pins {
    use super::*;

    #[test]
    fn chinchilla_lifecycle_matches_hand_derived_values() {
        let gpu = GpuSpec {
            id: "test-gpu",
            display_name: "Test GPU",
            vram_gib: 80.0,
            bf16_tflops: 100.0,
            fp8_tflops: 0.0,
            hbm_bw_gb_s: 1000.0,
            interconnect_gb_s: 100.0,
            hourly_usd: 2.0,
        };
        // params 1.0B, tokens 0.04T, mfu 0.5 (inside the clamp), alt params equal to params.
        let report = compute_chinchilla_lifecycle(1.0, 0.04, &gpu, 0.5, 1.0);
        // 6 * 1e9 * 4e10 = 2.4e20 FLOPs.
        assert!((report.training_flops - 2.4e20).abs() / 2.4e20 < 1e-9);
        // 20 * 1e9 / 1e12 = 0.02 T tokens.
        assert!((report.chinchilla_optimal_tokens_t - 0.02).abs() < 1e-12);
        // 0.04 / 0.02 = 2.0.
        assert!((report.overtrain_ratio - 2.0).abs() < 1e-9);
        // Effective 100e12 * 0.5 = 5e13 FLOP/s: 2.4e20 / 5e13 / 3600 = 1333.333 h.
        assert!((report.training_gpu_hours - 1_333.333_333).abs() < 1e-3);
        // 1333.333 h * 2.0 USD/h = 2666.667 USD.
        assert!((report.training_cost_usd - 2_666.666_667).abs() < 1e-2);
    }
}

#[cfg(test)]
mod training_vram_logits_chunk_cap_pins {
    use super::*;

    #[rustfmt::skip]
    fn tiny_model() -> ModelSpec {
        ModelSpec { id: String::new(), display_name: String::new(), total_params_b: 1.0, active_params_b: 1.0, num_layers: 1, hidden_size: 4, num_heads: 1, num_kv_heads: 1, head_dim: 4, intermediate_size: 8, vocab_size: 1000, tie_word_embeddings: true, mla_kv_dim: None, sliding_window: None }
    }

    #[rustfmt::skip]
    fn tiny_gpu() -> GpuSpec {
        GpuSpec { id: "test-gpu", display_name: "Test GPU", vram_gib: 80.0, bf16_tflops: 100.0, fp8_tflops: 0.0, hbm_bw_gb_s: 1000.0, interconnect_gb_s: 100.0, hourly_usd: 2.0 }
    }

    #[rustfmt::skip]
    fn chunked_cfg(seq_len: usize) -> TrainingConfig {
        TrainingConfig { method: TrainMethod::FullFt, optimizer: OptimizerKind::AdamW { fp32_grads: false }, checkpoint: ActivationCheckpoint::Full, chunked_ce: true, micro_batch_size: 1, seq_len }
    }

    fn logits_bytes_for(seq_len: usize) -> f64 {
        let report = compute_training_vram(&tiny_model(), &tiny_gpu(), &chunked_cfg(seq_len));
        report.vocab_logits_gib * GIB
    }

    #[test]
    fn chunked_ce_below_cap_uses_seq_len_as_chunk() {
        // seq 487 is under the 512-token cap (about 5 percent below it): chunk 487, bytes 4 * 487 * 1000.
        let bytes = logits_bytes_for(487);
        assert!((bytes - 1_948_000.0).abs() / 1_948_000.0 < 1e-9);
    }

    #[test]
    fn chunked_ce_above_cap_is_capped_at_512_tokens() {
        // seq 537 is over the cap (about 5 percent above it): chunk 512, bytes 4 * 512 * 1000.
        let bytes = logits_bytes_for(537);
        assert!((bytes - 2_048_000.0).abs() / 2_048_000.0 < 1e-9);
    }
}
