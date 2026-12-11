//! Claude Code reaches NaN's Responses-only GPT models through the Anthropic
//! bridge: requests go to `/v1/responses`, answers come back as Messages.

use crate::support::SESSION_TOKEN;
use axum::http::StatusCode;
use nan_harness_bridge::{BridgeConfig, ClaudeModelCatalog, ModelUsageSnapshot, RunningBridge};
use nan_harness_core::SecretValue;
use nan_harness_test_support::scripted_provider::{
    ChatToolsRule, ProviderScenario, ResponsesFunctionCall, ResponsesHttpError, ResponsesTurn,
    ScriptedProvider,
};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::net::TcpListener;

const GPT: &str = "gpt-6.1-terra";
const GPT_GATEWAY_ID: &str = "anthropic/nan/gpt-6.1-terra";
const FINAL_MARKER: &str = "GPT_ANTHROPIC_FINAL";

struct Servers {
    bridge: RunningBridge,
    provider: ScriptedProvider,
}

impl Servers {
    async fn start(turns: impl IntoIterator<Item = ResponsesTurn>) -> Self {
        let provider = ScriptedProvider::start(
            ProviderScenario::responses(turns, FINAL_MARKER)
                .with_responses_only_model(GPT, ChatToolsRule::RefusedUnlessReasoningEffortNone),
        )
        .await
        .expect("scripted provider should start");
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bridge should bind");
        let bridge = nan_harness_bridge::spawn(
            listener,
            BridgeConfig {
                launch_id: "anthropic_gpt_test".to_owned(),
                provider_base_url: provider.base_url().to_owned(),
                models: ClaudeModelCatalog::from_provider_ids(
                    ["qwen3.6".to_owned(), GPT.to_owned()],
                    GPT,
                )
                .expect("model catalog should build"),
                provider_api_key: Arc::new(SecretValue::new("nan-test-key").expect("key")),
                session_token: Arc::new(SecretValue::new(SESSION_TOKEN).expect("token")),
                web_search_enabled: false,
                search_config: None,
                auto_mode_traces: false,
                session_max_tokens: None,
            },
        )
        .expect("bridge should start");
        Self { bridge, provider }
    }

    async fn post(&self, body: &Value) -> reqwest::Response {
        reqwest::Client::new()
            .post(format!("{}/v1/messages", self.bridge.base_url()))
            .bearer_auth(SESSION_TOKEN)
            .json(body)
            .send()
            .await
            .expect("message request should complete")
    }

    async fn shutdown(mut self) {
        self.bridge.shutdown();
        self.bridge.wait().await.expect("bridge should stop");
    }
}

fn read_file_tool() -> Value {
    json!({
        "name": "read_file",
        "description": "Read a file",
        "input_schema": {"type": "object", "properties": {"path": {"type": "string"}}}
    })
}

