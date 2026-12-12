//! Client-side custom model ingestion (HF `config.json` & raw 64 KB GGUF v2/v3 binary header)
//! and actionable Export Run Packs (HF accelerate, trl SFT/LoRA, vLLM, entrenar/apr TOML,
//! K8s GPU Job / Indexed Job YAML with `/dev/shm` & `NCCL_*`, and SHA-256 FinOps Pre-Flight Receipt).

use std::collections::BTreeMap;

use sim_contract_core::sha256_hex;

use crate::llm_math::{
    compute_distributed_plan, compute_inference_roofline, compute_training_vram,
    ActivationCheckpoint, DistributedConfig, InferenceConfig, KvCacheDtype, ShardingMode,
    TrainMethod, TrainingConfig,
};
use crate::presets::{GpuSpec, ModelSpec};

/// The largest size a `config.json` may give: far above any real model, and products of two
/// such sizes stay exact in `f64`.
const MAX_CONFIG_SIZE: u64 = 1 << 24;

/// A config's own keys, and the text that starts with each one's value.
type Config<'a> = BTreeMap<&'a str, &'a str>;

/// The top-level keys of a JSON object; a nested object's keys are not the config's own.
fn top_level(json: &str) -> Config<'_> {
    let bytes = json.as_bytes();
    let mut config = Config::new();
    let (mut depth, mut i) = (0usize, 0);
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let Some(end) = string_end(bytes, i + 1) else {
                break;
            };
            let value = json[end + 1..].trim_start().strip_prefix(':');
            if let (1, Some(value)) = (depth, value) {
                config.insert(&json[i + 1..end], value.trim_start());
            }
            i = end;
        } else {
            let before = depth;
            depth = depth_after(bytes[i], before);
            if depth == 0 && before > 0 {
                break;
            }
        }
        i += 1;
    }
    config
}

/// How deep in objects and arrays the byte after `byte` is.
fn depth_after(byte: u8, depth: usize) -> usize {
    match byte {
        b'{' | b'[' => depth + 1,
        b'}' | b']' => depth.saturating_sub(1),
        _ => depth,
    }
}

/// Where the closing quote of a string is, given the byte after its opening one.
fn string_end(bytes: &[u8], mut i: usize) -> Option<usize> {
    while *bytes.get(i)? != b'"' {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    Some(i)
}

/// The scalar `value` starts with, as written.
fn scalar(value: &str) -> &str {
    let end = if value.starts_with('"') {
        string_end(value.as_bytes(), 1).map(|quote| quote + 1)
    } else {
        value.find(|c: char| matches!(c, ',' | '}' | ']') || c.is_whitespace())
    };
    &value[..end.unwrap_or(value.len())]
}

fn is_whole_number(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

fn size(value: &str, key: &str) -> Result<usize, String> {
    if !is_whole_number(value) {
        return Err(format!("{key} is not a whole number in config.json"));
    }
    match value.parse::<u64>() {
        Ok(n) if n <= MAX_CONFIG_SIZE => Ok(n as usize),
        _ => Err(format!("{key} is over {MAX_CONFIG_SIZE} in config.json")),
    }
}

/// A scalar the config gives, unless it is null.
fn field<'a>(config: &Config<'a>, key: &str) -> Option<&'a str> {
    let value = scalar(config.get(key)?);
    (value != "null").then_some(value)
}

/// The config's keys; a multimodal model gives its language model's sizes in `text_config`.
fn model_config(json: &str) -> Config<'_> {
    let mut config = top_level(json);
    let text = config.get("text_config").filter(|v| v.starts_with('{'));
    for (key, value) in text.map(|v| top_level(v)).unwrap_or_default() {
        if field(&config, key).is_none() {
            config.insert(key, value);
        }
    }
    config
}

/// A size `config.json` may leave out.
fn optional_size(config: &Config, key: &str) -> Result<Option<usize>, String> {
    field(config, key).map(|value| size(value, key)).transpose()
}

