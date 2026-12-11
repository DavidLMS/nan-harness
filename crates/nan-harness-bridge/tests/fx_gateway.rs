use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use nan_harness_bridge::{
    FxGatewayConfig, FxModelCatalog, ModelUsageSnapshot, ProviderUsageSnapshot, RunningBridge,
};
use nan_harness_core::SecretValue;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

#[derive(Clone, Default)]
struct FakeNanState {
    requests: Arc<Mutex<Vec<Value>>>,
    search_requests: Arc<Mutex<Vec<Value>>>,
}

struct TestServers {
    bridge: RunningBridge,
    upstream_task: tokio::task::JoinHandle<()>,
    state: FakeNanState,
}

#[tokio::test]
async fn fx_adjusts_disabled_always_on_reasoning() {
    let mut servers = start_servers().await.expect("test servers should start");
    let mut diagnostics = servers.bridge.take_diagnostics();
    let response = reqwest::Client::new()
        .post(format!(
            "{}/v3/ai/language-model",
            servers.bridge.base_url()
        ))
        .bearer_auth("local-session-token")
        .header("ai-language-model-id", "qwen3.8-flash")
        .json(&json!({"prompt":[{"role":"user","content":"hello"}], "reasoning":"none"}))
        .send()
        .await
        .expect("chat request");
    assert_eq!(response.status(), StatusCode::OK);
    let _ = response.text().await.expect("response stream");
    let diagnostic = diagnostics.recv().await.expect("adjustment diagnostic");
    assert_eq!(
        diagnostic.reason,
        nan_harness_bridge::BridgeDiagnosticReason::ReasoningAdjusted
    );
    assert_eq!(diagnostic.model_id.as_deref(), Some("qwen3.8-flash"));
    {
        let requests = servers.state.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].get("reasoning_effort").is_none());
        assert!(requests[0].get("chat_template_kwargs").is_none());
    }
    servers.shutdown().await;
}

#[tokio::test]
async fn fx_reports_incompatible_reasoning_with_typed_policy() {
    let mut servers = start_servers().await.expect("test servers");
    let mut diagnostics = servers.bridge.take_diagnostics();
    let response = reqwest::Client::new()
        .post(format!(
            "{}/v3/ai/language-model",
            servers.bridge.base_url()
        ))
        .bearer_auth("local-session-token")
        .header("ai-language-model-id", "glm5.3-flash")
        .json(&json!({"prompt":[{"role":"user","content":"hello"}], "reasoning":"none"}))
        .send()
        .await
        .expect("chat request");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let diagnostic = diagnostics.recv().await.expect("mismatch diagnostic");
    assert_eq!(
        diagnostic.reason,
        nan_harness_bridge::BridgeDiagnosticReason::ReasoningPolicyMismatch
    );
    assert_eq!(diagnostic.model_id.as_deref(), Some("glm5.3-flash"));
    assert_eq!(
        diagnostic.requested_reasoning,
        Some(nan_harness_bridge::BridgeReasoningRequest::None)
    );
    assert_eq!(
        diagnostic.model_policy,
        Some(nan_harness_bridge::BridgeModelPolicy::Effort)
    );
    assert!(servers.state.requests.lock().unwrap().is_empty());
    servers.shutdown().await;
}

