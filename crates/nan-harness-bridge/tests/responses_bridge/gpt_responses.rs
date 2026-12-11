//! Codex reaches NaN's Responses-only GPT models through the Responses bridge,
//! which keeps Chat Completions as its pivot and sends them to `/v1/responses`.

use axum::http::StatusCode;
use nan_harness_bridge::{CodexModelCatalog, ResponsesBridgeConfig, RunningBridge};
use nan_harness_core::SecretValue;
use nan_harness_test_support::scripted_provider::{
    ChatToolsRule, ProviderScenario, ResponsesFunctionCall, ResponsesHttpError, ResponsesTurn,
    ScriptedProvider,
};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::net::TcpListener;

const GPT: &str = "gpt-6.1-sol";
const GPT_TERRA: &str = "gpt-6.1-terra";
const FINAL_MARKER: &str = "GPT_CODEX_FINAL";
const SESSION_TOKEN: &str = "local-session-token";

struct Servers {
    bridge: RunningBridge,
    provider: ScriptedProvider,
}

impl Servers {
    async fn start(turns: impl IntoIterator<Item = ResponsesTurn>) -> Self {
        let provider = ScriptedProvider::start(
            ProviderScenario::responses(turns, FINAL_MARKER)
                .with_responses_only_model(GPT, ChatToolsRule::Refused),
        )
        .await
        .expect("scripted provider should start");
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bridge should bind");
        let bridge = nan_harness_bridge::spawn_responses(
            listener,
            ResponsesBridgeConfig {
                launch_id: "responses_gpt_test".to_owned(),
                provider_base_url: provider.base_url().to_owned(),
                models: CodexModelCatalog::from_provider_ids(
                    ["qwen3.6".to_owned(), GPT.to_owned(), GPT_TERRA.to_owned()],
                    GPT,
                )
                .expect("model catalog should build"),
                provider_api_key: Arc::new(SecretValue::new("provider-key").expect("key")),
                session_token: Arc::new(SecretValue::new(SESSION_TOKEN).expect("token")),
                web_search_enabled: false,
                search_config: None,
                session_max_tokens: None,
            },
        )
        .expect("bridge should start");
        Self { bridge, provider }
    }

    async fn post(&self, body: &Value) -> reqwest::Response {
        reqwest::Client::new()
            .post(format!("{}/v1/responses", self.bridge.base_url()))
            .bearer_auth(SESSION_TOKEN)
            .json(body)
            .send()
            .await
            .expect("responses request should complete")
    }

    async fn shutdown(mut self) {
        self.bridge.shutdown();
        self.bridge.wait().await.expect("bridge should stop");
    }
}

fn codex_request(model: &str, input: &Value) -> Value {
    json!({
        "model": model,
        "instructions": "Use tools when needed.",
        "input": input,
        "tools": [{
            "type": "function",
            "name": "read_file",
            "description": "Read a file",
            "strict": false,
            "parameters": {"type": "object", "properties": {"path": {"type": "string"}}}
        }],
        "tool_choice": "auto",
        "parallel_tool_calls": true,
        "reasoning": {"effort": "low"},
        "store": false,
        "stream": true,
        "include": []
    })
}

fn user_message(text: &str) -> Value {
    json!({
        "type": "message",
        "role": "user",
        "content": [{"type": "input_text", "text": text}]
    })
}