fn required_size(config: &Config, key: &str) -> Result<usize, String> {
    optional_size(config, key)?.ok_or_else(|| format!("missing {key} in config.json"))
}

/// Number of experts and experts active per token (1 and 1 for a dense model).
fn expert_counts(config: &Config) -> Result<(usize, usize), String> {
    let local = optional_size(config, "num_local_experts")?;
    let routed = optional_size(config, "n_routed_experts")?;
    let total = local.or(routed).unwrap_or(1).max(1);
    let active = optional_size(config, "num_experts_per_tok")?.unwrap_or(1);
    Ok((total, active.clamp(1, total)))
}

/// DeepSeek MLA compressed KV dimension, when the model has one.
fn mla_kv_dim(config: &Config) -> Result<Option<usize>, String> {
    let rope = optional_size(config, "qk_rope_head_dim")?.unwrap_or(64);
    Ok(optional_size(config, "kv_lora_rank")?.map(|rank| rank + rope))
}

/// Estimated parameters with `experts` feed-forward experts per layer. In `f64`: a 7B model's
/// count already passes 2^32, where `usize` wraps on wasm32.
fn param_count(m: &ModelSpec, experts: usize) -> f64 {
    let hidden = m.hidden_size as f64;
    let q_dim = m.num_heads as f64 * m.head_dim as f64;
    let kv_dim = m.num_kv_heads as f64 * m.head_dim as f64;
    let attn_layer = 2.0 * hidden * (q_dim + kv_dim);
    let ffn_layer = 3.0 * hidden * m.intermediate_size as f64 * experts as f64;
    m.num_layers as f64 * (attn_layer + ffn_layer) + m.embed_and_head_params()
}

/// Parse a Hugging Face `config.json` string (dense, GQA, MLA, or MoE) into a `ModelSpec`.
pub fn parse_hf_config_json(json: &str) -> Result<ModelSpec, String> {
    let config = model_config(json);
    let layers = required_size(&config, "num_hidden_layers")?;
    let hidden = required_size(&config, "hidden_size")?;
    let heads = required_size(&config, "num_attention_heads")?;
    let model_type = field(&config, "model_type").map_or("", |v| v.trim_matches('"'));
    let (num_experts, active_experts) = expert_counts(&config)?;

    let mut model = ModelSpec {
        id: format!("hf-{}", dns_name(model_type)),
        display_name: String::new(),
        total_params_b: 0.0,
        active_params_b: 0.0,
        num_layers: layers,
        hidden_size: hidden,
        num_heads: heads,
        num_kv_heads: optional_size(&config, "num_key_value_heads")?.unwrap_or(heads),
        head_dim: optional_size(&config, "head_dim")?.unwrap_or(hidden / heads.max(1)),
        intermediate_size: optional_size(&config, "intermediate_size")?.unwrap_or(hidden * 4),
        vocab_size: optional_size(&config, "vocab_size")?.unwrap_or(32_000),
        tie_word_embeddings: field(&config, "tie_word_embeddings") == Some("true"),
        mla_kv_dim: mla_kv_dim(&config)?,
        sliding_window: optional_size(&config, "sliding_window")?,
    };
    model.total_params_b = param_count(&model, num_experts) / 1e9;
    model.active_params_b = param_count(&model, active_experts) / 1e9;
    model.display_name = format!("HF Custom ({model_type} {:.2}B)", model.total_params_b);
    Ok(model)
}

/// Longest Job name: a Pod's host name adds `-` and its index, and may have 63 characters.
const MAX_JOB_NAME: usize = 57;

/// `name` as a Kubernetes name: lowercase letters, digits and inner hyphens.
fn dns_name(name: &str) -> String {
    let mapped: String = name
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            l @ ('a'..='z' | '0'..='9') => l,
            _ => '-',
        })
        .collect();
    let trimmed = mapped.trim_matches('-');
    if trimmed.is_empty() {
        return "custom".to_string();
    }
    trimmed[..trimmed.len().min(MAX_JOB_NAME)]
        .trim_end_matches('-')
        .to_string()
}

