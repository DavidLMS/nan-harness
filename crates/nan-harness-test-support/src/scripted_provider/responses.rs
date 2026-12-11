//! Scripted NaN `/v1/responses` answers.
//!
//! Streams carry no `event:` lines; every `data:` object has `type`, `sequence_number` and
//! `model`, and the stream ends with `data: [DONE]`. Non-streaming answers use the same
//! response object as the final stream event.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::sync::Arc;

use super::protocol::{credential_rejection, event_response, sse};
use super::state::ProviderState;

const CREATED_AT: u64 = 1_796_996_161;
const ENCRYPTED_REASONING: &str = "nan_harness_encrypted_reasoning";

/// One scripted `/v1/responses` answer. Turns are consumed in request order.
#[derive(Debug, Clone, PartialEq)]
pub enum ResponsesTurn {
    /// A completed assistant message, preceded by a reasoning item when a summary is given.
    Text {
        text: String,
        reasoning_summary: Option<String>,
    },
    /// One completed `function_call` item per call, in order. Several calls model parallel
    /// tool use.
    FunctionCalls(Vec<ResponsesFunctionCall>),
    /// An HTTP 200 response with status `incomplete` and no output, such as `max_output_tokens`.
    Incomplete { reason: String },
    /// An HTTP 200 response with status `failed`, streamed as `response.failed`.
    Failed { code: String, message: String },
    /// A non-2xx JSON error envelope, `{"error":{"message","type","param","code"}}`.
    HttpError(ResponsesHttpError),
}

impl ResponsesTurn {
    /// A completed text answer without reasoning.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            reasoning_summary: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResponsesFunctionCall {
    pub name: String,
    pub arguments: Value,
}