#[tokio::test]
async fn fx_gateway_translates_catalog_reasoning_tools_and_streaming() {
    let servers = start_servers().await.expect("test servers should start");
    let client = reqwest::Client::new();
    let models = client
        .get(format!(
            "{}/coding-agent/v1/models",
            servers.bridge.base_url()
        ))
        .bearer_auth("local-session-token")
        .send()
        .await
        .expect("catalog request should complete");
    assert_eq!(models.status(), StatusCode::OK);
    let models: Value = models.json().await.expect("catalog should be JSON");
    assert_eq!(models["data"][0]["id"], "qwen3.6");
    assert_eq!(
        models["data"][0]["reasoning_options"][0]["values"],
        json!(["none", "low", "medium", "high", "xhigh"])
    );

    let response = client
        .post(format!(
            "{}/v3/ai/language-model",
            servers.bridge.base_url()
        ))
        .bearer_auth("local-session-token")
        .header("ai-language-model-id", "qwen3.6")
        .json(&json!({
            "prompt": [
                {"role":"system","content":"You are an agent."},
                {"role":"user","content":[{"type":"text","text":"Inspect this."}]}
            ],
            "tools": [{
                "type":"function",
                "name":"read_file",
                "description":"Read a file",
                "inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}
            }],
            "toolChoice":{"type":"auto"},
            "maxOutputTokens":1024,
            "reasoning":"high"
        }))
        .send()
        .await
        .expect("chat request should complete");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("stream should be readable");
    assert!(body.contains("response-metadata"));
    assert!(body.contains("reasoning-delta"));
    assert!(body.contains("text-delta"));
    assert!(body.contains("tool-call"));
    assert!(body.contains("finish"));

    {
        let requests = servers.state.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["model"], "qwen3.6");
        assert_eq!(requests[0]["reasoning_effort"], "high");
        assert_eq!(requests[0]["tools"][0]["function"]["name"], "read_file");
        assert_eq!(requests[0]["max_tokens"], 1024);
    }
    servers.shutdown().await;
}

#[tokio::test]
async fn fx_gateway_executes_provider_search_with_correlated_result() {
    let servers = start_servers().await.expect("test servers should start");
    let response = reqwest::Client::new()
        .post(format!(
            "{}/v3/ai/language-model",
            servers.bridge.base_url()
        ))
        .bearer_auth("local-session-token")
        .header("ai-language-model-id", "qwen3.6")
        .json(&json!({
            "prompt": [{"role":"user","content":[{"type":"text","text":"Find the latest Rust release."}]}],
            "tools": [{
                "type":"provider",
                "id":"gateway.perplexity_search",
                "name":"perplexity_search",
                "args":{"maxResults":5}
            }],
            "toolChoice":{"type":"required"}
        }))
        .send()
        .await
        .expect("provider search request should complete");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("stream should be readable");
    assert!(body.contains("\"providerExecuted\":true"), "{body}");
    assert!(body.contains("tool-result"), "{body}");
    assert!(body.contains("\"unified\":\"stop\""), "{body}");

    {
        let searches = servers
            .state
            .search_requests
            .lock()
            .expect("search request lock");
        assert_eq!(searches.len(), 1);
        assert_eq!(searches[0]["query"], "Find the latest Rust release.");
        assert_eq!(searches[0]["count"], 5);
        assert!(searches[0].get("allowed_domains").is_none());
        assert!(searches[0].get("blocked_domains").is_none());
    }
    servers.shutdown().await;
}

#[tokio::test]
async fn fx_gateway_routes_auto_review_to_the_selected_nan_model() {
    let servers = start_servers().await.expect("test servers should start");
    let response = reqwest::Client::new()
        .post(format!(
            "{}/v3/ai/language-model",
            servers.bridge.base_url()
        ))
        .bearer_auth("local-session-token")
        .header("ai-language-model-id", "zai/glm-5.2")
        .json(&json!({
            "prompt": [{"role":"user","content":"Review this action."}],
            "tools": [{
                "type":"function",
                "name":"permission_decision",
                "inputSchema":{"type":"object"}
            }],
            "toolChoice":{"type":"required"},
            "maxOutputTokens":2048
        }))
        .send()
        .await
        .expect("auto review request should complete");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response
        .text()
        .await
        .expect("review stream should be readable");
    assert!(body.contains("permission_decision"), "{body}");
    assert_eq!(
        servers.bridge.usage(),
        ProviderUsageSnapshot {
            models: std::collections::BTreeMap::from([(
                "qwen3.6".to_owned(),
                ModelUsageSnapshot {
                    responses_with_usage: 1,
                    input_tokens: 12,
                    output_tokens: 8,
                    reasoning_tokens: 3,
                    ..ModelUsageSnapshot::default()
                },
            )]),
        }
    );

    {
        let requests = servers.state.requests.lock().expect("request lock");
        let review = requests.last().expect("review request should be captured");
        assert_eq!(review["model"], "qwen3.6");
        assert_eq!(review["tool_choice"], "required");
        assert_eq!(
            review["tools"][0]["function"]["name"],
            "permission_decision"
        );
    }
    servers.shutdown().await;
}