/// Summary extracted from the first 64 KB of a raw GGUF v2/v3 file header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GgufHeaderSummary {
    pub version: u32,
    pub tensor_count: u64,
    pub kv_count: u64,
    pub architecture: String,
    pub metadata: BTreeMap<String, String>,
}

/// Parse a raw GGUF v2/v3 binary header safely across ALL GGUF vtypes (`0..=12`).
pub fn parse_gguf_header(bytes: &[u8]) -> Result<GgufHeaderSummary, String> {
    if bytes.len() < 24 {
        return Err("GGUF header truncated (< 24 bytes)".to_string());
    }
    if &bytes[0..4] != b"GGUF" {
        return Err("invalid GGUF magic".to_string());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 && version != 3 {
        return Err(format!("unsupported GGUF version {version}"));
    }
    let tensor_count = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
    let kv_count = u64::from_le_bytes(bytes[16..24].try_into().unwrap());

    let mut pos = 24usize;
    let mut metadata = BTreeMap::new();
    let max_read = kv_count.min(256) as usize;
    for _ in 0..max_read {
        let Some(key) = read_gguf_string(bytes, &mut pos) else {
            break;
        };
        let Some(vtype) = read_u32(bytes, &mut pos) else {
            break;
        };
        let Some(val_str) = read_gguf_value(bytes, &mut pos, vtype) else {
            break;
        };
        metadata.insert(key, val_str);
    }

    let architecture = metadata
        .get("general.architecture")
        .cloned()
        .unwrap_or_else(|| "unknown".to_string());

    Ok(GgufHeaderSummary {
        version,
        tensor_count,
        kv_count,
        architecture,
        metadata,
    })
}

fn gguf_fixed_size(vtype: u32) -> Option<usize> {
    match vtype {
        0 | 1 | 7 => Some(1), // UINT8, INT8, BOOL
        2 | 3 => Some(2),     // UINT16, INT16
        4..=6 => Some(4),     // UINT32, INT32, FLOAT32
        10..=12 => Some(8),   // UINT64, INT64, FLOAT64
        _ => None,
    }
}

fn read_gguf_value(buf: &[u8], pos: &mut usize, vtype: u32) -> Option<String> {
    match vtype {
        0 | 1 | 7 => read_gguf_byte(buf, pos, vtype),
        2 | 3 => read_gguf_u16(buf, pos, vtype),
        4..=6 => read_gguf_u32(buf, pos, vtype),
        8 | 9 => read_gguf_compound(buf, pos, vtype),
        _ => read_gguf_u64(buf, pos, vtype),
    }
}

/// A string (type 8) or an array (type 9).
fn read_gguf_compound(buf: &[u8], pos: &mut usize, vtype: u32) -> Option<String> {
    if vtype == 8 {
        read_gguf_string(buf, pos)
    } else {
        skip_gguf_array(buf, pos)
    }
}

/// uint8 (0), int8 (1) or bool (7).
fn read_gguf_byte(buf: &[u8], pos: &mut usize, vtype: u32) -> Option<String> {
    let b = read_bytes(buf, pos, 1)?[0];
    Some(match vtype {
        0 => b.to_string(),
        1 => (b as i8).to_string(),
        _ => (b != 0).to_string(),
    })
}

/// uint16 (2) or int16 (3).
fn read_gguf_u16(buf: &[u8], pos: &mut usize, vtype: u32) -> Option<String> {
    let s = read_bytes(buf, pos, 2)?;
    let v = u16::from_le_bytes([s[0], s[1]]);
    Some(if vtype == 2 {
        v.to_string()
    } else {
        (v as i16).to_string()
    })
}

/// uint32 (4), int32 (5) or float32 (6).
fn read_gguf_u32(buf: &[u8], pos: &mut usize, vtype: u32) -> Option<String> {
    let v = read_u32(buf, pos)?;
    Some(match vtype {
        4 => v.to_string(),
        5 => (v as i32).to_string(),
        _ => f32::from_bits(v).to_string(),
    })
}

/// uint64 (10), int64 (11) or float64 (12); any other type is unknown and reads nothing.
fn read_gguf_u64(buf: &[u8], pos: &mut usize, vtype: u32) -> Option<String> {
    match vtype {
        10 => read_u64(buf, pos).map(|v| v.to_string()),
        11 => read_u64(buf, pos).map(|v| (v as i64).to_string()),
        12 => read_u64(buf, pos).map(|b| f64::from_bits(b).to_string()),
        _ => None,
    }
}

fn skip_gguf_array(buf: &[u8], pos: &mut usize) -> Option<String> {
    let elem_type = read_u32(buf, pos)?;
    let count = usize::try_from(read_u64(buf, pos)?).ok()?;
    if let Some(elem_sz) = gguf_fixed_size(elem_type) {
        let total = count.checked_mul(elem_sz)?;
        read_bytes(buf, pos, total)?;
    } else if elem_type == 8 {
        for _ in 0..count {
            read_gguf_string(buf, pos)?;
        }
    } else {
        return None;
    }
    Some(format!("[array:{count}]"))
}

fn read_bytes<'a>(buf: &'a [u8], pos: &mut usize, n: usize) -> Option<&'a [u8]> {
    let end = pos.checked_add(n)?;
    let slice = buf.get(*pos..end)?;
    *pos = end;
    Some(slice)
}