impl ResponsesFunctionCall {
    #[must_use]
    pub fn new(name: impl Into<String>, arguments: Value) -> Self {
        Self {
            name: name.into(),
            arguments,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResponsesHttpError {
    pub status: u16,
    pub error_type: String,
    pub message: String,
    pub param: Option<String>,
    pub code: String,
}

pub(super) async fn responses(
    State(state): State<Arc<ProviderState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(rejection) = credential_rejection(&state, &headers) {
        return rejection;
    }
    state.record_responses_request(&body);
    if let Some(message) = state.scenario().top_p_refusal(&body) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            &message,
            None,
            "400",
        );
    }
    let (index, turn) = next_turn(&state);
    if let ResponsesTurn::HttpError(error) = &turn {
        let status = StatusCode::from_u16(error.status)
            .expect("scripted Responses HTTP error status must be a valid status code");
        return error_response(
            status,
            &error.error_type,
            &error.message,
            error.param.as_deref(),
            &error.code,
        );
    }
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let rendered = render(&turn, index, model);
    let streaming = body.get("stream").and_then(Value::as_bool) == Some(true);
    if streaming {
        event_response(sse(&rendered.events)).into_response()
    } else {
        Json(rendered.response).into_response()
    }
}

/// Returns the next scripted turn and its index, falling back to the final marker text.
fn next_turn(state: &ProviderState) -> (usize, ResponsesTurn) {
    let mut progress = state.progress();
    let index = progress.responses_index;
    progress.responses_index += 1;
    if let Some(turn) = state.scenario().responses_turns.get(index) {
        return (index, turn.clone());
    }
    progress.completed = true;
    (
        index,
        ResponsesTurn::text(state.scenario().final_marker.clone()),
    )
}

/// Writes NaN's error envelope; the code is a string, as in NaN's captured responses.
pub(super) fn error_response(
    status: StatusCode,
    error_type: &str,
    message: &str,
    param: Option<&str>,
    code: &str,
) -> Response {
    (
        status,
        Json(json!({"error": {
            "message": message,
            "type": error_type,
            "param": param,
            "code": code
        }})),
    )
        .into_response()
}

struct Rendered {
    response: Value,
    events: Vec<Value>,
}

/// Renders a non-error turn as stream events plus the final response object.
fn render(turn: &ResponsesTurn, index: usize, model: &str) -> Rendered {
    let id = format!("resp_nan_harness_{index}");
    let in_progress = response_object(&id, model, "in_progress", &[], None, None, None);
    let mut events = vec![
        json!({"type": "response.created", "response": in_progress.clone()}),
        json!({"type": "response.in_progress", "response": in_progress}),
    ];
    let mut output = Vec::new();
    let (terminal, status, incomplete, error) = match turn {
        ResponsesTurn::Text {
            text,
            reasoning_summary,
        } => {
            if let Some(summary) = reasoning_summary {
                push_reasoning(&mut events, &mut output, index, summary);
            }
            push_message(&mut events, &mut output, index, text);
            ("response.completed", "completed", None, None)
        }
        ResponsesTurn::FunctionCalls(calls) => {
            for (position, call) in calls.iter().enumerate() {
                push_function_call(&mut events, &mut output, index, position, call);
            }
            ("response.completed", "completed", None, None)
        }
        ResponsesTurn::Incomplete { reason } => (
            "response.incomplete",
            "incomplete",
            Some(reason.as_str()),
            None,
        ),
        ResponsesTurn::Failed { code, message } => (
            "response.failed",
            "failed",
            None,
            Some(json!({"code": code, "message": message})),
        ),
        ResponsesTurn::HttpError(_) => {
            unreachable!("HTTP error turns are answered before rendering")
        }
    };
    let token_usage = usage();
    let response = response_object(
        &id,
        model,
        status,
        &output,
        Some(&token_usage),
        incomplete,
        error.as_ref(),
    );
    events.push(json!({"type": terminal, "response": response}));
    for (sequence_number, event) in events.iter_mut().enumerate() {
        event["sequence_number"] = json!(sequence_number);
        event["model"] = json!(model);
    }
    Rendered { response, events }
}

fn push_reasoning(events: &mut Vec<Value>, output: &mut Vec<Value>, index: usize, summary: &str) {
    let output_index = output.len();
    let item_id = format!("rs_nan_harness_{index}_{output_index}");
    let in_progress = json!({
        "id": item_id, "type": "reasoning", "summary": [], "status": "in_progress"
    });
    let done = json!({
        "id": item_id,
        "type": "reasoning",
        "summary": [{"type": "summary_text", "text": summary}],
        "status": "completed",
        "encrypted_content": ENCRYPTED_REASONING
    });
    events.push(json!({
        "type": "response.output_item.added", "output_index": output_index, "item": in_progress
    }));
    events.push(json!({
        "type": "response.output_item.done", "output_index": output_index, "item": done
    }));
    output.push(done);
}

fn push_message(events: &mut Vec<Value>, output: &mut Vec<Value>, index: usize, text: &str) {
    let output_index = output.len();
    let item_id = format!("msg_nan_harness_{index}_{output_index}");
    let part = |text: &str| json!({"type": "output_text", "text": text, "annotations": []});
    let done = json!({
        "id": item_id,
        "type": "message",
        "role": "assistant",
        "status": "completed",
        "content": [part(text)],
        "phase": "final_answer"
    });
    events.push(json!({
        "type": "response.output_item.added",
        "output_index": output_index,
        "item": {"id": item_id, "type": "message", "role": "assistant", "status": "in_progress", "content": []}
    }));
    events.push(json!({
        "type": "response.content_part.added",
        "item_id": item_id,
        "output_index": output_index,
        "content_index": 0,
        "part": part("")
    }));
    events.push(json!({
        "type": "response.output_text.delta",
        "item_id": item_id,
        "output_index": output_index,
        "content_index": 0,
        "delta": text,
        "logprobs": []
    }));
    events.push(json!({
        "type": "response.output_text.done",
        "item_id": item_id,
        "output_index": output_index,
        "content_index": 0,
        "text": text,
        "logprobs": []
    }));
    events.push(json!({
        "type": "response.content_part.done",
        "item_id": item_id,
        "output_index": output_index,
        "content_index": 0,
        "part": part(text)
    }));
    events.push(json!({
        "type": "response.output_item.done", "output_index": output_index, "item": done
    }));
    output.push(done);
}

fn push_function_call(
    events: &mut Vec<Value>,
    output: &mut Vec<Value>,
    index: usize,
    position: usize,
    call: &ResponsesFunctionCall,
) {
    let output_index = output.len();
    let item_id = format!("fc_nan_harness_{index}_{position}");
    let call_id = format!("call_nan_harness_responses_{index}_{position}");
    let arguments = call.arguments.to_string();
    events.push(json!({
        "type": "response.output_item.added",
        "output_index": output_index,
        "item": {
            "id": item_id, "type": "function_call", "call_id": call_id,
            "name": call.name, "arguments": "", "status": "in_progress"
        }
    }));
    events.push(json!({
        "type": "response.function_call_arguments.delta",
        "item_id": item_id,
        "output_index": output_index,
        "delta": arguments
    }));
    events.push(json!({
        "type": "response.function_call_arguments.done",
        "item_id": item_id,
        "output_index": output_index,
        "arguments": arguments
    }));
    let done = json!({
        "id": item_id, "type": "function_call", "call_id": call_id,
        "name": call.name, "arguments": arguments, "status": "completed"
    });
    events.push(json!({
        "type": "response.output_item.done", "output_index": output_index, "item": done
    }));
    output.push(done);
}

/// Usage with the detail objects NaN reports: cached input and reasoning output tokens.
fn usage() -> Value {
    json!({
        "input_tokens": 20,
        "input_tokens_details": {"cached_tokens": 4},
        "output_tokens": 10,
        "output_tokens_details": {"reasoning_tokens": 2},
        "total_tokens": 30
    })
}

fn response_object(
    id: &str,
    model: &str,
    status: &str,
    output: &[Value],
    usage: Option<&Value>,
    incomplete_reason: Option<&str>,
    error: Option<&Value>,
) -> Value {
    json!({
        "id": id,
        "created_at": CREATED_AT,
        "error": error.cloned(),
        "incomplete_details": incomplete_reason.map(|reason| json!({"reason": reason})),
        "instructions": null,
        "metadata": null,
        "model": model,
        "object": "response",
        "output": output,
        "parallel_tool_calls": null,
        "temperature": null,
        "tool_choice": null,
        "tools": null,
        "top_p": null,
        "max_output_tokens": null,
        "previous_response_id": null,
        "reasoning": null,
        "status": status,
        "text": null,
        "truncation": null,
        "usage": usage.cloned(),
        "user": null,
        "store": null
    })
}

#[cfg(test)]
mod tests {
    use super::super::ChatToolsRule;
    use super::super::ProviderScenario;
    use super::super::protocol::chat_completions;
    use super::super::state::ProviderState;
    use super::*;
    use axum::body::to_bytes;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const SOL: &str = "gpt-6.1-sol";
    const TERRA: &str = "gpt-6.1-terra";

