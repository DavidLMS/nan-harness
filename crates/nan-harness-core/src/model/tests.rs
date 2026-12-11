use super::{
    CodingModelProfile, GENERIC_CODING_MODEL_DESCRIPTION, GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS,
    InferenceApi, KNOWN_CODING_MODELS, ProfileSource, ReasoningEffort, ReasoningHint,
    ReasoningParameter, ReasoningPolicy, ReasoningSelection, SupportedReasoningEfforts,
    coding_model_profile, coding_models_from_provider_ids, known_coding_model,
};
use std::collections::BTreeSet;

#[test]
fn coding_model_metadata_is_complete_and_uniquely_addressable() {
    let ids = KNOWN_CODING_MODELS
        .iter()
        .map(|model| model.id)
        .collect::<BTreeSet<_>>();

    assert_eq!(ids.len(), KNOWN_CODING_MODELS.len());
    for model in KNOWN_CODING_MODELS {
        assert!(!model.display_name.trim().is_empty());
        assert!(!model.description.trim().is_empty());
        assert!(model.context_window > 0);
        assert!(model.max_output_tokens > 0);
        assert_eq!(known_coding_model(model.id), Some(&model));
    }
}

#[test]
fn live_catalog_enriches_known_models_and_accepts_unknown_text_models() {
    let models = coding_models_from_provider_ids([
        "deepseek-v4-flash-0731".to_owned(),
        "qwen3.6".to_owned(),
        "qwen3.6".to_owned(),
        "glm5.3".to_owned(),
    ]);

    assert_eq!(
        models
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        ["qwen3.6", "glm5.3", "deepseek-v4-flash-0731"]
    );
    let provisional = models
        .iter()
        .find(|model| model.id == "deepseek-v4-flash-0731")
        .expect("new model should remain selectable");
    assert_eq!(provisional.source, ProfileSource::Generic);
    assert_eq!(provisional.description, GENERIC_CODING_MODEL_DESCRIPTION);
    assert_eq!(provisional.reasoning, ReasoningPolicy::Unknown);
}

#[test]
fn live_catalog_excludes_only_known_non_coding_models() {
    let models = coding_models_from_provider_ids([
        "whisper".to_owned(),
        "qwen3-embedding".to_owned(),
        "rerank".to_owned(),
        "kokoro".to_owned(),
        "flux-2-klein".to_owned(),
        "qwen-image-2.1".to_owned(),
        "minimax-h3".to_owned(),
        "future-text-model".to_owned(),
    ]);

    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "future-text-model");
    assert!(coding_model_profile("qwen-image-2.1").is_none());
    assert!(coding_model_profile("whisper").is_none());
    assert!(coding_model_profile("minimax-h3").is_none());
}

#[test]
fn bundled_reasoning_policies_are_explicit_model_metadata() {
    for id in ["qwen3.6", "gemma4"] {
        assert_eq!(
            known_coding_model(id).unwrap().reasoning,
            ReasoningPolicy::Effort {
                supported: SupportedReasoningEfforts::ALL,
                default: ReasoningEffort::High,
                supports_disabled: true,
            }
        );
    }
    for id in ["glm5.3", "glm5.3-flash"] {
        assert_eq!(
            known_coding_model(id).unwrap().reasoning,
            ReasoningPolicy::Effort {
                supported: SupportedReasoningEfforts::ALL,
                default: ReasoningEffort::Medium,
                supports_disabled: false,
            }
        );
    }
    for id in ["deepseek-v4-flash", "qwen3.8-flash"] {
        assert_eq!(
            known_coding_model(id).unwrap().reasoning,
            ReasoningPolicy::AlwaysOn
        );
    }
    assert_eq!(
        known_coding_model("mimo-v2.6-flash").unwrap().reasoning,
        ReasoningPolicy::Toggle {
            default_enabled: true
        }
    );
    assert_eq!(
        known_coding_model("glm5.4").unwrap().reasoning,
        ReasoningPolicy::Effort {
            supported: SupportedReasoningEfforts::LOW_HIGH_MAX,
            default: ReasoningEffort::High,
            supports_disabled: false,
        }
    );
    for id in ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"] {
        assert_eq!(
            known_coding_model(id).unwrap().reasoning,
            ReasoningPolicy::Effort {
                supported: SupportedReasoningEfforts::ALL,
                default: ReasoningEffort::High,
                supports_disabled: true,
            }
        );
    }
}

