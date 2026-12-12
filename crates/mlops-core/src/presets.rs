//! Cited open-weight LLM presets (10), cited GPU presets (7), and exact GGML / FP quantization bpp.

/// Exact quantization format matching `aprender-quant::ggml_type` & QLoRA NF4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuantFormat {
    F16,
    Bf16,
    Fp8,
    Q8_0,
    Q6K,
    Q5KM,
    Q4KM,
    Iq4Xs,
    Iq3S,
    Iq2Xxs,
    Mxfp4,
    Nvfp4,
    Nf4,
    Nf4DoubleQuant,
}

/// Every quantization format with its bits per parameter and label.
const QUANT_SPECS: [(QuantFormat, f64, &str); 14] = [
    (QuantFormat::F16, 16.0, "F16"),
    (QuantFormat::Bf16, 16.0, "BF16"),
    (QuantFormat::Fp8, 8.0, "FP8"),
    (QuantFormat::Q8_0, 8.5, "Q8_0"),
    (QuantFormat::Q6K, 6.5625, "Q6_K"),
    (QuantFormat::Q5KM, 5.69, "Q5_K_M"),
    (QuantFormat::Q4KM, 4.85, "Q4_K_M"),
    (QuantFormat::Iq4Xs, 4.25, "IQ4_XS"),
    (QuantFormat::Iq3S, 3.44, "IQ3_S"),
    (QuantFormat::Iq2Xxs, 2.06, "IQ2_XXS"),
    (QuantFormat::Mxfp4, 4.25, "MXFP4"),
    (QuantFormat::Nvfp4, 4.50, "NVFP4"),
    (QuantFormat::Nf4, 4.50, "NF4"),
    (QuantFormat::Nf4DoubleQuant, 4.127, "NF4-DQ"),
];

impl QuantFormat {
    /// Exact effective bits per parameter (including block scales/zero-points).
    #[must_use]
    pub fn bits_per_param(self) -> f64 {
        self.spec().0
    }

    /// (bits per parameter, label) from `QUANT_SPECS`, which lists every variant.
    fn spec(self) -> (f64, &'static str) {
        QUANT_SPECS
            .iter()
            .find(|(q, _, _)| *q == self)
            .map_or((0.0, ""), |&(_, bits, label)| (bits, label))
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        self.spec().1
    }
}

/// Architecture specification for an open-weight model (dense, GQA, MoE, or MLA).
#[derive(Clone, Debug, PartialEq)]
pub struct ModelSpec {
    pub id: String,
    pub display_name: String,
    pub total_params_b: f64,
    pub active_params_b: f64,
    pub num_layers: usize,
    pub hidden_size: usize,
    pub num_heads: usize,
    pub num_kv_heads: usize,
    pub head_dim: usize,
    pub intermediate_size: usize,
    pub vocab_size: usize,
    pub tie_word_embeddings: bool,
    /// DeepSeek-V3 Multi-Head Latent Attention compressed KV dim (`kv_lora_rank + qk_rope_head_dim`).
    pub mla_kv_dim: Option<usize>,
    /// Optional sliding window attention length (e.g. Gemma-2 4096).
    pub sliding_window: Option<usize>,
}

impl ModelSpec {
    #[must_use]
    pub fn embed_and_head_params(&self) -> f64 {
        let mult = if self.tie_word_embeddings { 1.0 } else { 2.0 };
        mult * (self.vocab_size as f64) * (self.hidden_size as f64)
    }

    #[must_use]
    pub fn norm_params(&self) -> f64 {
        (2 * self.num_layers + 1) as f64 * self.hidden_size as f64
    }
}

/// Hardware specification for a GPU / unified-memory accelerator.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub vram_gib: f64,
    pub bf16_tflops: f64,
    /// Native FP8 Tensor Core TFLOPS (`0.0` when hardware lacks native FP8).
    pub fp8_tflops: f64,
    pub hbm_bw_gb_s: f64,
    pub interconnect_gb_s: f64,
    pub hourly_usd: f64,
}

impl GpuSpec {
    /// Effective peak compute TFLOPS for `quant` (uses native FP8 when available, else BF16).
    #[must_use]
    pub fn effective_tflops(&self, quant: QuantFormat) -> f64 {
        if quant == QuantFormat::Fp8 && self.fp8_tflops > 0.0 {
            self.fp8_tflops
        } else {
            self.bf16_tflops
        }
    }
}