impl TestServers {
    async fn shutdown(mut self) {
        self.bridge.shutdown();
        self.bridge
            .wait()
            .await
            .expect("bridge should stop cleanly");
        self.upstream_task.abort();
    }
}

impl Drop for TestServers {
    fn drop(&mut self) {
        self.bridge.shutdown();
        self.upstream_task.abort();
    }
}

async fn bind_loopback(label: &str) -> Result<TcpListener, String> {
    TcpListener::bind("127.0.0.1:0").await.map_err(|error| {
        format!(
            "{label} listener could not bind 127.0.0.1:0: {error} (kind: {:?}); the test runner must allow loopback sockets",
            error.kind()
        )
    })
}

async fn start_servers() -> Result<TestServers, String> {
    let upstream_listener = bind_loopback("upstream").await?;
    let upstream_address = upstream_listener
        .local_addr()
        .map_err(|error| format!("upstream address should be available: {error}"))?;
    let bridge_listener = bind_loopback("bridge").await?;
    let state = FakeNanState::default();
    let app = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/search", get(searxng_search))
        .with_state(state.clone());
    let upstream_task = tokio::spawn(async move {
        axum::serve(upstream_listener, app)
            .await
            .expect("upstream should serve");
    });

    let bridge = nan_harness_bridge::spawn_fx_gateway(
        bridge_listener,
        FxGatewayConfig {
            launch_id: "fx_test".to_owned(),
            provider_base_url: format!("http://{upstream_address}/v1"),
            models: FxModelCatalog::from_provider_ids([
                "qwen3.6".to_owned(),
                "qwen3.8-flash".to_owned(),
                "glm5.3-flash".to_owned(),
            ])
            .expect("model catalog should build"),
            selected_model_id: "qwen3.6".to_owned(),
            provider_api_key: Arc::new(SecretValue::new("provider-key").expect("valid key")),
            session_token: Arc::new(SecretValue::new("local-session-token").expect("valid token")),
            web_search_enabled: true,
            search_config: Some(
                nan_harness_search::SearxngConfig::local(&format!("http://{upstream_address}/v1"))
                    .expect("search endpoint should validate"),
            ),
            session_max_tokens: None,
        },
    )
    .map_err(|error| {
        upstream_task.abort();
        format!("bridge should start: {error}")
    })?;
    Ok(TestServers {
        bridge,
        upstream_task,
        state,
    })
}

async fn chat_completions(
    State(state): State<FakeNanState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        != Some("Bearer provider-key")
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    state
        .requests
        .lock()
        .expect("request lock")
        .push(body.clone());
    let tool_name = body
        .pointer("/tools/0/function/name")
        .and_then(Value::as_str)
        .unwrap_or("read_file");
    let arguments = match tool_name {
        "permission_decision" => {
            "{\"risk\":\"low\",\"authorization\":\"high\",\"decision\":\"allow\",\"rationale\":\"Routine local action.\"}"
        }
        "perplexity_search" => "{\"query\":\"Find the latest Rust release.\"}",
        _ => "{\"path\":\"README.md\"}",
    };
    let mut chunks = vec![json!({
        "id":"chatcmpl_fx",
        "choices":[{"delta":{"reasoning_content":"Inspect first"}}]
    })];
    if tool_name != "permission_decision" {
        chunks.push(json!({"id":"chatcmpl_fx","choices":[{"delta":{"content":"Done"}}]}));
    }
    chunks.push(json!({
        "id":"chatcmpl_fx",
        "choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":tool_name,"arguments":arguments}}]},"finish_reason":"tool_calls"}]
    }));
    chunks.push(
        json!({"id":"chatcmpl_fx","choices":[],"usage":{"prompt_tokens":12,"completion_tokens":8,"completion_tokens_details":{"reasoning_tokens":3}}}),
    );
    let body = chunks
        .into_iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .chain(std::iter::once("data: [DONE]\n\n".to_owned()))
        .collect::<String>();
    ([(header::CONTENT_TYPE, "text/event-stream")], body).into_response()
}