#[test]
fn new_nan_models_use_announced_context_and_modalities() {
    let deepseek = known_coding_model("deepseek-v4-flash").expect("DeepSeek V4.1 Flash profile");
    assert_eq!(deepseek.context_window, 1_000_000);
    assert_eq!(deepseek.max_output_tokens, 262_144);
    assert!(deepseek.image_input);
    assert!(deepseek.description.contains("vision"));

    let qwen = known_coding_model("qwen3.8-flash").expect("Qwen 3.8 profile");
    assert_eq!(qwen.context_window, 1_000_000);
    assert_eq!(
        qwen.max_output_tokens,
        GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS
    );
    assert!(qwen.image_input);
    assert!(qwen.description.contains("vision"));

    let glm = known_coding_model("glm5.3-flash").expect("GLM 5.3 profile");
    assert_eq!(glm.context_window, 1_000_000);
    assert_eq!(
        glm.max_output_tokens,
        GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS
    );
    assert!(glm.image_input);
    assert!(glm.description.contains("vision"));

    let glm = known_coding_model("glm5.3").expect("GLM 5.3 profile");
    assert_eq!(glm.context_window, 1_000_000);
    assert_eq!(
        glm.max_output_tokens,
        GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS
    );
    assert!(!glm.image_input);
    assert!(!glm.description.contains("vision"));
}

#[test]
fn glm5_4_profile_uses_documented_limits_and_always_on_effort_levels() {
    let glm = known_coding_model("glm5.4").expect("GLM 5.4 profile");
    assert_eq!(glm.display_name, "NaN · GLM 5.4");
    assert_eq!(glm.context_window, 1_048_576);
    assert_eq!(glm.max_output_tokens, 131_072);
    assert!(glm.image_input);
    assert!(glm.description.contains("vision"));

    let policy = glm.reasoning;
    assert_eq!(
        policy.default_selection(),
        ReasoningSelection::Effort(ReasoningEffort::High)
    );
    for effort in [
        ReasoningEffort::Low,
        ReasoningEffort::High,
        ReasoningEffort::Max,
    ] {
        assert!(policy.accepts(ReasoningSelection::Effort(effort)));
    }
    assert!(!policy.accepts(ReasoningSelection::Effort(ReasoningEffort::Medium)));
    assert!(!policy.accepts(ReasoningSelection::Toggle(false)));
    assert!(!policy.accepts(ReasoningSelection::Toggle(true)));
    assert_eq!(policy.resolve_hint(ReasoningHint::Disabled), None);
    assert_eq!(
        policy.resolve_hint(ReasoningHint::ExtraHigh),
        Some(ReasoningSelection::Effort(ReasoningEffort::Max))
    );
}

#[test]
fn claude_5_5_profiles_expose_vision_and_reasoning_off() {
    for (id, display_name) in [
        ("claude-opus-5-5", "NaN · Claude Opus 5.5"),
        ("claude-sonnet-5-5", "NaN · Claude Sonnet 5.5"),
        ("claude-haiku-5-5", "NaN · Claude Haiku 5.5"),
    ] {
        let profile = known_coding_model(id).expect("Claude 5.5 profile");
        assert_eq!(profile.display_name, display_name);
        assert_eq!(profile.context_window, 1_000_000);
        assert_eq!(profile.max_output_tokens, 128_000);
        assert!(profile.image_input);
        assert!(profile.description.contains("vision"));
        assert_eq!(
            profile.reasoning.default_selection(),
            ReasoningSelection::Effort(ReasoningEffort::High)
        );
        assert!(profile.reasoning.accepts(ReasoningSelection::Toggle(false)));
        assert!(
            profile
                .reasoning
                .accepts(ReasoningSelection::Effort(ReasoningEffort::Max))
        );
        assert_eq!(
            profile.reasoning.resolve_hint(ReasoningHint::Disabled),
            Some(ReasoningSelection::Toggle(false))
        );
    }
}

#[test]
fn glm5_2_is_no_longer_a_bundled_profile() {
    assert!(known_coding_model("glm5.2").is_none());
    let models = coding_models_from_provider_ids(["glm5.2".to_owned()]);
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].source, ProfileSource::Generic);
    assert_eq!(models[0].reasoning, ReasoningPolicy::Unknown);
}