fn read_u32(buf: &[u8], pos: &mut usize) -> Option<u32> {
    let s = read_bytes(buf, pos, 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let s = read_bytes(buf, pos, 8)?;
    Some(u64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

fn read_gguf_string(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = usize::try_from(read_u64(buf, pos)?).ok()?;
    let slice = read_bytes(buf, pos, len)?;
    Some(String::from_utf8_lossy(slice).into_owned())
}

/// Hugging Face repository of each preset; anything else is a placeholder to fill in.
const HF_REPOS: [(&str, &str); 10] = [
    ("qwen2.5-7b", "Qwen/Qwen2.5-7B"),
    ("qwen2.5-32b", "Qwen/Qwen2.5-32B"),
    ("qwen2.5-72b", "Qwen/Qwen2.5-72B"),
    ("llama-3.1-8b", "meta-llama/Llama-3.1-8B"),
    ("llama-3.1-70b", "meta-llama/Llama-3.1-70B"),
    ("deepseek-v3", "deepseek-ai/DeepSeek-V3"),
    ("mistral-7b-v0.3", "mistralai/Mistral-7B-v0.3"),
    ("mixtral-8x7b", "mistralai/Mixtral-8x7B-v0.1"),
    ("gemma-2-9b", "google/gemma-2-9b"),
    ("whisper-large-v3", "openai/whisper-large-v3"),
];

fn hf_repo(model_id: &str) -> &'static str {
    HF_REPOS
        .iter()
        .find(|(id, _)| *id == model_id)
        .map_or("path/to/model", |(_, repo)| repo)
}

/// The TRL trainer of a method and its name for the sequence length limit.
fn trl_trainer(method: &TrainMethod) -> (&'static str, &'static str) {
    match method {
        TrainMethod::Dpo { .. } => ("DPO", "max_length"),
        TrainMethod::Grpo { .. } => ("GRPO", "max_completion_length"),
        _ => ("SFT", "max_length"),
    }
}

/// Complete actionable Export Run Pack derived deterministically from pre-flight config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportRunPack {
    pub accelerate_config_yaml: String,
    pub trl_sft_python: String,
    pub vllm_serve_cmd: String,
    pub entrenar_apr_toml: String,
    pub k8s_gpu_job_yaml: String,
    pub finops_receipt_md: String,
    pub finops_receipt_json: String,
    pub receipt_sha256: String,
}

fn build_accelerate_yaml(sharding: ShardingMode, world_size: usize) -> String {
    match sharding {
        ShardingMode::None => format!(
            concat!(
                "compute_environment: LOCAL_MACHINE\n",
                "distributed_type: MULTI_GPU\n",
                "mixed_precision: bf16\n",
                "num_processes: {}\n"
            ),
            world_size
        ),
        ShardingMode::Zero1 => format!(
            concat!(
                "compute_environment: LOCAL_MACHINE\n",
                "distributed_type: DEEPSPEED\n",
                "mixed_precision: bf16\n",
                "num_processes: {}\n",
                "deepspeed_config:\n",
                "  zero_stage: 1\n"
            ),
            world_size
        ),
        ShardingMode::Zero2 => format!(
            concat!(
                "compute_environment: LOCAL_MACHINE\n",
                "distributed_type: DEEPSPEED\n",
                "mixed_precision: bf16\n",
                "num_processes: {}\n",
                "deepspeed_config:\n",
                "  zero_stage: 2\n"
            ),
            world_size
        ),
        ShardingMode::Zero3Fsdp => format!(
            concat!(
                "compute_environment: LOCAL_MACHINE\n",
                "distributed_type: FSDP\n",
                "mixed_precision: bf16\n",
                "num_processes: {}\n",
                "fsdp_config:\n",
                "  fsdp_sharding_strategy: FULL_SHARD\n",
                "  fsdp_auto_wrap_policy: TRANSFORMER_BASED_WRAP\n"
            ),
            world_size
        ),
    }
}

fn py_bool(v: bool) -> &'static str {
    if v {
        "True"
    } else {
        "False"
    }
}