#[derive(serde::Deserialize)]
struct SearchQuery {
    q: String,
    number_of_results: usize,
}

async fn searxng_search(
    State(state): State<FakeNanState>,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> Response {
    assert!(!headers.contains_key(header::AUTHORIZATION));
    state
        .search_requests
        .lock()
        .expect("search request lock")
        .push(json!({"query": query.q, "count": query.number_of_results}));
    Json(json!({
        "results": [{
            "title": "Rust release",
            "url": "https://www.rust-lang.org/",
            "snippet": "The latest Rust release."
        }]
    }))
    .into_response()
}

mod gpt_responses {
    //! FX reaches NaN's Responses-only GPT models through `/v1/responses`.

    use axum::http::StatusCode;
    use nan_harness_bridge::{FxGatewayConfig, FxModelCatalog, RunningBridge};
    use nan_harness_core::SecretValue;
    use nan_harness_test_support::scripted_provider::{
        ChatToolsRule, ProviderScenario, ResponsesFunctionCall, ResponsesHttpError, ResponsesTurn,
        ScriptedProvider,
    };
    use serde_json::{Value, json};
    use std::sync::Arc;
    use tokio::net::TcpListener;

    const GPT: &str = "gpt-6.1-terra";
    const FINAL_MARKER: &str = "GPT_FX_FINAL";

    struct Servers {
        bridge: RunningBridge,
        provider: ScriptedProvider,
    }

    impl Servers {
        async fn start(turns: impl IntoIterator<Item = ResponsesTurn>) -> Self {
            let provider = ScriptedProvider::start(
                ProviderScenario::responses(turns, FINAL_MARKER).with_responses_only_model(
                    GPT,
                    ChatToolsRule::RefusedUnlessReasoningEffortNone,
                ),
            )
            .await
            .expect("scripted provider should start");
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bridge should bind");
            let bridge = nan_harness_bridge::spawn_fx_gateway(
                listener,
                FxGatewayConfig {
                    launch_id: "fx_gpt_test".to_owned(),
                    provider_base_url: provider.base_url().to_owned(),
                    models: FxModelCatalog::from_provider_ids([
                        "qwen3.6".to_owned(),
                        GPT.to_owned(),
                    ])
                    .expect("model catalog should build"),
                    selected_model_id: GPT.to_owned(),
                    provider_api_key: Arc::new(SecretValue::new("provider-key").expect("key")),
                    session_token: Arc::new(
                        SecretValue::new("local-session-token").expect("token"),
                    ),
                    web_search_enabled: false,
                    search_config: None,
                    session_max_tokens: None,
                },
            )
            .expect("bridge should start");
            Self { bridge, provider }
        }

        async fn post(&self, model: &str, body: &Value) -> reqwest::Response {
            reqwest::Client::new()
                .post(format!("{}/v3/ai/language-model", self.bridge.base_url()))
                .bearer_auth("local-session-token")
                .header("ai-language-model-id", model)
                .json(body)
                .send()
                .await
                .expect("language model request should complete")
        }

        async fn shutdown(mut self) {
            self.bridge.shutdown();
            self.bridge.wait().await.expect("bridge should stop");
        }
    }

    fn fx_request(prompt: &Value) -> Value {
        json!({
            "prompt": prompt,
            "tools": [{
                "type": "function",
                "name": "read_file",
                "description": "Read a file",
                "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}}
            }],
            "toolChoice": {"type": "auto"},
            "maxOutputTokens": 1024,
            "reasoning": "medium"
        })
    }

    #[tokio::test]
    async fn gpt_tool_round_trip_streams_through_responses() {
        let servers = Servers::start([ResponsesTurn::FunctionCalls(vec![
            ResponsesFunctionCall::new("read_file", json!({"path": "main.rs"})),
        ])])
        .await;
        let user = json!({"role": "user", "content": [{"type": "text", "text": "Read main.rs."}]});

        let first = servers.post(GPT, &fx_request(&json!([user]))).await;
        assert_eq!(first.status(), StatusCode::OK);
        let first = first.text().await.expect("first stream");
        assert!(first.contains("tool-call"), "{first}");
        assert!(first.contains("call_nan_harness_responses_0_0"), "{first}");
        assert!(first.contains("read_file"), "{first}");

        let second = servers
            .post(
                GPT,
                &fx_request(&json!([
                    user,
                    {"role": "assistant", "content": [{
                        "type": "tool-call", "toolCallId": "call_nan_harness_responses_0_0",
                        "toolName": "read_file", "input": {"path": "main.rs"}
                    }]},
                    {"role": "tool", "content": [{
                        "type": "tool-result", "toolCallId": "call_nan_harness_responses_0_0",
                        "toolName": "read_file", "output": {"type": "text", "value": "fn main() {}"}
                    }]}
                ])),
            )
            .await;
        assert_eq!(second.status(), StatusCode::OK);
        let second = second.text().await.expect("second stream");
        assert!(second.contains(FINAL_MARKER), "{second}");
        assert!(second.contains("\"unified\":\"stop\""), "{second}");

        assert!(servers.provider.chat_requests().is_empty());
        let upstream = servers.provider.responses_requests();
        assert_eq!(upstream.len(), 2);
        assert_eq!(upstream[0]["model"], GPT);
        assert_eq!(upstream[0]["reasoning"]["effort"], "medium");
        assert_eq!(upstream[0]["max_output_tokens"], 1024);
        assert_eq!(upstream[0]["tools"][0]["name"], "read_file");
        let input = upstream[1]["input"].as_array().expect("input items");
        assert!(
            input
                .iter()
                .any(|item| item["type"] == "function_call_output"
                    && item["call_id"] == "call_nan_harness_responses_0_0"
                    && item["output"] == "fn main() {}")
        );
        assert!(servers.provider.completed());
        servers.shutdown().await;
    }

    #[tokio::test]
    async fn gpt_provider_error_keeps_the_fx_error_shape() {
        let servers = Servers::start([ResponsesTurn::HttpError(ResponsesHttpError {
            status: 400,
            error_type: "invalid_request_error".to_owned(),
            message: "synthetic Responses refusal".to_owned(),
            param: None,
            code: "400".to_owned(),
        })])
        .await;
        let prompt = json!([{"role": "user", "content": "hello"}]);

        let response = servers.post(GPT, &fx_request(&prompt)).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = response.text().await.expect("error body");
        assert!(body.contains("synthetic Responses refusal"), "{body}");
        assert_eq!(servers.provider.responses_requests().len(), 1);
        servers.shutdown().await;
    }

    #[tokio::test]
    async fn chat_models_keep_using_chat_completions() {
        let servers = Servers::start([]).await;
        let prompt = json!([{"role": "user", "content": "hello"}]);

        let response = servers.post("qwen3.6", &fx_request(&prompt)).await;

        assert_eq!(response.status(), StatusCode::OK);
        let _ = response.text().await.expect("stream");
        assert!(servers.provider.responses_requests().is_empty());
        let chat = servers.provider.chat_requests();
        assert_eq!(chat.len(), 1);
        assert_eq!(chat[0]["model"], "qwen3.6");
        assert_eq!(chat[0]["tools"][0]["function"]["name"], "read_file");
        servers.shutdown().await;
    }
}