#[test]
fn live_catalog_enriches_new_models_without_changing_availability_rules() {
    let models = coding_models_from_provider_ids([
        "qwen3.8-flash".to_owned(),
        "glm5.3-flash".to_owned(),
        "glm5.3".to_owned(),
        "future-nan-model".to_owned(),
    ]);

    assert_eq!(
        models
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        [
            "qwen3.8-flash",
            "glm5.3-flash",
            "glm5.3",
            "future-nan-model"
        ]
    );
    assert_eq!(models[0].source, ProfileSource::Bundled);
    assert_eq!(models[1].source, ProfileSource::Bundled);
    assert_eq!(models[2].source, ProfileSource::Bundled);
    assert_eq!(models[3].source, ProfileSource::Generic);
}

#[test]
fn auto_is_distinct_from_an_explicit_reasoning_parameter() {
    assert_eq!(ReasoningSelection::Auto.explicit_parameter(), None);
    assert_eq!(
        ReasoningSelection::Toggle(false).explicit_parameter(),
        Some(ReasoningParameter::Toggle(false))
    );
    assert_eq!(
        ReasoningSelection::Effort(ReasoningEffort::High).explicit_parameter(),
        Some(ReasoningParameter::Effort(ReasoningEffort::High))
    );
}

#[test]
fn reasoning_policy_validates_only_controls_the_model_declares() {
    let effort = known_coding_model("glm5.4").expect("known model").reasoning;
    assert!(effort.accepts(ReasoningSelection::Auto));
    assert!(effort.accepts(ReasoningSelection::Effort(ReasoningEffort::Low)));
    assert!(!effort.accepts(ReasoningSelection::Effort(ReasoningEffort::Medium)));
    assert!(!effort.accepts(ReasoningSelection::Toggle(true)));

    let always_on = ReasoningPolicy::AlwaysOn;
    assert!(always_on.accepts(ReasoningSelection::Toggle(true)));
    assert!(!always_on.accepts(ReasoningSelection::Toggle(false)));
    assert!(!ReasoningPolicy::Unknown.accepts(ReasoningSelection::Toggle(true)));
    assert!(!ReasoningPolicy::Unsupported.accepts(ReasoningSelection::Toggle(true)));
}

#[test]
fn reasoning_hints_resolve_against_model_capabilities() {
    let toggle = ReasoningPolicy::Toggle {
        default_enabled: false,
    };
    assert_eq!(
        toggle.resolve_hint(ReasoningHint::Disabled),
        Some(ReasoningSelection::Toggle(false))
    );
    assert_eq!(
        toggle.resolve_hint(ReasoningHint::Medium),
        Some(ReasoningSelection::Toggle(true))
    );

    let effort = known_coding_model("glm5.4").expect("known model").reasoning;
    assert_eq!(effort.resolve_hint(ReasoningHint::Disabled), None);
    assert_eq!(
        effort.resolve_hint(ReasoningHint::Medium),
        Some(ReasoningSelection::Effort(ReasoningEffort::High))
    );
    assert_eq!(
        effort.resolve_hint(ReasoningHint::High),
        Some(ReasoningSelection::Effort(ReasoningEffort::High))
    );
    assert_eq!(
        effort.resolve_hint(ReasoningHint::ExtraHigh),
        Some(ReasoningSelection::Effort(ReasoningEffort::Max))
    );

    assert_eq!(
        ReasoningPolicy::AlwaysOn.resolve_hint(ReasoningHint::Medium),
        Some(ReasoningSelection::Toggle(true))
    );
    assert_eq!(
        ReasoningPolicy::AlwaysOn.resolve_hint(ReasoningHint::Disabled),
        None
    );
    assert_eq!(
        ReasoningPolicy::Unsupported.resolve_hint(ReasoningHint::Medium),
        Some(ReasoningSelection::Auto)
    );
    assert_eq!(
        ReasoningPolicy::Unknown.resolve_hint(ReasoningHint::Medium),
        Some(ReasoningSelection::Auto)
    );
}