fn py_target_modules(all_linear: bool) -> &'static str {
    if all_linear {
        "\"all-linear\""
    } else {
        "[\"q_proj\", \"k_proj\", \"v_proj\", \"o_proj\"]"
    }
}

fn lora_python(method: &TrainMethod) -> String {
    match *method {
        TrainMethod::FullFt => String::from("# Full fine-tuning (no LoRA adapter)\n"),
        TrainMethod::LoRa {
            rank,
            target_all_linear,
        } => format!(
            "from peft import LoraConfig\nlora = LoraConfig(r={rank}, lora_alpha={}, target_modules={})\n",
            rank * 2,
            py_target_modules(target_all_linear)
        ),
        TrainMethod::QLoRa {
            rank,
            target_all_linear,
            double_quant,
        } => format!(
            "from peft import LoraConfig\n# QLoRA NF4 (double_quant={double_quant})\nlora = LoraConfig(r={rank}, lora_alpha={}, target_modules={})\n",
            rank * 2,
            py_target_modules(target_all_linear)
        ),
        TrainMethod::Dpo { rank, .. } | TrainMethod::Grpo { rank, .. } => format!(
            "from peft import LoraConfig\nlora = LoraConfig(r={rank}, lora_alpha={}, target_modules=\"all-linear\")\n",
            rank * 2
        ),
    }
}

fn build_trl_python(model: &ModelSpec, train_cfg: &TrainingConfig) -> String {
    let grad_ckpt = !matches!(
        train_cfg.checkpoint,
        ActivationCheckpoint::NoneStandard | ActivationCheckpoint::NoneFlash
    );
    let (trainer, max_len_arg) = trl_trainer(&train_cfg.method);
    format!(
        concat!(
            "from trl import {0}Config, {0}Trainer\n",
            "{1}",
            "cfg = {0}Config(\n",
            "    output_dir=\"out/{2}\",\n",
            "    per_device_train_batch_size={3},\n",
            "    {4}={5},\n",
            "    bf16=True,\n",
            "    gradient_checkpointing={6},\n",
            "    use_liger_kernel={7},\n",
            ")\n"
        ),
        trainer,
        lora_python(&train_cfg.method),
        model.id,
        train_cfg.micro_batch_size,
        max_len_arg,
        train_cfg.seq_len,
        py_bool(grad_ckpt),
        py_bool(train_cfg.chunked_ce)
    )
}