    fn state(scenario: ProviderScenario) -> Arc<ProviderState> {
        Arc::new(ProviderState::new(scenario, String::new()))
    }

    /// Returns the status, content type and body text of a handler response.
    async fn send(response: Response) -> (StatusCode, String, String) {
        let status = response.status();
        let content_type = response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (
            status,
            content_type,
            String::from_utf8(bytes.to_vec()).unwrap(),
        )
    }

    async fn post_responses(
        state: &Arc<ProviderState>,
        body: Value,
    ) -> (StatusCode, String, String) {
        send(responses(State(Arc::clone(state)), HeaderMap::new(), Json(body)).await).await
    }

    async fn post_chat(state: &Arc<ProviderState>, body: Value) -> (StatusCode, String, String) {
        send(
            chat_completions(State(Arc::clone(state)), HeaderMap::new(), Json(body))
                .await
                .into_response(),
        )
        .await
    }

    fn json_body(text: &str) -> Value {
        serde_json::from_str(text).expect("non-streaming body is JSON")
    }

    fn stream_events(text: &str) -> Vec<Value> {
        assert!(!text.contains("\nevent:") && !text.starts_with("event:"));
        let data = text
            .strip_suffix("data: [DONE]\n\n")
            .expect("stream ends with the DONE sentinel");
        data.split("\n\n")
            .filter(|block| !block.is_empty())
            .map(|block| {
                let payload = block.strip_prefix("data: ").expect("data line");
                serde_json::from_str(payload).expect("data line is JSON")
            })
            .collect()
    }

