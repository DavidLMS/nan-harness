use super::reasoning::{ReasoningEffort, ReasoningPolicy, SupportedReasoningEfforts};
use serde::{Deserialize, Serialize};

pub const CLAUDE_GATEWAY_MODEL_PREFIX: &str = "anthropic/nan/";
pub const CLAUDE_AUTO_MODE_COMPATIBILITY_ALIAS: &str = "opus";
pub const CLAUDE_AUTO_MODE_PROVIDER_MODEL_ID: &str = "qwen4-35b-a3b";
/// Model used when neither the user nor a saved selection names one.
pub const DEFAULT_CODING_MODEL_ID: &str = "qwen4-35b-a3b";
pub const GENERIC_CODING_MODEL_DESCRIPTION: &str = "NaN text model · capabilities not yet profiled";
pub const GENERIC_CODING_MODEL_CONTEXT_WINDOW: u64 = 262_144;
pub const GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS: u64 = 32_768;
pub const KNOWN_NON_CODING_MODELS: [&str; 7] = [
    "whisper",
    "qwen3-embedding",
    "rerank",
    "kokoro",
    "flux-2-klein",
    "qwen-image-2.1",
    "minimax-h3",
];
pub const KNOWN_CODING_MODELS: [CodingModelMetadata; 21] = [
    CodingModelMetadata {
        id: "qwen3.6",
        display_name: "NaN · Qwen 3.6",
        description: "General reasoning · tools + vision · 256K",
        context_window: 262_144,
        max_output_tokens: 65_536,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::High,
            supports_disabled: true,
        },
    },
    // NaN model sheet and live probes (2026-12-04): reasoning is on by default
    // and can be disabled. Effort levels are accepted, but NaN does not define
    // their behavior and probes showed no reliable difference between them.
    CodingModelMetadata {
        id: "qwen4-35b-a3b",
        display_name: "NaN · Qwen4 35B A3B",
        description: "General reasoning · tools + vision · 256K",
        context_window: 262_144,
        max_output_tokens: 65_536,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Toggle {
            default_enabled: true,
        },
    },
    CodingModelMetadata {
        id: "qwen3.8-flash",
        display_name: "NaN · Qwen 3.8 Flash",
        description: "General reasoning · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        // NaN currently accepts the thinking parameter but does not honor its
        // enabled/disabled value. Do not expose a misleading disable control.
        reasoning: ReasoningPolicy::AlwaysOn,
    },
    CodingModelMetadata {
        id: "deepseek-v4-flash",
        display_name: "NaN · DeepSeek V4.1 Flash",
        description: "Advanced reasoning · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 262_144,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::AlwaysOn,
    },
    CodingModelMetadata {
        // Xiaomi documents 1M context and 128K output. NaN honors its shared
        // chat_template_kwargs.enable_thinking switch for this model.
        id: "mimo-v2.6-flash",
        display_name: "NaN · MiMo V2.6 Flash",
        description: "Omnimodal reasoning · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 131_072,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Toggle {
            default_enabled: true,
        },
    },
    CodingModelMetadata {
        id: "gemma4",
        display_name: "NaN · Gemma 4",
        description: "General reasoning · tools + vision · 256K",
        context_window: 262_144,
        max_output_tokens: 65_536,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::High,
            supports_disabled: true,
        },
    },
    CodingModelMetadata {
        id: "glm5.3-flash",
        display_name: "NaN · GLM 5.3 Flash",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::Medium,
            supports_disabled: false,
        },
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-12-11).
    // GLM 5.3 accepts text only; a request carrying an image is rejected.
    CodingModelMetadata {
        id: "glm5.3",
        display_name: "NaN · GLM 5.3",
        description: "Agentic coding · tools · 1M context",
        context_window: 1_000_000,
        max_output_tokens: GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS,
        image_input: false,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::Medium,
            supports_disabled: false,
        },
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-12-11).
    // GLM always reasons and cannot be turned off. NaN applies none and minimal
    // as low, medium as high and xhigh as max. Its default level is undocumented;
    // High is a maintainer choice because NaN maps medium to high.
    CodingModelMetadata {
        id: "glm5.4",
        display_name: "NaN · GLM 5.4",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_048_576,
        max_output_tokens: 131_072,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::LOW_HIGH_MAX,
            default: ReasoningEffort::High,
            supports_disabled: false,
        },
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-11-10).
    // These models have no published per-level reasoning contract yet. Unknown
    // preserves provider defaults without inventing toggle or effort controls.
    CodingModelMetadata {
        id: "kimi-k3.1-pro",
        display_name: "NaN · Kimi K3.1 Pro",
        description: "Agentic reasoning · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 1_000_000,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Unknown,
    },
    CodingModelMetadata {
        id: "qwen3.8-max",
        display_name: "NaN · Qwen 3.8 Max",
        description: "Advanced reasoning · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 131_072,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Unknown,
    },
    CodingModelMetadata {
        id: "deepseek-v4-pro",
        display_name: "NaN · DeepSeek V4-Pro (0813)",
        description: "Agentic reasoning · tools · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 393_216,
        image_input: false,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Unknown,
    },
    CodingModelMetadata {
        id: "hy4",
        display_name: "NaN · Hy4",
        description: "Agentic reasoning · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 65_536,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Unknown,
    },
    // NaN /v1/models (2026-11-16) advertises these chat models and exact limits.
    // Modalities and reasoning controls are not documented yet; do not infer
    // either from another model in the same family.
    CodingModelMetadata {
        id: "hy4-flash",
        display_name: "NaN · Hy4 Flash",
        description: "Text model · 1M context · capabilities pending verification",
        context_window: 1_000_000,
        max_output_tokens: 64_000,
        image_input: false,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Unknown,
    },
    CodingModelMetadata {
        id: "qwen4-max",
        display_name: "NaN · Qwen4 Max",
        description: "Text model · 1M context · capabilities pending verification",
        context_window: 1_000_000,
        max_output_tokens: 131_000,
        image_input: false,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Unknown,
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-12-11).
    // Claude profiles accept reasoning_effort none (off) and low, medium, high
    // and max. NaN documents no fixed default ("adaptive"); High is a maintainer
    // choice that matches Anthropic's default effort.
    CodingModelMetadata {
        id: "claude-opus-5-5",
        display_name: "NaN · Claude Opus 5.5",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 128_000,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::High,
            supports_disabled: true,
        },
    },
    CodingModelMetadata {
        id: "claude-sonnet-5-5",
        display_name: "NaN · Claude Sonnet 5.5",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 128_000,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::High,
            supports_disabled: true,
        },
    },
    CodingModelMetadata {
        id: "claude-haiku-5-5",
        display_name: "NaN · Claude Haiku 5.5",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_000_000,
        max_output_tokens: 128_000,
        image_input: true,
        inference_api: InferenceApi::ChatCompletions,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::High,
            supports_disabled: true,
        },
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-12-11).
    // GPT profiles accept tools only on /v1/responses. NaN documents no default
    // reasoning level; Medium is a maintainer choice.
    CodingModelMetadata {
        id: "gpt-6.1-sol",
        display_name: "NaN · GPT 6.1 Sol",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_050_000,
        max_output_tokens: 128_000,
        image_input: true,
        inference_api: InferenceApi::Responses,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::Medium,
            supports_disabled: false,
        },
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-12-11).
    CodingModelMetadata {
        id: "gpt-6.1-terra",
        display_name: "NaN · GPT 6.1 Terra",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_050_000,
        max_output_tokens: 128_000,
        image_input: true,
        inference_api: InferenceApi::Responses,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::Medium,
            supports_disabled: true,
        },
    },
    // NaN model sheets: https://nan.builders/docs/models (2026-12-11).
    CodingModelMetadata {
        id: "gpt-6-astra",
        display_name: "NaN · GPT 6 Astra",
        description: "Agentic coding · tools + vision · 1M context",
        context_window: 1_050_000,
        max_output_tokens: 128_000,
        image_input: true,
        inference_api: InferenceApi::Responses,
        reasoning: ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::ALL,
            default: ReasoningEffort::Medium,
            supports_disabled: false,
        },
    },
];

/// NaN upstream endpoint that serves a model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InferenceApi {
    /// NaN /v1/chat/completions.
    #[default]
    ChatCompletions,
    /// NaN /v1/responses.
    Responses,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodingModelMetadata {
    pub id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub context_window: u64,
    pub max_output_tokens: u64,
    pub image_input: bool,
    pub reasoning: ReasoningPolicy,
    /// NaN upstream endpoint this model must be called through. Models on
    /// `Responses` accept tools only there, so the bridge must not fall back
    /// to /v1/chat/completions for them.
    pub inference_api: InferenceApi,
}