fn build_k8s_gpu_job_yaml(model_id: &str, world_size: usize) -> String {
    let job_name = dns_name(&format!("preflight-{model_id}"));
    let (indexed_block, gpus_per_pod) = if world_size > 8 {
        let nodes = world_size.div_ceil(8);
        (
            format!("  completionMode: Indexed\n  completions: {nodes}\n  parallelism: {nodes}\n"),
            8usize,
        )
    } else {
        (String::new(), world_size.max(1))
    };

    format!(
        concat!(
            "apiVersion: batch/v1\n",
            "kind: Job\n",
            "metadata:\n",
            "  name: {}\n",
            "spec:\n",
            "{}",
            "  template:\n",
            "    spec:\n",
            "      restartPolicy: Never\n",
            "      containers:\n",
            "        - name: trainer\n",
            "          image: registry.example.com/trainer:latest\n",
            "          env:\n",
            "            - name: NCCL_DEBUG\n",
            "              value: WARN\n",
            "            - name: NCCL_IB_DISABLE\n",
            "              value: \"0\"\n",
            "          resources:\n",
            "            limits:\n",
            "              nvidia.com/gpu: \"{}\"\n",
            "          volumeMounts:\n",
            "            - name: dshm\n",
            "              mountPath: /dev/shm\n",
            "      volumes:\n",
            "        - name: dshm\n",
            "          emptyDir:\n",
            "            medium: Memory\n",
            "            sizeLimit: 16Gi\n"
        ),
        job_name, indexed_block, gpus_per_pod
    )
}

/// Generate all 6 actionable MLOps export artifacts plus SHA-256 FinOps Pre-Flight Receipt.
#[must_use]
pub fn generate_export_run_pack(
    model: &ModelSpec,
    gpu: &GpuSpec,
    train_cfg: &TrainingConfig,
    dist: &DistributedConfig,
    infer_cfg: &InferenceConfig,
) -> ExportRunPack {
    let train_rep = compute_training_vram(model, gpu, train_cfg);
    let dist_rep = compute_distributed_plan(model, gpu, train_cfg, dist);
    let infer_rep = compute_inference_roofline(model, gpu, infer_cfg);

    let accelerate_config_yaml = build_accelerate_yaml(dist.sharding, dist_rep.world_size);
    let trl_sft_python = build_trl_python(model, train_cfg);
    let vllm_serve_cmd = format!(
        "vllm serve {} --tensor-parallel-size {} --max-model-len {} --kv-cache-dtype {} --gpu-memory-utilization 0.90",
        hf_repo(&model.id),
        dist.tp.max(1),
        infer_cfg.seq_len,
        match infer_cfg.kv_dtype {
            KvCacheDtype::Fp8 => "fp8",
            // vLLM has no `int8` KV cache type.
            KvCacheDtype::Fp16 | KvCacheDtype::Int8 => "auto",
        }
    );
    let entrenar_apr_toml = format!(
        concat!(
            "# Settings summary. entrenar reads its own YAML spec, not this file.\n",
            "[model]\n",
            "id = \"{}\"\n",
            "quant = \"{}\"\n\n",
            "[training]\n",
            "micro_batch_size = {}\n",
            "seq_len = {}\n",
            "chunked_ce = {}\n",
            "estimated_vram_gib = {:.2}\n"
        ),
        model.id,
        infer_cfg.weight_quant.label(),
        train_cfg.micro_batch_size,
        train_cfg.seq_len,
        train_cfg.chunked_ce,
        train_rep.total_gib
    );
    let k8s_gpu_job_yaml = build_k8s_gpu_job_yaml(&model.id, dist_rep.world_size);

    let core_payload = format!(
        "model={};gpu={};train_gib={:.3};per_gpu_gib={:.3};infer_gib={:.3};mfu={:.3};world={}",
        model.id,
        gpu.id,
        train_rep.total_gib,
        dist_rep.per_gpu_vram_gib,
        infer_rep.total_vram_gib,
        dist_rep.estimated_mfu,
        dist_rep.world_size
    );
    let receipt_sha256 = sha256_hex(core_payload.as_bytes());

    let finops_receipt_md = format!(
        concat!(
            "# FinOps Pre-Flight Receipt\n\n",
            "- **Model:** {} ({:.2}B)\n",
            "- **GPU:** {} ({:.2} GiB, ${:.2}/hr)\n",
            "- **Single-GPU Train VRAM:** {:.2} GiB (fits={})\n",
            "- **Distributed Per-GPU VRAM ({} GPUs):** {:.2} GiB (MFU {:.1}%)\n",
            "- **Inference VRAM ({}):** {:.2} GiB (decode {:.1} tok/s)\n",
            "- **SHA-256:** `{}`\n"
        ),
        model.display_name,
        model.total_params_b,
        gpu.display_name,
        gpu.vram_gib,
        gpu.hourly_usd,
        train_rep.total_gib,
        train_rep.fits_gpu,
        dist_rep.world_size,
        dist_rep.per_gpu_vram_gib,
        dist_rep.estimated_mfu * 100.0,
        infer_cfg.weight_quant.label(),
        infer_rep.total_vram_gib,
        infer_rep.decode_tok_per_s,
        receipt_sha256
    );

    let finops_receipt_json = format!(
        "{{\"model\":\"{}\",\"gpu\":\"{}\",\"train_vram_gib\":{:.3},\"per_gpu_vram_gib\":{:.3},\"infer_vram_gib\":{:.3},\"world_size\":{},\"hourly_usd\":{:.2},\"sha256\":\"{}\"}}",
        model.id,
        gpu.id,
        train_rep.total_gib,
        dist_rep.per_gpu_vram_gib,
        infer_rep.total_vram_gib,
        dist_rep.world_size,
        gpu.hourly_usd * dist_rep.world_size as f64,
        receipt_sha256
    );

    ExportRunPack {
        accelerate_config_yaml,
        trl_sft_python,
        vllm_serve_cmd,
        entrenar_apr_toml,
        k8s_gpu_job_yaml,
        finops_receipt_md,
        finops_receipt_json,
        receipt_sha256,
    }
}