    fn event_types(events: &[Value]) -> Vec<&str> {
        events
            .iter()
            .map(|event| event["type"].as_str().unwrap())
            .collect()
    }

    fn assert_stream_envelope(events: &[Value], model: &str) {
        for (position, event) in events.iter().enumerate() {
            assert_eq!(event["sequence_number"], json!(position));
            assert_eq!(event["model"], json!(model));
            assert!(event["type"].is_string());
        }
    }

    #[tokio::test]
    async fn text_turn_has_nan_json_shape_with_usage_details() {
        let state = state(ProviderScenario::responses([], "unused"));
        let (status, content_type, text) =
            post_responses(&state, json!({"model": TERRA, "input": "hi"})).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            content_type.starts_with("application/json"),
            "{content_type}"
        );
        let response = json_body(&text);
        assert_eq!(response["object"], "response");
        assert_eq!(response["status"], "completed");
        assert_eq!(response["model"], TERRA);
        assert_eq!(response["output"][0]["type"], "message");
        assert_eq!(response["output"][0]["content"][0]["type"], "output_text");
        assert_eq!(response["output"][0]["content"][0]["text"], "unused");
        assert_eq!(
            response["usage"]["input_tokens_details"]["cached_tokens"],
            4
        );
        assert_eq!(
            response["usage"]["output_tokens_details"]["reasoning_tokens"],
            2
        );
        assert_eq!(response["usage"]["total_tokens"], 30);
        assert!(
            state.completed(),
            "the fallback answer completes the exchange"
        );
    }

    #[tokio::test]
    async fn reasoning_summary_precedes_the_message() {
        let state = state(ProviderScenario::responses(
            [ResponsesTurn::Text {
                text: "pong".into(),
                reasoning_summary: Some("Checking the greeting.".into()),
            }],
            "unused",
        ));
        let (_, _, text) = post_responses(&state, json!({"model": TERRA, "input": "ping"})).await;
        let output = &json_body(&text)["output"];
        assert_eq!(output[0]["type"], "reasoning");
        assert_eq!(output[0]["summary"][0]["type"], "summary_text");
        assert_eq!(output[0]["summary"][0]["text"], "Checking the greeting.");
        assert_eq!(output[1]["type"], "message");
        assert_eq!(output[1]["content"][0]["text"], "pong");
    }