#[tokio::test]
async fn gpt_tool_round_trip_streams_through_responses() {
    let servers = Servers::start([ResponsesTurn::FunctionCalls(vec![
        ResponsesFunctionCall::new("read_file", json!({"path": "README.md"})),
    ])])
    .await;
    let mut request = json!({
        "model": GPT_GATEWAY_ID,
        "max_tokens": 1_024,
        "stream": true,
        "thinking": {"type": "adaptive"},
        "output_config": {"effort": "high"},
        "tools": [read_file_tool()],
        "messages": [{"role": "user", "content": "Read the README."}]
    });

    let first = servers.post(&request).await;
    assert_eq!(first.status(), StatusCode::OK);
    let first = first.text().await.expect("first stream");
    assert!(first.contains(r#""type":"tool_use""#), "{first}");
    assert!(
        first.contains(r#""id":"call_nan_harness_responses_0_0""#),
        "{first}"
    );
    assert!(first.contains(r#""name":"read_file""#), "{first}");
    assert!(first.contains(r#"\"path\":\"README.md\""#), "{first}");
    assert!(first.contains(r#""stop_reason":"tool_use""#), "{first}");

    request["messages"] = json!([
        {"role": "user", "content": "Read the README."},
        {"role": "assistant", "content": [{
            "type": "tool_use", "id": "call_nan_harness_responses_0_0",
            "name": "read_file", "input": {"path": "README.md"}
        }]},
        {"role": "user", "content": [{
            "type": "tool_result", "tool_use_id": "call_nan_harness_responses_0_0",
            "content": "# nan-harness"
        }]}
    ]);
    let second = servers.post(&request).await;
    assert_eq!(second.status(), StatusCode::OK);
    let second = second.text().await.expect("second stream");
    assert!(second.contains(FINAL_MARKER), "{second}");
    assert!(second.contains(r#""stop_reason":"end_turn""#), "{second}");

    assert!(servers.provider.chat_requests().is_empty());
    let upstream = servers.provider.responses_requests();
    assert_eq!(upstream.len(), 2);
    assert_eq!(upstream[0]["model"], GPT);
    assert_eq!(upstream[0]["stream"], true);
    assert_eq!(upstream[0]["store"], false);
    assert_eq!(upstream[0]["reasoning"]["effort"], "high");
    assert_eq!(upstream[0]["tools"][0]["type"], "function");
    assert_eq!(upstream[0]["tools"][0]["name"], "read_file");
    let input = upstream[1]["input"].as_array().expect("input items");
    assert!(input.iter().any(|item| item["type"] == "function_call"
        && item["call_id"] == "call_nan_harness_responses_0_0"
        && item["name"] == "read_file"));
    assert!(input.iter().any(|item| {
        item["type"] == "function_call_output"
            && item["call_id"] == "call_nan_harness_responses_0_0"
            && item["output"]
                .as_str()
                .is_some_and(|output| output.contains("# nan-harness"))
    }));
    assert!(servers.provider.completed());
    assert_eq!(
        servers.bridge.usage().models[GPT],
        ModelUsageSnapshot {
            responses_with_usage: 2,
            input_tokens: 40,
            output_tokens: 20,
            reasoning_tokens: 4,
            ..ModelUsageSnapshot::default()
        }
    );
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_non_streaming_message_reads_responses_json() {
    let servers = Servers::start([ResponsesTurn::text("plain GPT answer")]).await;
    let response = servers
        .post(&json!({
            "model": GPT_GATEWAY_ID,
            "max_tokens": 1_024,
            "messages": [{"role": "user", "content": "hello"}]
        }))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    let response: Value = response.json().await.expect("Messages JSON");
    assert_eq!(response["type"], "message");
    assert_eq!(response["content"][0]["text"], "plain GPT answer");
    assert_eq!(response["usage"]["output_tokens"], 10);
    let upstream = servers.provider.responses_requests();
    assert_eq!(upstream.len(), 1);
    assert_eq!(upstream[0]["max_output_tokens"], 1_024);
    assert!(
        upstream[0]
            .get("stream")
            .is_none_or(|stream| stream == false)
    );
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_provider_error_keeps_the_anthropic_error_shape() {
    let servers = Servers::start([ResponsesTurn::HttpError(ResponsesHttpError {
        status: 400,
        error_type: "invalid_request_error".to_owned(),
        message: "synthetic Responses refusal".to_owned(),
        param: None,
        code: "400".to_owned(),
    })])
    .await;
    let response = servers
        .post(&json!({
            "model": GPT_GATEWAY_ID,
            "max_tokens": 1_024,
            "stream": true,
            "messages": [{"role": "user", "content": "hello"}]
        }))
        .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body: Value = response.json().await.expect("error JSON");
    assert_eq!(body["type"], "error");
    assert_eq!(body["error"]["type"], "api_error");
    assert!(
        body["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("synthetic Responses refusal")),
        "{body}"
    );
    assert_eq!(servers.provider.responses_requests().len(), 1);
    servers.shutdown().await;
}

#[tokio::test]
async fn chat_models_keep_using_chat_completions() {
    let servers = Servers::start([]).await;
    let response = servers
        .post(&json!({
            "model": "anthropic/nan/qwen3.6",
            "max_tokens": 1_024,
            "stream": true,
            "tools": [read_file_tool()],
            "messages": [{"role": "user", "content": "hello"}]
        }))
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
        .post(&json!({
            "model": GPT_GATEWAY_ID,
            "max_tokens": 1_024,
            "stream": true,
            "messages": [{"role": "user", "content": "hello"}]
        }))
        .await;

    // The Anthropic error mapping is unchanged; the diagnostic keeps NaN's status.
    assert!(response.status().is_client_error());
    let diagnostic = diagnostics.recv().await.expect("quota diagnostic");
    assert_eq!(
        diagnostic.reason,
        nan_harness_bridge::BridgeDiagnosticReason::UpstreamStatus
    );
    assert_eq!(
        diagnostic.endpoint,
        nan_harness_bridge::BridgeEndpoint::Messages
    );
    assert_eq!(diagnostic.http_status, Some(402));
    assert_eq!(diagnostic.model_id.as_deref(), Some(GPT));
    assert!(diagnostics.try_recv().is_err());
    servers.shutdown().await;
}