#[cfg(test)]
mod job_name_truncation_pins {
    use super::*;

    #[test]
    fn name_of_57_chars_is_kept_whole() {
        assert_eq!(dns_name(&"a".repeat(57)).len(), 57);
    }

    #[test]
    fn name_of_58_chars_is_cut_to_57() {
        assert_eq!(dns_name(&"a".repeat(58)), "a".repeat(57));
    }

    #[test]
    fn cut_at_57_drops_trailing_hyphen() {
        let input = format!("{}-b", "a".repeat(56));
        assert_eq!(dns_name(&input), "a".repeat(56));
    }
}

#[cfg(test)]
mod config_edge_pins {
    use super::*;

    fn mla_dim(extra: &str) -> Option<usize> {
        let json =
            format!(r#"{{"num_hidden_layers":1,"hidden_size":8,"num_attention_heads":2{extra}}}"#);
        parse_hf_config_json(&json)
            .expect("base config parses")
            .mla_kv_dim
    }

    #[test]
    fn vocab_size_one_over_cap_is_refused_by_name() {
        let json = r#"{"num_hidden_layers":1,"hidden_size":8,"num_attention_heads":2,"vocab_size":16777217}"#;
        let err = parse_hf_config_json(json).expect_err("one over the size cap");
        assert!(err.contains("vocab_size is over 16777216"), "{err}");
    }

    #[test]
    fn mla_dim_defaults_rope_to_64() {
        assert_eq!(mla_dim(r#","kv_lora_rank":512"#), Some(576));
    }

    #[test]
    fn mla_dim_reads_explicit_rope() {
        assert_eq!(
            mla_dim(r#","kv_lora_rank":512,"qk_rope_head_dim":32"#),
            Some(544)
        );
    }

    #[test]
    fn mla_dim_needs_kv_lora_rank() {
        assert_eq!(mla_dim(r#","qk_rope_head_dim":32"#), None);
    }
}