#[tokio::test]
async fn gpt_tool_round_trip_streams_through_responses() {
    let servers = Servers::start([ResponsesTurn::FunctionCalls(vec![
        ResponsesFunctionCall::new("read_file", json!({"path": "Cargo.toml"})),
    ])])
    .await;

    let first = servers
        .post(&codex_request(
            GPT,
            &json!([user_message("Read Cargo.toml.")]),
        ))
        .await;
    assert_eq!(first.status(), StatusCode::OK);
    let first = first.text().await.expect("first stream");
    assert!(first.contains(r#""type":"function_call""#), "{first}");
    assert!(
        first.contains(r#""call_id":"call_nan_harness_responses_0_0""#),
        "{first}"
    );
    assert!(first.contains(r#""name":"read_file""#), "{first}");
    assert!(first.contains("response.completed"), "{first}");

    let second = servers
        .post(&codex_request(
            GPT,
            &json!([
                user_message("Read Cargo.toml."),
                {
                    "type": "function_call",
                    "call_id": "call_nan_harness_responses_0_0",
                    "name": "read_file",
                    "arguments": "{\"path\":\"Cargo.toml\"}"
                },
                {
                    "type": "function_call_output",
                    "call_id": "call_nan_harness_responses_0_0",
                    "output": "[workspace]"
                }
            ]),
        ))
        .await;
    assert_eq!(second.status(), StatusCode::OK);
    let second = second.text().await.expect("second stream");
    assert!(second.contains(FINAL_MARKER), "{second}");
    assert!(second.contains("response.completed"), "{second}");

    assert!(servers.provider.chat_requests().is_empty());
    let upstream = servers.provider.responses_requests();
    assert_eq!(upstream.len(), 2);
    assert_eq!(upstream[0]["model"], GPT);
    assert_eq!(upstream[0]["reasoning"]["effort"], "low");
    assert_eq!(upstream[0]["tools"][0]["name"], "read_file");
    let input = upstream[1]["input"].as_array().expect("input items");
    assert!(
        input
            .iter()
            .any(|item| item["type"] == "function_call_output"
                && item["call_id"] == "call_nan_harness_responses_0_0"
                && item["output"] == "[workspace]")
    );
    assert!(servers.provider.completed());
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_provider_error_keeps_the_responses_error_shape() {
    let servers = Servers::start([ResponsesTurn::HttpError(ResponsesHttpError {
        status: 400,
        error_type: "invalid_request_error".to_owned(),
        message: "synthetic Responses refusal".to_owned(),
        param: None,
        code: "400".to_owned(),
    })])
    .await;

    let response = servers
        .post(&codex_request(GPT, &json!([user_message("hello")])))
        .await;

    // Codex receives provider failures as a `response.failed` stream event.
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("failure stream");
    assert!(body.contains("event: response.failed"), "{body}");
    assert!(body.contains("synthetic Responses refusal"), "{body}");
    assert_eq!(servers.provider.responses_requests().len(), 1);
    servers.shutdown().await;
}

#[tokio::test]
async fn chat_models_keep_using_chat_completions() {
    let servers = Servers::start([]).await;

    let response = servers
        .post(&codex_request("qwen3.6", &json!([user_message("hello")])))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    let _ = response.text().await.expect("stream");
    assert!(servers.provider.responses_requests().is_empty());
    let chat = servers.provider.chat_requests();
    assert_eq!(chat.len(), 1);
    assert_eq!(chat[0]["model"], "qwen3.6");
    assert_eq!(chat[0]["tools"][0]["function"]["name"], "read_file");
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_quota_error_names_the_provider_model() {
    let mut servers = Servers::start([ResponsesTurn::HttpError(ResponsesHttpError {
        status: 402,
        error_type: "insufficient_quota".to_owned(),
        message: "synthetic quota exhausted".to_owned(),
        param: None,
        code: "402".to_owned(),
    })])
    .await;
    let mut diagnostics = servers.bridge.take_diagnostics();

    let response = servers
        .post(&codex_request(GPT_TERRA, &json!([user_message("hello")])))
        .await;
    let body = response.text().await.expect("failure stream");

    assert!(body.contains("event: response.failed"), "{body}");
    let diagnostic = diagnostics.recv().await.expect("quota diagnostic");
    assert_eq!(
        diagnostic.reason,
        nan_harness_bridge::BridgeDiagnosticReason::UpstreamStatus
    );
    assert_eq!(
        diagnostic.endpoint,
        nan_harness_bridge::BridgeEndpoint::Responses
    );
    assert_eq!(diagnostic.http_status, Some(402));
    assert_eq!(diagnostic.model_id.as_deref(), Some(GPT_TERRA));
    assert!(diagnostics.try_recv().is_err());
    servers.shutdown().await;
}