#[test]
fn unsupported_effort_hints_resolve_to_the_nearest_supported_level() {
    use ReasoningEffort::{High, Low, Max, Medium};
    let effort = |supported| ReasoningPolicy::Effort {
        supported,
        default: High,
        supports_disabled: false,
    };
    let resolve = |policy: ReasoningPolicy, hint| match policy.resolve_hint(hint) {
        Some(ReasoningSelection::Effort(effort)) => effort,
        other => panic!("{hint:?} resolved to {other:?}"),
    };
    let hints = [
        ReasoningHint::Low,
        ReasoningHint::Medium,
        ReasoningHint::High,
        ReasoningHint::ExtraHigh,
    ];
    let expected = |levels: [ReasoningEffort; 4]| hints.into_iter().zip(levels);

    // NaN runs GLM medium as high; the bridge must forward the same level.
    let glm = known_coding_model("glm5.4")
        .expect("GLM 5.4 profile")
        .reasoning;
    for (hint, level) in expected([Low, High, High, Max]) {
        assert_eq!(resolve(glm, hint), level, "glm5.4 {hint:?}");
    }
    // Sets that contain the requested level keep it unchanged.
    for (hint, level) in expected([Low, Medium, High, Max]) {
        assert_eq!(resolve(effort(SupportedReasoningEfforts::ALL), hint), level);
    }
    for (hint, level) in expected([Low, Medium, High, High]) {
        assert_eq!(
            resolve(effort(SupportedReasoningEfforts::STANDARD), hint),
            level
        );
    }
}

#[test]
fn reasoning_contract_serializes_with_stable_discriminants() {
    assert_eq!(
        serde_json::to_value(ReasoningPolicy::Toggle {
            default_enabled: true,
        })
        .expect("serializable"),
        serde_json::json!({"kind": "toggle", "defaultEnabled": true})
    );
    assert_eq!(
        serde_json::to_value(ReasoningSelection::Auto).expect("serializable"),
        serde_json::json!({"kind": "auto"})
    );
}

#[test]
fn mimo_upgrade_preserves_discovery_for_the_retired_profile() {
    let models = coding_models_from_provider_ids([
        "mimo-v2.5".to_owned(),
        "qwen-image-2.1".to_owned(),
        "mimo-v2.6-flash".to_owned(),
    ]);
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "mimo-v2.6-flash");
    assert_eq!(models[0].source, ProfileSource::Bundled);
    assert_eq!(models[0].context_window, 1_000_000);
    assert_eq!(models[0].max_output_tokens, 131_072);
    assert!(models[0].image_input);
    assert_eq!(models[1].id, "mimo-v2.5");
    assert_eq!(models[1].source, ProfileSource::Generic);
    assert_eq!(models[1].reasoning, ReasoningPolicy::Unknown);
    assert_eq!(models[1].description, GENERIC_CODING_MODEL_DESCRIPTION);
    assert!(known_coding_model("mimo-v2.5").is_none());

    let models = coding_models_from_provider_ids(["mimo-v2.6-flash".to_owned()]);
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "mimo-v2.6-flash");
}

#[test]
fn effort_policy_loads_legacy_state_and_round_trips_new_controls() {
    let legacy: ReasoningPolicy = serde_json::from_value(serde_json::json!({
        "kind": "effort", "supported": ["low", "medium", "high"], "default": "medium"
    }))
    .expect("legacy effort state remains readable");
    assert!(!legacy.accepts(ReasoningSelection::Toggle(false)));
    assert!(!legacy.accepts(ReasoningSelection::Effort(ReasoningEffort::Max)));
    let current = known_coding_model("qwen3.6").unwrap().reasoning;
    let value = serde_json::to_value(current).unwrap();
    assert_eq!(
        value["supported"],
        serde_json::json!(["low", "medium", "high", "max"])
    );
    assert_eq!(value["supportsDisabled"], true);
    assert_eq!(
        serde_json::from_value::<ReasoningPolicy>(value).unwrap(),
        current
    );
    assert_eq!(
        current.resolve_hint(ReasoningHint::Disabled),
        Some(ReasoningSelection::Toggle(false))
    );
    assert_eq!(
        current.resolve_hint(ReasoningHint::ExtraHigh),
        Some(ReasoningSelection::Effort(ReasoningEffort::Max))
    );
    for values in [serde_json::json!([]), serde_json::json!(["low", "low"])] {
        assert!(serde_json::from_value::<SupportedReasoningEfforts>(values).is_err());
    }
}

#[test]
fn gpt_profiles_are_served_through_responses_with_documented_limits() {
    let expected = [
        ("gpt-6.1-sol", "NaN · GPT 6.1 Sol", false),
        ("gpt-6.1-terra", "NaN · GPT 6.1 Terra", true),
        ("gpt-6-astra", "NaN · GPT 6 Astra", false),
    ];
    for (id, display_name, supports_disabled) in expected {
        let model = known_coding_model(id).expect("GPT profile");
        assert_eq!(model.display_name, display_name);
        assert_eq!(model.inference_api, InferenceApi::Responses);
        assert_eq!(model.context_window, 1_050_000);
        assert_eq!(model.max_output_tokens, 128_000);
        assert!(model.image_input);
        assert!(model.description.contains("tools"));
        assert_eq!(
            model.reasoning,
            ReasoningPolicy::Effort {
                supported: SupportedReasoningEfforts::ALL,
                default: ReasoningEffort::Medium,
                supports_disabled,
            }
        );
    }
}