    #[tokio::test]
    async fn single_function_call_streams_argument_deltas() {
        let state = state(ProviderScenario::responses(
            [ResponsesTurn::FunctionCalls(vec![
                ResponsesFunctionCall::new("get_weather", json!({"city": "Madrid"})),
            ])],
            "unused",
        ));
        let (status, content_type, text) = post_responses(
            &state,
            json!({"model": TERRA, "input": "weather", "stream": true}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            content_type.starts_with("text/event-stream"),
            "{content_type}"
        );
        let events = stream_events(&text);
        assert_stream_envelope(&events, TERRA);
        assert_eq!(
            event_types(&events),
            [
                "response.created",
                "response.in_progress",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        let item = &events[5]["item"];
        assert_eq!(item["type"], "function_call");
        assert_eq!(item["name"], "get_weather");
        assert_eq!(item["call_id"], "call_nan_harness_responses_0_0");
        assert_eq!(item["arguments"], r#"{"city":"Madrid"}"#);
        let completed = &events[6]["response"];
        assert_eq!(
            completed["output"][0]["call_id"],
            "call_nan_harness_responses_0_0"
        );
    }

    #[tokio::test]
    async fn parallel_function_calls_each_get_an_output_item() {
        let state = state(ProviderScenario::responses(
            [ResponsesTurn::FunctionCalls(vec![
                ResponsesFunctionCall::new("get_weather", json!({"city": "Madrid"})),
                ResponsesFunctionCall::new("get_weather", json!({"city": "Paris"})),
            ])],
            "unused",
        ));
        let (_, _, text) = post_responses(&state, json!({"model": TERRA, "input": "x"})).await;
        let output = &json_body(&text)["output"];
        assert_eq!(output.as_array().map(Vec::len), Some(2));
        assert_eq!(output[0]["arguments"], r#"{"city":"Madrid"}"#);
        assert_eq!(output[1]["arguments"], r#"{"city":"Paris"}"#);
        assert_ne!(output[0]["call_id"], output[1]["call_id"]);
    }

    #[tokio::test]
    async fn streamed_text_turn_matches_the_captured_event_sequence() {
        let state = state(ProviderScenario::responses(
            [ResponsesTurn::text("pong")],
            "unused",
        ));
        let (_, _, text) = post_responses(
            &state,
            json!({"model": TERRA, "input": "ping", "stream": true}),
        )
        .await;
        assert!(text.ends_with("data: [DONE]\n\n"));
        let events = stream_events(&text);
        assert_stream_envelope(&events, TERRA);
        assert_eq!(
            event_types(&events),
            [
                "response.created",
                "response.in_progress",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        assert_eq!(events[4]["delta"], "pong");
        assert_eq!(
            events[8]["response"]["usage"]["input_tokens_details"]["cached_tokens"],
            4
        );
    }

    fn state_with_incomplete_turn() -> Arc<ProviderState> {
        state(ProviderScenario::responses(
            [ResponsesTurn::Incomplete {
                reason: "max_output_tokens".into(),
            }],
            "unused",
        ))
    }

    #[tokio::test]
    async fn incomplete_turn_reports_status_and_reason() {
        let state = state_with_incomplete_turn();
        let (status, _, text) = post_responses(&state, json!({"model": TERRA, "input": "x"})).await;
        assert_eq!(status, StatusCode::OK);
        let response = json_body(&text);
        assert_eq!(response["status"], "incomplete");
        assert_eq!(
            response["incomplete_details"]["reason"],
            "max_output_tokens"
        );
        assert_eq!(response["output"], json!([]));

        let streamed_state = state_with_incomplete_turn();
        let (_, _, streamed) = post_responses(
            &streamed_state,
            json!({"model": TERRA, "input": "x", "stream": true}),
        )
        .await;
        let events = stream_events(&streamed);
        assert_eq!(events.last().unwrap()["type"], "response.incomplete");
    }

    #[tokio::test]
    async fn failed_turn_streams_response_failed_with_error() {
        let turn = ResponsesTurn::Failed {
            code: "server_error".into(),
            message: "upstream failed".into(),
        };
        let state = state(ProviderScenario::responses([turn], "unused"));
        let (_, _, streamed) = post_responses(
            &state,
            json!({"model": TERRA, "input": "x", "stream": true}),
        )
        .await;
        let events = stream_events(&streamed);
        assert_stream_envelope(&events, TERRA);
        let failed = events.last().unwrap();
        assert_eq!(failed["type"], "response.failed");
        assert_eq!(failed["response"]["status"], "failed");
        assert_eq!(failed["response"]["error"]["code"], "server_error");
        assert_eq!(failed["response"]["error"]["message"], "upstream failed");
    }

    #[tokio::test]
    async fn http_error_turn_uses_nan_error_envelope() {
        let state = state(ProviderScenario::responses(
            [ResponsesTurn::HttpError(ResponsesHttpError {
                status: 400,
                error_type: "invalid_request_error".into(),
                message: "Invalid value for 'max_output_tokens'.".into(),
                param: Some("max_output_tokens".into()),
                code: "400".into(),
            })],
            "unused",
        ));
        let (status, _, text) = post_responses(&state, json!({"model": TERRA, "input": "x"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            json_body(&text),
            json!({"error": {
                "message": "Invalid value for 'max_output_tokens'.",
                "type": "invalid_request_error",
                "param": "max_output_tokens",
                "code": "400"
            }})
        );
    }

    #[tokio::test]
    async fn responses_requests_are_recorded_separately_from_chat() {
        let state = state(ProviderScenario::responses([], "unused"));
        let body = json!({"model": TERRA, "input": "hi", "reasoning": {"effort": "low"}});
        post_responses(&state, body.clone()).await;
        post_chat(&state, json!({"model": TERRA, "messages": []})).await;
        assert_eq!(state.responses_requests(), vec![body]);
        assert_eq!(state.chat_requests().len(), 1);
    }

    #[tokio::test]
    async fn responses_only_model_refuses_chat_tools() {
        let scenario = ProviderScenario::inventory("unused")
            .with_responses_only_model(SOL, ChatToolsRule::Refused);
        let state = state(scenario);
        let tools = json!([{"type": "function", "function": {"name": "get_weather"}}]);
        let (status, _, text) = post_chat(
            &state,
            json!({"model": SOL, "messages": [], "tools": tools}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            json_body(&text),
            json!({"error": {
                "message": "gpt-6.1-sol does not support function tools on /v1/chat/completions. Use /v1/responses for tools.",
                "type": "invalid_request_error",
                "param": "tools",
                "code": "400"
            }})
        );
        let (status, _, _) = post_chat(&state, json!({"model": SOL, "messages": []})).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "without tools the chat request is served"
        );
        assert_eq!(
            state.chat_requests().len(),
            2,
            "refused requests are still recorded"
        );
    }

    #[tokio::test]
    async fn tools_are_allowed_on_chat_only_with_reasoning_effort_none() {
        let scenario = ProviderScenario::inventory("unused")
            .with_responses_only_model(TERRA, ChatToolsRule::RefusedUnlessReasoningEffortNone);
        let state = state(scenario);
        let tools = json!([{"type": "function", "function": {"name": "get_weather"}}]);
        let (status, _, text) = post_chat(
            &state,
            json!({"model": TERRA, "messages": [], "tools": tools}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(text.contains("only with reasoning_effort none"), "{text}");
        let (status, _, _) = post_chat(
            &state,
            json!({"model": TERRA, "messages": [], "tools": tools, "reasoning_effort": "low"}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _, _) = post_chat(
            &state,
            json!({"model": TERRA, "messages": [], "tools": tools, "reasoning_effort": "none"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn responses_only_model_refuses_top_p_on_responses() {
        let scenario = ProviderScenario::responses([], "unused")
            .with_responses_only_model(TERRA, ChatToolsRule::Refused);
        let state = state(scenario);
        let (status, _, text) =
            post_responses(&state, json!({"model": TERRA, "input": "x", "top_p": 0.9})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            json_body(&text)["error"]["message"],
            "Unsupported parameter: 'top_p' is not supported with this model."
        );
        let (status, _, _) = post_responses(&state, json!({"model": TERRA, "input": "x"})).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn restrictions_are_off_by_default() {
        let state = state(ProviderScenario::inventory("unused"));
        let tools = json!([{"type": "function", "function": {"name": "get_weather"}}]);
        let (status, _, _) = post_chat(
            &state,
            json!({"model": SOL, "messages": [], "tools": tools}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) =
            post_responses(&state, json!({"model": SOL, "input": "x", "top_p": 0.9})).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn provider_serves_responses_over_http() {
        let provider = super::super::ScriptedProvider::start(ProviderScenario::responses(
            [ResponsesTurn::text("pong")],
            "unused",
        ))
        .await
        .expect("provider starts");
        let address = provider
            .base_url()
            .trim_start_matches("http://")
            .trim_end_matches("/v1")
            .to_owned();
        let body = json!({"model": TERRA, "input": "ping"}).to_string();
        let request = format!(
            "POST /v1/responses HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let mut stream = tokio::net::TcpStream::connect(&address).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        assert!(raw.starts_with("HTTP/1.1 200 OK"), "{raw}");
        assert!(raw.contains("\"text\":\"pong\""), "{raw}");
        assert_eq!(
            provider.responses_requests(),
            vec![json!({"model": TERRA, "input": "ping"})]
        );
        provider.shutdown().await.expect("provider shuts down");
    }

    #[test]
    fn stream_helper_writes_one_envelope_per_event() {
        let rendered = render(&ResponsesTurn::text("ok"), 3, TERRA);
        assert_stream_envelope(&rendered.events, TERRA);
        assert_eq!(rendered.response["id"], "resp_nan_harness_3");
        let body = sse(&rendered.events);
        assert!(body.starts_with("data: {"), "{body}");
        assert!(body.contains("\"type\":\"response.created\""), "{body}");
        assert!(body.ends_with("data: [DONE]\n\n"));
    }
}
