//! Chat Completions harnesses reach NaN's Responses-only GPT models through the
//! loopback gateway, which translates them to `/v1/responses` and back.

use axum::Router;
use axum::http::{StatusCode, header};
use axum::routing::post;
use nan_harness_bridge::{
    ChatCompletionsBridgeConfig, ModelUsageSnapshot, RunningBridge, spawn_chat_completions,
};
use nan_harness_core::SecretValue;
use nan_harness_test_support::scripted_provider::{
    ChatToolsRule, ProviderScenario, ResponsesFunctionCall, ResponsesHttpError, ResponsesTurn,
    ScriptedProvider,
};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const GPT: &str = "gpt-6.1-terra";
const FINAL_MARKER: &str = "GPT_CHAT_FINAL";
const CALL_ID: &str = "call_nan_harness_responses_0_0";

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
        let bridge = spawn_chat_completions(
            listener,
            ChatCompletionsBridgeConfig {
                launch_id: "chat_gpt_test".to_owned(),
                provider_base_url: provider.base_url().to_owned(),
                model_id: GPT.to_owned(),
                provider_api_key: Arc::new(SecretValue::new("provider-secret").expect("key")),
                session_token: Arc::new(SecretValue::new("local-session-token").expect("token")),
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
            .post(format!("{}/v1/chat/completions", self.bridge.base_url()))
            .bearer_auth("local-session-token")
            .json(body)
            .send()
            .await
            .expect("chat request should complete")
    }

    async fn shutdown(mut self) {
        self.bridge.shutdown();
        self.bridge.wait().await.expect("bridge should stop");
    }
}

fn chat_request(model: &str, stream: bool, messages: &Value) -> Value {
    json!({
        "model": model,
        "stream": stream,
        "reasoning_effort": "low",
        "top_p": 0.9,
        "messages": messages,
        "tools": [{"type": "function", "function": {
            "name": "read_file",
            "description": "Read a file",
            "parameters": {"type": "object", "properties": {"path": {"type": "string"}}}
        }}]
    })
}

/// Parses the `data:` frames of a Chat SSE body, keeping `[DONE]` as a string.
fn sse_frames(body: &str) -> Vec<Value> {
    body.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap_or_else(|_| Value::from(data)))
        .collect()
}