#[test]
fn only_gpt_profiles_opt_into_the_responses_endpoint() {
    for model in KNOWN_CODING_MODELS {
        let expected = if model.id.starts_with("gpt-") {
            InferenceApi::Responses
        } else {
            InferenceApi::ChatCompletions
        };
        assert_eq!(model.inference_api, expected, "{}", model.id);
    }
    assert_eq!(
        CodingModelProfile::generic("future-model").inference_api,
        InferenceApi::ChatCompletions
    );
    assert_eq!(
        coding_model_profile("gpt-6-astra").unwrap().inference_api,
        InferenceApi::Responses
    );
}

#[test]
fn profile_json_without_inference_api_deserializes_as_chat_completions() {
    let persisted = serde_json::json!({
        "id": "qwen3.6",
        "displayName": "NaN · Qwen 3.6",
        "description": "General reasoning · tools + vision · 256K",
        "contextWindow": 262_144,
        "maxOutputTokens": 65_536,
        "imageInput": true,
        "reasoning": {
            "kind": "effort",
            "supported": ["low", "medium", "high", "max"],
            "default": "high",
            "supportsDisabled": true
        },
        "source": "bundled"
    });

    let profile: CodingModelProfile =
        serde_json::from_value(persisted).expect("profile persisted before inference_api");
    assert_eq!(profile.inference_api, InferenceApi::ChatCompletions);
    assert_eq!(profile.id, "qwen3.6");
}

#[test]
fn external_models_receive_bundled_profiles_without_invented_reasoning_controls() {
    for (id, output, vision) in [
        ("kimi-k3.1-pro", 1_000_000, true),
        ("qwen3.8-max", 131_072, true),
        ("deepseek-v4-pro", 393_216, false),
        ("hy4", 65_536, true),
        ("hy4-flash", 64_000, false),
        ("qwen4-max", 131_000, false),
    ] {
        let models = coding_models_from_provider_ids([id.to_owned()]);
        assert_eq!(models.len(), 1);
        let profile = &models[0];
        assert_eq!(profile.id, id);
        assert_eq!(profile.source, ProfileSource::Bundled);
        assert_eq!(profile.context_window, 1_000_000);
        assert_eq!(profile.max_output_tokens, output);
        assert_eq!(profile.image_input, vision);
        assert_eq!(profile.reasoning, ReasoningPolicy::Unknown);
        assert_eq!(
            profile.reasoning.default_selection(),
            ReasoningSelection::Auto
        );
        assert!(!profile.reasoning.accepts(ReasoningSelection::Toggle(false)));
        assert!(
            !profile
                .reasoning
                .accepts(ReasoningSelection::Effort(ReasoningEffort::High))
        );
    }
}

#[test]
fn new_chat_profiles_do_not_advertise_models_missing_from_discovery() {
    assert!(coding_models_from_provider_ids(Vec::<String>::new()).is_empty());
    let models = coding_models_from_provider_ids([
        "hy4-flash".to_owned(),
        "hy4-flash".to_owned(),
        "unprofiled-chat".to_owned(),
    ]);
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "hy4-flash");
    assert_eq!(models[0].source, ProfileSource::Bundled);
    assert_eq!(models[1].source, ProfileSource::Generic);
    assert!(models.iter().all(|model| model.id != "qwen4-max"));
}

#[test]
fn qwen4_small_moe_exposes_only_the_verified_reasoning_switch() {
    let models = coding_models_from_provider_ids(["qwen4-35b-a3b".to_owned()]);
    assert_eq!(models.len(), 1);
    let profile = &models[0];
    assert_eq!(profile.source, ProfileSource::Bundled);
    assert_eq!(profile.context_window, 262_144);
    assert_eq!(profile.max_output_tokens, 65_536);
    assert!(profile.image_input);
    assert_eq!(
        profile.reasoning.default_selection(),
        ReasoningSelection::Toggle(true)
    );
    assert!(profile.reasoning.accepts(ReasoningSelection::Toggle(false)));
    assert!(
        !profile
            .reasoning
            .accepts(ReasoningSelection::Effort(ReasoningEffort::High))
    );
}
