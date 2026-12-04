use super::{
    GENERIC_CODING_MODEL_DESCRIPTION, GENERIC_CODING_MODEL_MAX_OUTPUT_TOKENS, KNOWN_CODING_MODELS,
    ProfileSource, ReasoningEffort, ReasoningHint, ReasoningParameter, ReasoningPolicy,
    ReasoningSelection, coding_model_profile, coding_models_from_provider_ids, known_coding_model,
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
        "glm5.2".to_owned(),
    ]);

    assert_eq!(
        models
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        ["qwen3.6", "glm5.2", "deepseek-v4-flash-0731"]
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
                supported: super::reasoning::SupportedReasoningEfforts::ALL,
                default: ReasoningEffort::High,
                supports_disabled: true,
            }
        );
    }
    for id in ["glm5.3", "glm5.3-flash"] {
        assert_eq!(
            known_coding_model(id).unwrap().reasoning,
            ReasoningPolicy::Effort {
                supported: super::reasoning::SupportedReasoningEfforts::ALL,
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
        known_coding_model("glm5.2").unwrap().reasoning,
        ReasoningPolicy::Effort {
            supported: super::reasoning::SupportedReasoningEfforts::STANDARD,
            default: ReasoningEffort::Medium,
            supports_disabled: false,
        }
    );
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
    assert!(glm.image_input);
    assert!(glm.description.contains("vision"));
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
    let effort = known_coding_model("glm5.2").expect("known model").reasoning;
    assert!(effort.accepts(ReasoningSelection::Auto));
    assert!(effort.accepts(ReasoningSelection::Effort(ReasoningEffort::Low)));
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

    let effort = known_coding_model("glm5.2").expect("known model").reasoning;
    assert_eq!(effort.resolve_hint(ReasoningHint::Disabled), None);
    assert_eq!(
        effort.resolve_hint(ReasoningHint::Medium),
        Some(ReasoningSelection::Effort(ReasoningEffort::Medium))
    );
    assert_eq!(
        effort.resolve_hint(ReasoningHint::ExtraHigh),
        Some(ReasoningSelection::Effort(ReasoningEffort::High))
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
        assert!(
            serde_json::from_value::<super::reasoning::SupportedReasoningEfforts>(values).is_err()
        );
    }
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
