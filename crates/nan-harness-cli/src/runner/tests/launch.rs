use super::*;

#[test]
fn launch_announcement_describes_each_model_source() {
    let cases = [
        (
            LaunchModel {
                id: "glm5.3".to_owned(),
                source: LaunchModelSource::Explicit,
                reasoning: Some(ReasoningSelection::Toggle(false)),
            },
            "Starting codex with model 'glm5.3'.",
        ),
        (
            LaunchModel {
                id: "future-model".to_owned(),
                source: LaunchModelSource::ExplicitUndiscovered,
                reasoning: None,
            },
            "Starting codex with model 'future-model'.",
        ),
        (
            LaunchModel {
                id: "glm5.3".to_owned(),
                source: LaunchModelSource::Remembered,
                reasoning: Some(ReasoningSelection::Effort(ReasoningEffort::High)),
            },
            "Starting codex with model 'glm5.3' (remembered from your last session; override with --model).",
        ),
        (
            LaunchModel {
                id: "qwen3.6".to_owned(),
                source: LaunchModelSource::Default,
                reasoning: None,
            },
            "Starting codex with model 'qwen3.6' (default; override with --model).",
        ),
        (
            LaunchModel {
                id: "glm5.3-flash".to_owned(),
                source: LaunchModelSource::Fallback,
                reasoning: None,
            },
            "Starting codex with model 'glm5.3-flash' (provider-selected fallback).",
        ),
    ];

    for (model, expected) in cases {
        assert_eq!(
            format_launch_announcement(HarnessKind::Codex, &model),
            expected
        );
    }
}

#[test]
fn non_zero_exit_bookend_explains_failures_only() {
    assert_eq!(
        format_exit_bookend(HarnessKind::Codex, ExecutionOutcome::Failed, 7),
        Some((
            "codex exited with code 7.".to_owned(),
            "If this looks like a setup problem, run `nanh doctor codex`.".to_owned(),
        ))
    );
    assert_eq!(
        format_exit_bookend(HarnessKind::Codex, ExecutionOutcome::Succeeded, 0),
        None
    );
    assert_eq!(
        format_exit_bookend(
            HarnessKind::Codex,
            ExecutionOutcome::Cancelled(SignalKind::Interrupt),
            130
        ),
        None
    );
    assert_eq!(
        format_exit_bookend(
            HarnessKind::Codex,
            ExecutionOutcome::Cancelled(SignalKind::Terminate),
            143
        ),
        None
    );
}

#[test]
fn responses_only_models_are_rejected_for_direct_chat_completions() {
    for model in ["gpt-6.1-sol", "gpt-6.1-terra", "gpt-6-astra"] {
        let error = validate_direct_chat_gateway_model(model, true)
            .expect_err("direct NaN chat cannot serve tools for a Responses-only model");
        assert!(
            matches!(
                error,
                CliError::InvalidPlan(PlanError::InvalidField {
                    field: "transport",
                    ..
                })
            ),
            "{model} should report the transport requirement"
        );
    }
}

#[test]
fn chat_completions_models_are_allowed_without_the_gateway() {
    for model in ["qwen3.6", "claude-opus-5-5", "future-model"] {
        validate_direct_chat_gateway_model(model, true)
            .expect("chat completions models can use direct NaN requests");
    }
}

#[test]
fn responses_models_are_allowed_through_the_local_gateway() {
    for model in ["gpt-6.1-sol", "gpt-6.1-terra", "gpt-6-astra"] {
        validate_direct_chat_gateway_model(model, false)
            .expect("the local gateway serves Responses models");
    }
}

#[test]
fn implicit_fallback_skips_responses_models_without_the_chat_gateway() {
    let selected = LaunchModel {
        id: "old-model".to_owned(),
        source: LaunchModelSource::Remembered,
        reasoning: None,
    };
    let error = RuntimeError::Bridge(BridgeError::SelectedModelUnavailable {
        model: "old-model".to_owned(),
        available: vec!["gpt-6.1-sol".to_owned(), "glm5.3-flash".to_owned()],
    });
    let models = [
        coding_model_profile("gpt-6.1-sol").expect("bundled Responses profile"),
        coding_model_profile("glm5.3-flash").expect("bundled chat profile"),
    ];
    let fallback_id = |disable_direct_chat_gateway| {
        fallback_model(&selected, &error, &models, disable_direct_chat_gateway)
            .map(|model| model.id)
    };

    assert_eq!(fallback_id(false).as_deref(), Some("gpt-6.1-sol"));
    assert_eq!(
        fallback_id(true).as_deref(),
        Some("glm5.3-flash"),
        "direct chat cannot run the Responses-only model, so the fallback must be a chat model"
    );

    let responses_only = RuntimeError::Bridge(BridgeError::SelectedModelUnavailable {
        model: "old-model".to_owned(),
        available: vec!["gpt-6.1-sol".to_owned()],
    });
    assert_eq!(
        fallback_model(&selected, &responses_only, &models[..1], true),
        None,
        "with no usable fallback the original unavailable-model error should surface"
    );
}
