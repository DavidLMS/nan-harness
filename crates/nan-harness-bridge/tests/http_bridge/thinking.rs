use axum::http::StatusCode;
use nan_harness_bridge::{
    BridgeDiagnosticReason, BridgeModelPolicy, BridgeReasoningRequest, ModelUsageSnapshot,
};
use serde_json::{Value, json};

use crate::support::{post_messages, start_servers, usage_for};

#[tokio::test]
async fn bridge_translates_anthropic_thinking_controls_without_changing_defaults() {
    let servers = start_servers().await;
    for (model, thinking, output_config, expected_key, expected_value) in [
        (
            "anthropic/nan/qwen3.6",
            json!({"type":"disabled"}),
            Value::Null,
            "reasoning_effort",
            json!("none"),
        ),
        (
            "anthropic/nan/qwen3.6",
            json!({"type":"enabled","budget_tokens":1024}),
            Value::Null,
            "reasoning_effort",
            json!("high"),
        ),
        (
            "anthropic/nan/glm5.3",
            json!({"type":"adaptive"}),
            json!({"effort":"high"}),
            "reasoning_effort",
            json!("high"),
        ),
        (
            "anthropic/nan/qwen3.6",
            json!({"type":"adaptive"}),
            json!({"effort":"high"}),
            "reasoning_effort",
            json!("high"),
        ),
    ] {
        let mut request = json!({
            "model": model, "max_tokens": 2048,
            "messages": [{"role":"user","content":"think"}],
            "thinking": thinking
        });
        if !output_config.is_null() {
            request["output_config"] = output_config;
        }
        let response = post_messages(&servers, "/v1/messages", &request).await;
        assert_eq!(response.status(), StatusCode::OK);
        let response: Value = response.json().await.expect("response JSON");
        assert_eq!(response["content"][0]["type"], "thinking");
        let requests = servers.state.requests.lock().expect("request lock");
        assert_eq!(
            requests.last().expect("upstream request")[expected_key],
            expected_value
        );
    }

    let response = post_messages(
        &servers,
        "/v1/messages",
        &json!({
            "model":"anthropic/nan/qwen3.6", "max_tokens":128,
            "messages":[{"role":"user","content":"default"}]
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    {
        let requests = servers.state.requests.lock().expect("request lock");
        let default_request = requests.last().expect("default upstream request");
        assert!(default_request.get("chat_template_kwargs").is_none());
        assert!(default_request.get("reasoning_effort").is_none());
    }
    assert_eq!(
        servers.bridge.usage(),
        usage_for([
            (
                "qwen3.6",
                ModelUsageSnapshot {
                    responses_with_usage: 4,
                    input_tokens: 20,
                    output_tokens: 16,
                    reasoning_tokens: 8,
                    ..ModelUsageSnapshot::default()
                },
            ),
            (
                "glm5.3",
                ModelUsageSnapshot {
                    responses_with_usage: 1,
                    input_tokens: 5,
                    output_tokens: 4,
                    reasoning_tokens: 2,
                    ..ModelUsageSnapshot::default()
                },
            ),
        ])
    );
    servers.shutdown().await;
}

#[tokio::test]
async fn bridge_adjusts_disabled_always_on_thinking() {
    let mut servers = start_servers().await;
    let mut diagnostics = servers.bridge.take_diagnostics();
    let response = post_messages(
        &servers,
        "/v1/messages",
        &json!({
            "model":"anthropic/nan/deepseek-v4-flash", "max_tokens":128,
            "thinking":{"type":"disabled"},
            "messages":[{"role":"user","content":"hello"}]
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let diagnostic = diagnostics.recv().await.expect("adjustment diagnostic");
    assert_eq!(diagnostic.reason, BridgeDiagnosticReason::ReasoningAdjusted);
    assert_eq!(diagnostic.model_id.as_deref(), Some("deepseek-v4-flash"));
    assert_eq!(
        diagnostic.requested_reasoning,
        Some(BridgeReasoningRequest::None)
    );
    assert_eq!(diagnostic.model_policy, Some(BridgeModelPolicy::AlwaysOn));
    {
        let requests = servers.state.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].get("reasoning_effort").is_none());
        assert!(requests[0].get("chat_template_kwargs").is_none());
    }
    servers.shutdown().await;
}

#[tokio::test]
async fn bridge_reports_incompatible_thinking_with_typed_policy() {
    let mut servers = start_servers().await;
    let mut diagnostics = servers.bridge.take_diagnostics();
    let response = post_messages(
        &servers,
        "/v1/messages",
        &json!({
            "model":"anthropic/nan/glm5.3-flash", "max_tokens":128,
            "thinking":{"type":"disabled"},
            "messages":[{"role":"user","content":"hello"}]
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let diagnostic = diagnostics.recv().await.expect("mismatch diagnostic");
    assert_eq!(
        diagnostic.reason,
        BridgeDiagnosticReason::ReasoningPolicyMismatch
    );
    assert_eq!(diagnostic.model_id.as_deref(), Some("glm5.3-flash"));
    assert_eq!(
        diagnostic.requested_reasoning,
        Some(BridgeReasoningRequest::None)
    );
    assert_eq!(diagnostic.model_policy, Some(BridgeModelPolicy::Effort));
    assert!(servers.state.requests.lock().unwrap().is_empty());
    servers.shutdown().await;
}

#[tokio::test]
async fn bridge_preserves_graded_effort_off_and_automatic_defaults() {
    let servers = start_servers().await;
    for model in ["qwen3.6", "gemma4", "glm5.3-flash"] {
        for (thinking, output, expected) in [
            (Value::Null, Value::Null, None),
            (
                json!({"type":"adaptive"}),
                json!({"effort":"low"}),
                Some("low"),
            ),
            (
                json!({"type":"adaptive"}),
                json!({"effort":"medium"}),
                Some("medium"),
            ),
            (
                json!({"type":"adaptive"}),
                json!({"effort":"high"}),
                Some("high"),
            ),
            (
                json!({"type":"adaptive"}),
                json!({"effort":"max"}),
                Some("max"),
            ),
        ] {
            let mut request = json!({
                "model": format!("anthropic/nan/{model}"), "max_tokens": 2048,
                "messages": [{"role":"user","content":"think"}]
            });
            if !thinking.is_null() {
                request["thinking"] = thinking;
            }
            if !output.is_null() {
                request["output_config"] = output;
            }
            let response = post_messages(&servers, "/v1/messages", &request).await;
            assert_eq!(response.status(), StatusCode::OK, "{model}: {expected:?}");
            let requests = servers.state.requests.lock().unwrap();
            let body = requests.last().unwrap();
            assert_eq!(
                body.get("reasoning_effort").and_then(Value::as_str),
                expected
            );
            assert!(body.get("chat_template_kwargs").is_none());
        }
    }
    servers.shutdown().await;
}

#[tokio::test]
async fn bridge_forwards_unsupported_glm5_4_medium_effort_as_high() {
    // NaN runs GLM 5.4 medium as high; Claude Code's /effort medium must not fail.
    let servers = start_servers().await;
    for (effort, expected) in [("low", "low"), ("medium", "high"), ("max", "max")] {
        let request = json!({
            "model": "anthropic/nan/glm5.4", "max_tokens": 2048,
            "thinking": {"type": "adaptive"}, "output_config": {"effort": effort},
            "messages": [{"role": "user", "content": "think"}]
        });
        let response = post_messages(&servers, "/v1/messages", &request).await;
        assert_eq!(response.status(), StatusCode::OK, "{effort}");
        let requests = servers.state.requests.lock().unwrap();
        let body = requests.last().unwrap();
        assert_eq!(body["model"], "glm5.4");
        assert_eq!(body["reasoning_effort"], expected, "{effort}");
    }
    servers.shutdown().await;
}