#[tokio::test]
async fn gpt_tool_round_trip_streams_chat_chunks() {
    let servers = Servers::start([ResponsesTurn::FunctionCalls(vec![
        ResponsesFunctionCall::new("read_file", json!({"path": "lib.rs"})),
    ])])
    .await;
    let user = json!({"role": "user", "content": "Read lib.rs."});

    let first = servers.post(&chat_request(GPT, true, &json!([user]))).await;
    assert_eq!(first.status(), StatusCode::OK);
    let frames = sse_frames(&first.text().await.expect("first stream"));
    let call = frames
        .iter()
        .find_map(|frame| frame.pointer("/choices/0/delta/tool_calls/0/id"))
        .expect("a tool call chunk");
    assert_eq!(call, CALL_ID);
    assert!(
        frames
            .iter()
            .any(|frame| frame["choices"][0]["finish_reason"] == "tool_calls")
    );
    assert!(
        frames
            .iter()
            .any(|frame| frame["usage"]["prompt_tokens"] == 20)
    );
    assert_eq!(frames.last(), Some(&Value::from("[DONE]")));

    let second = servers
        .post(&chat_request(
            GPT,
            true,
            &json!([
                user,
                {"role": "assistant", "content": null, "tool_calls": [{
                    "id": CALL_ID, "type": "function",
                    "function": {"name": "read_file", "arguments": "{\"path\":\"lib.rs\"}"}
                }]},
                {"role": "tool", "tool_call_id": CALL_ID, "content": "pub fn lib() {}"}
            ]),
        ))
        .await;
    assert_eq!(second.status(), StatusCode::OK);
    let frames = sse_frames(&second.text().await.expect("second stream"));
    let text = frames
        .iter()
        .filter_map(|frame| frame.pointer("/choices/0/delta/content")?.as_str())
        .collect::<String>();
    assert_eq!(text, FINAL_MARKER);
    assert_eq!(frames.last(), Some(&Value::from("[DONE]")));

    assert!(servers.provider.chat_requests().is_empty());
    let upstream = servers.provider.responses_requests();
    assert_eq!(upstream.len(), 2);
    assert_eq!(upstream[0]["model"], GPT);
    assert_eq!(upstream[0]["reasoning"]["effort"], "low");
    assert!(upstream[0].get("top_p").is_none());
    assert!(upstream[0].get("stream_options").is_none());
    assert_eq!(upstream[0]["tools"][0]["name"], "read_file");
    let input = upstream[1]["input"].as_array().expect("input items");
    assert!(
        input
            .iter()
            .any(|item| item["type"] == "function_call_output"
                && item["call_id"] == CALL_ID
                && item["output"] == "pub fn lib() {}")
    );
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
async fn gpt_non_streaming_request_returns_a_chat_completion() {
    let servers = Servers::start([ResponsesTurn::FunctionCalls(vec![
        ResponsesFunctionCall::new("read_file", json!({"path": "lib.rs"})),
    ])])
    .await;

    let response = servers
        .post(&chat_request(
            GPT,
            false,
            &json!([{"role": "user", "content": "Read lib.rs."}]),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json().await.expect("chat completion JSON");
    assert_eq!(body["object"], "chat.completion");
    assert_eq!(body["choices"][0]["finish_reason"], "tool_calls");
    let call = &body["choices"][0]["message"]["tool_calls"][0];
    assert_eq!(call["id"], CALL_ID);
    assert_eq!(call["function"]["name"], "read_file");
    assert_eq!(call["function"]["arguments"], r#"{"path":"lib.rs"}"#);
    assert_eq!(body["usage"]["completion_tokens"], 10);
    let upstream = servers.provider.responses_requests();
    assert_eq!(upstream.len(), 1);
    assert_eq!(upstream[0]["stream"], false);
    assert_eq!(servers.bridge.usage().models[GPT].responses_with_usage, 1);
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_failed_response_streams_the_chat_error_chunk() {
    let servers = Servers::start([ResponsesTurn::Failed {
        code: "invalid_prompt".to_owned(),
        message: "synthetic Responses failure".to_owned(),
    }])
    .await;

    let response = servers
        .post(&chat_request(
            GPT,
            true,
            &json!([{"role": "user", "content": "hello"}]),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    let frames = sse_frames(&response.text().await.expect("failure stream"));
    let error = frames
        .iter()
        .find_map(|frame| frame.get("error"))
        .expect("a Chat error chunk");
    assert_eq!(error["message"], "synthetic Responses failure");
    assert_eq!(error["code"], "invalid_prompt");
    assert!(!frames.contains(&Value::from("[DONE]")));
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_http_error_passes_through_the_nan_envelope() {
    let servers = Servers::start([ResponsesTurn::HttpError(ResponsesHttpError {
        status: 400,
        error_type: "invalid_request_error".to_owned(),
        message: "synthetic Responses refusal".to_owned(),
        param: Some("input".to_owned()),
        code: "400".to_owned(),
    })])
    .await;

    let response = servers
        .post(&chat_request(
            GPT,
            false,
            &json!([{"role": "user", "content": "hello"}]),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body: Value = response.json().await.expect("error JSON");
    assert_eq!(body["error"]["message"], "synthetic Responses refusal");
    assert_eq!(body["error"]["param"], "input");
    servers.shutdown().await;
}

#[tokio::test]
async fn chat_models_keep_their_byte_pass_through() {
    let servers = Servers::start([]).await;
    let request = chat_request(
        "qwen3.6",
        false,
        &json!([{"role": "user", "content": "hello"}]),
    );

    let response = servers.post(&request).await;

    assert_eq!(response.status(), StatusCode::OK);
    let _ = response.text().await.expect("body");
    assert!(servers.provider.responses_requests().is_empty());
    assert_eq!(servers.provider.chat_requests(), vec![request]);
    servers.shutdown().await;
}

#[tokio::test]
async fn gpt_quota_error_is_reported_like_the_other_bridges() {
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
        .post(&chat_request(
            GPT,
            true,
            &json!([{"role": "user", "content": "hello"}]),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::PAYMENT_REQUIRED);
    let body: Value = response.json().await.expect("error JSON");
    assert_eq!(body["error"]["message"], "synthetic quota exhausted");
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
    assert_eq!(servers.provider.responses_requests().len(), 1);
    servers.shutdown().await;
}

/// Serves one fixed `/v1/responses` SSE body, for streams the scripted provider
/// cannot produce, and returns the gateway in front of it.
async fn gateway_with_responses_stream(body: &'static str) -> (RunningBridge, JoinHandle<()>) {
    let upstream = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("upstream should bind");
    let address = upstream.local_addr().expect("upstream address");
    let app = Router::new().route(
        "/v1/responses",
        post(move || async move { ([(header::CONTENT_TYPE, "text/event-stream")], body) }),
    );
    let task = tokio::spawn(async move {
        axum::serve(upstream, app)
            .await
            .expect("upstream should serve");
    });
    let bridge = spawn_chat_completions(
        TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bridge should bind"),
        ChatCompletionsBridgeConfig {
            launch_id: "chat_gpt_invalid_stream_test".to_owned(),
            provider_base_url: format!("http://{address}/v1"),
            model_id: GPT.to_owned(),
            provider_api_key: Arc::new(SecretValue::new("provider-secret").expect("key")),
            session_token: Arc::new(SecretValue::new("local-session-token").expect("token")),
            web_search_enabled: false,
            search_config: None,
            session_max_tokens: None,
        },
    )
    .expect("bridge should start");
    (bridge, task)
}

async fn assert_invalid_stream_ends_with_chat_error(upstream_body: &'static str, detail: &str) {
    let (mut bridge, upstream) = gateway_with_responses_stream(upstream_body).await;
    let mut diagnostics = bridge.take_diagnostics();

    let response = reqwest::Client::new()
        .post(format!("{}/v1/chat/completions", bridge.base_url()))
        .bearer_auth("local-session-token")
        .json(&chat_request(
            GPT,
            true,
            &json!([{"role": "user", "content": "hello"}]),
        ))
        .send()
        .await
        .expect("chat request should complete");

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("the body should end cleanly");
    let frames = sse_frames(&body);
    let error = frames
        .last()
        .and_then(|frame| frame.get("error"))
        .expect("the stream should end with a Chat error chunk");
    assert_eq!(error["type"], "api_error");
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains(detail)),
        "{body}"
    );
    assert!(!frames.contains(&Value::from("[DONE]")));
    let diagnostic = diagnostics.recv().await.expect("stream diagnostic");
    assert_eq!(
        diagnostic.reason,
        nan_harness_bridge::BridgeDiagnosticReason::InvalidUpstreamResponse
    );
    assert_eq!(error["code"], diagnostic.code);
    bridge.shutdown();
    bridge.wait().await.expect("bridge should stop");
    upstream.abort();
}

#[tokio::test]
async fn gpt_truncated_stream_ends_with_a_chat_error_chunk() {
    assert_invalid_stream_ends_with_chat_error(
        concat!(
            r#"data: {"type":"response.created","sequence_number":0,"model":"gpt-6.1-terra","response":{"id":"resp_cut","created_at":1,"model":"gpt-6.1-terra","status":"in_progress","output":[]}}"#,
            "\n\n",
            r#"data: {"type":"response.output_text.delta","sequence_number":1,"item_id":"msg_cut","output_index":0,"content_index":0,"delta":"partial"}"#,
            "\n\n",
        ),
        "ended before the response completed",
    )
    .await;
}

#[tokio::test]
async fn gpt_malformed_stream_ends_with_a_chat_error_chunk() {
    assert_invalid_stream_ends_with_chat_error("data: {not json\n\n", "invalid streaming JSON")
        .await;
}