/// 10 cited open-weight model presets.
#[must_use]
pub fn model_presets() -> Vec<ModelSpec> {
    vec![
        ModelSpec {
            id: "qwen2.5-7b".into(),
            display_name: "Qwen2.5-7B".into(),
            total_params_b: 7.61,
            active_params_b: 7.61,
            num_layers: 28,
            hidden_size: 3584,
            num_heads: 28,
            num_kv_heads: 4,
            head_dim: 128,
            intermediate_size: 18944,
            vocab_size: 152_064,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "qwen2.5-32b".into(),
            display_name: "Qwen2.5-32B".into(),
            total_params_b: 32.76,
            active_params_b: 32.76,
            num_layers: 64,
            hidden_size: 5120,
            num_heads: 40,
            num_kv_heads: 8,
            head_dim: 128,
            intermediate_size: 27648,
            vocab_size: 152_064,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "qwen2.5-72b".into(),
            display_name: "Qwen2.5-72B".into(),
            total_params_b: 72.71,
            active_params_b: 72.71,
            num_layers: 80,
            hidden_size: 8192,
            num_heads: 64,
            num_kv_heads: 8,
            head_dim: 128,
            intermediate_size: 29568,
            vocab_size: 152_064,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "llama-3.1-8b".into(),
            display_name: "Llama-3.1-8B".into(),
            total_params_b: 8.03,
            active_params_b: 8.03,
            num_layers: 32,
            hidden_size: 4096,
            num_heads: 32,
            num_kv_heads: 8,
            head_dim: 128,
            intermediate_size: 14336,
            vocab_size: 128_256,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "llama-3.1-70b".into(),
            display_name: "Llama-3.1-70B".into(),
            total_params_b: 70.55,
            active_params_b: 70.55,
            num_layers: 80,
            hidden_size: 8192,
            num_heads: 64,
            num_kv_heads: 8,
            head_dim: 128,
            intermediate_size: 28672,
            vocab_size: 128_256,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "deepseek-v3".into(),
            display_name: "DeepSeek-V3 (671B/37B MoE+MLA)".into(),
            total_params_b: 671.0,
            active_params_b: 37.0,
            num_layers: 61,
            hidden_size: 7168,
            num_heads: 128,
            num_kv_heads: 128,
            head_dim: 128,
            intermediate_size: 18432,
            vocab_size: 129_280,
            tie_word_embeddings: false,
            mla_kv_dim: Some(512 + 64),
            sliding_window: None,
        },
        ModelSpec {
            id: "mistral-7b-v0.3".into(),
            display_name: "Mistral-7B-v0.3".into(),
            total_params_b: 7.25,
            active_params_b: 7.25,
            num_layers: 32,
            hidden_size: 4096,
            num_heads: 32,
            num_kv_heads: 8,
            head_dim: 128,
            intermediate_size: 14336,
            vocab_size: 32_768,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "mixtral-8x7b".into(),
            display_name: "Mixtral-8x7B (46.7B/12.9B MoE)".into(),
            total_params_b: 46.7,
            active_params_b: 12.9,
            num_layers: 32,
            hidden_size: 4096,
            num_heads: 32,
            num_kv_heads: 8,
            head_dim: 128,
            intermediate_size: 14336,
            vocab_size: 32_000,
            tie_word_embeddings: false,
            mla_kv_dim: None,
            sliding_window: None,
        },
        ModelSpec {
            id: "gemma-2-9b".into(),
            display_name: "Gemma-2-9B (Sliding Window)".into(),
            total_params_b: 9.24,
            active_params_b: 9.24,
            num_layers: 42,
            hidden_size: 3584,
            num_heads: 16,
            num_kv_heads: 8,
            head_dim: 256,
            intermediate_size: 14336,
            vocab_size: 256_000,
            tie_word_embeddings: true,
            mla_kv_dim: None,
            sliding_window: Some(4096),
        },
        ModelSpec {
            id: "whisper-large-v3".into(),
            display_name: "Whisper-large-v3".into(),
            total_params_b: 1.55,
            active_params_b: 1.55,
            num_layers: 32,
            hidden_size: 1280,
            num_heads: 20,
            num_kv_heads: 20,
            head_dim: 64,
            intermediate_size: 5120,
            vocab_size: 51_866,
            tie_word_embeddings: true,
            mla_kv_dim: None,
            sliding_window: None,
        },
    ]
}

