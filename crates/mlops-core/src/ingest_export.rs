//! Client-side custom model ingestion (HF `config.json` & raw 64 KB GGUF v2/v3 binary header)
//! and actionable Export Run Packs (HF accelerate, trl SFT/LoRA, vLLM, entrenar/apr TOML,
//! K8s GPU Job YAML with `/dev/shm` & `NCCL_*`, and SHA-256 FinOps Pre-Flight Receipt).

use std::collections::BTreeMap;

use sim_contract_core::sha256_hex;

use crate::llm_math::{
    compute_distributed_plan, compute_inference_roofline, compute_training_vram, DistributedConfig,
    InferenceConfig, TrainingConfig,
};
use crate::presets::{GpuSpec, ModelSpec};

/// Parse a Hugging Face `config.json` string into a `ModelSpec` without external JSON crates.
pub fn parse_hf_config_json(json: &str) -> Result<ModelSpec, String> {
    let layers = extract_json_usize(json, "num_hidden_layers")
        .ok_or_else(|| "missing num_hidden_layers in config.json".to_string())?;
    let hidden = extract_json_usize(json, "hidden_size")
        .ok_or_else(|| "missing hidden_size in config.json".to_string())?;
    let heads = extract_json_usize(json, "num_attention_heads")
        .ok_or_else(|| "missing num_attention_heads in config.json".to_string())?;
    let kv_heads = extract_json_usize(json, "num_key_value_heads").unwrap_or(heads);
    let inter = extract_json_usize(json, "intermediate_size").unwrap_or(hidden * 4);
    let vocab = extract_json_usize(json, "vocab_size").unwrap_or(32_000);
    let head_dim = extract_json_usize(json, "head_dim").unwrap_or_else(|| hidden / heads.max(1));
    let tie = json.contains("\"tie_word_embeddings\":true")
        || json.contains("\"tie_word_embeddings\": true");
    let mla_kv_dim = extract_json_usize(json, "kv_lora_rank")
        .map(|r| r + extract_json_usize(json, "qk_rope_head_dim").unwrap_or(64));
    let sliding_window = extract_json_usize(json, "sliding_window");
    let model_type = extract_json_str(json, "model_type").unwrap_or_else(|| "custom".to_string());

    // Exact parameter count estimate from transformer dimensions
    let q_dim = heads * head_dim;
    let kv_dim = kv_heads * head_dim;
    let per_layer =
        (hidden * q_dim) + 2 * (hidden * kv_dim) + (q_dim * hidden) + 3 * (hidden * inter);
    let embed_mult = if tie { 1 } else { 2 };
    let total_params = (layers * per_layer + embed_mult * vocab * hidden) as f64;
    let params_b = total_params / 1e9;

    Ok(ModelSpec {
        id: format!("hf-{model_type}"),
        display_name: format!("HF Custom ({model_type} {params_b:.2}B)"),
        total_params_b: params_b,
        active_params_b: params_b,
        num_layers: layers,
        hidden_size: hidden,
        num_heads: heads,
        num_kv_heads: kv_heads,
        head_dim,
        intermediate_size: inter,
        vocab_size: vocab,
        tie_word_embeddings: tie,
        mla_kv_dim,
        sliding_window,
    })
}

fn extract_json_usize(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let end = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    if end == 0 {
        return None;
    }
    after[..end].parse::<usize>().ok()
}

fn extract_json_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start().strip_prefix('"')?;
    let end = after.find('"')?;
    Some(after[..end].to_string())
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

/// Parse a raw GGUF v2/v3 binary header safely with strict bounds checks.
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
        let val_str = match vtype {
            4 => read_u32(bytes, &mut pos).map(|v| v.to_string()), // UINT32
            6 => read_u32(bytes, &mut pos).map(|b| f32::from_bits(b).to_string()), // FLOAT32
            8 => read_gguf_string(bytes, &mut pos),                // STRING
            10 => read_u64(bytes, &mut pos).map(|v| v.to_string()), // UINT64
            _ => None,
        };
        if let Some(v) = val_str {
            metadata.insert(key, v);
        } else {
            break;
        }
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

fn read_u32(buf: &[u8], pos: &mut usize) -> Option<u32> {
    let end = pos.checked_add(4)?;
    let slice = buf.get(*pos..end)?;
    *pos = end;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let end = pos.checked_add(8)?;
    let slice = buf.get(*pos..end)?;
    *pos = end;
    Some(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_gguf_string(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = usize::try_from(read_u64(buf, pos)?).ok()?;
    let end = pos.checked_add(len)?;
    let slice = buf.get(*pos..end)?;
    *pos = end;
    Some(String::from_utf8_lossy(slice).into_owned())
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

    let accelerate_config_yaml = format!(
        concat!(
            "compute_environment: LOCAL_MACHINE\n",
            "distributed_type: FSDP\n",
            "mixed_precision: bf16\n",
            "num_processes: {}\n",
            "fsdp_config:\n",
            "  fsdp_sharding_strategy: FULL_SHARD\n",
            "  fsdp_auto_wrap_policy: TRANSFORMER_BASED_WRAP\n"
        ),
        dist_rep.world_size
    );

    let trl_sft_python = format!(
        concat!(
            "from trl import SFTConfig, SFTTrainer\n",
            "from peft import LoraConfig\n\n",
            "lora = LoraConfig(r=16, lora_alpha=32, target_modules=\"all-linear\")\n",
            "cfg = SFTConfig(\n",
            "    output_dir=\"out/{}\",\n",
            "    per_device_train_batch_size={},\n",
            "    max_length={},\n",
            "    bf16=True,\n",
            "    gradient_checkpointing=True,\n",
            "    use_liger_kernel={},\n",
            ")\n"
        ),
        model.id,
        train_cfg.micro_batch_size,
        train_cfg.seq_len,
        if train_cfg.chunked_ce {
            "True"
        } else {
            "False"
        }
    );

    let vllm_serve_cmd = format!(
        "vllm serve {} --tensor-parallel-size {} --max-model-len {} --kv-cache-dtype {} --gpu-memory-utilization 0.90",
        model.id,
        dist.tp.max(1),
        infer_cfg.seq_len,
        match infer_cfg.kv_dtype {
            crate::llm_math::KvCacheDtype::Fp16 => "auto",
            crate::llm_math::KvCacheDtype::Fp8 => "fp8",
            crate::llm_math::KvCacheDtype::Int8 => "int8",
        }
    );

    let entrenar_apr_toml = format!(
        concat!(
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

    let k8s_gpu_job_yaml = format!(
        concat!(
            "apiVersion: batch/v1\n",
            "kind: Job\n",
            "metadata:\n",
            "  name: preflight-{}\n",
            "spec:\n",
            "  template:\n",
            "    spec:\n",
            "      restartPolicy: Never\n",
            "      containers:\n",
            "        - name: trainer\n",
            "          image: ghcr.io/paiml/entrenar:latest\n",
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
        model.id.replace('.', "-"),
        dist_rep.world_size
    );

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
            "- **GPU:** {} ({:.0} GiB, ${:.2}/hr)\n",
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