/// 7 cited GPU / Apple Silicon presets (usable HBM & 75% macOS wired memory caps).
#[must_use]
pub fn gpu_presets() -> Vec<GpuSpec> {
    vec![
        GpuSpec {
            id: "rtx-4090",
            display_name: "NVIDIA RTX 4090 24GB",
            vram_gib: 24.0,
            bf16_tflops: 165.2,
            fp8_tflops: 330.3,
            hbm_bw_gb_s: 1008.0,
            interconnect_gb_s: 32.0,
            hourly_usd: 0.44,
        },
        GpuSpec {
            id: "a100-80gb",
            display_name: "NVIDIA A100 80GB SXM",
            vram_gib: 79.15,
            bf16_tflops: 312.0,
            fp8_tflops: 0.0,
            hbm_bw_gb_s: 2039.0,
            interconnect_gb_s: 600.0,
            hourly_usd: 1.69,
        },
        GpuSpec {
            id: "h100-80gb",
            display_name: "NVIDIA H100 80GB SXM",
            vram_gib: 79.15,
            bf16_tflops: 989.0,
            fp8_tflops: 1979.0,
            hbm_bw_gb_s: 3350.0,
            interconnect_gb_s: 900.0,
            hourly_usd: 2.99,
        },
        GpuSpec {
            id: "h200-141gb",
            display_name: "NVIDIA H200 141GB SXM",
            vram_gib: 141.0,
            bf16_tflops: 989.0,
            fp8_tflops: 1979.0,
            hbm_bw_gb_s: 4800.0,
            interconnect_gb_s: 900.0,
            hourly_usd: 3.99,
        },
        GpuSpec {
            id: "b200-192gb",
            display_name: "NVIDIA B200 192GB",
            vram_gib: 192.0,
            bf16_tflops: 2250.0,
            fp8_tflops: 4500.0,
            hbm_bw_gb_s: 8000.0,
            interconnect_gb_s: 1800.0,
            hourly_usd: 6.50,
        },
        GpuSpec {
            id: "m4-max-128gb",
            display_name: "Apple M4 Max 128GB (96 GiB wired)",
            vram_gib: 96.0,
            bf16_tflops: 36.0,
            fp8_tflops: 0.0,
            hbm_bw_gb_s: 546.0,
            interconnect_gb_s: 120.0,
            hourly_usd: 0.80,
        },
        GpuSpec {
            id: "m3-ultra-192gb",
            display_name: "Apple M3 Ultra 192GB (144 GiB wired)",
            vram_gib: 144.0,
            bf16_tflops: 54.0,
            fp8_tflops: 0.0,
            hbm_bw_gb_s: 819.0,
            interconnect_gb_s: 120.0,
            hourly_usd: 1.20,
        },
    ]
}

#[must_use]
pub fn find_model(id: &str) -> Option<ModelSpec> {
    model_presets().into_iter().find(|m| m.id == id)
}

#[must_use]
pub fn find_gpu(id: &str) -> Option<GpuSpec> {
    gpu_presets().into_iter().find(|g| g.id == id)
}

#[cfg(test)]
mod preset_param_and_fallback_pins {
    use super::*;

    #[test]
    fn embed_head_and_norm_params_match_hand_derived_counts() {
        // Untied: 2 * 152_064 * 3584. Tied: 1 * 256_000 * 3584.
        let qwen = find_model("qwen2.5-7b").unwrap();
        assert!((qwen.embed_and_head_params() - 1_089_994_752.0).abs() < 1e-6);
        assert!((qwen.norm_params() - 204_288.0).abs() < 1e-6);
        let gemma = find_model("gemma-2-9b").unwrap();
        assert!((gemma.embed_and_head_params() - 917_504_000.0).abs() < 1e-6);
        assert!((gemma.norm_params() - 304_640.0).abs() < 1e-6);
    }

    #[test]
    fn effective_tflops_uses_bf16_unless_native_fp8_is_present() {
        let h100 = find_gpu("h100-80gb").unwrap();
        assert!((h100.effective_tflops(QuantFormat::Bf16) - 989.0).abs() < 1e-6);
        assert!((h100.effective_tflops(QuantFormat::Q4KM) - 989.0).abs() < 1e-6);
        // M4 Max has fp8_tflops 0.0, so FP8 falls back to its BF16 figure.
        let m4 = find_gpu("m4-max-128gb").unwrap();
        assert!((m4.effective_tflops(QuantFormat::Fp8) - 36.0).abs() < 1e-6);
        assert!((m4.effective_tflops(QuantFormat::Bf16) - 36.0).abs() < 1e-6);
    }
}
