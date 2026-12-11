use super::transcode_responses_sse;
use crate::error::{ApiError, UpstreamTimeoutPhase};
use crate::stream_common::upstream_error;
use bytes::Bytes;
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use std::fmt::Write as _;

const TEXT: &str = include_str!("../responses_fixtures/text_stream.sse");
const TOOL: &str = include_str!("../responses_fixtures/tool_stream.sse");
const PARALLEL: &str = include_str!("../responses_fixtures/parallel_stream.sse");
const INCOMPLETE: &str = include_str!("../responses_fixtures/incomplete_stream.sse");
const REASONING: &str = include_str!("../responses_fixtures/reasoning_stream.sse");
const TOP_P_ERROR: &str = include_str!("../responses_fixtures/top_p_error.json");

/// What a bridge reads from the transcoded stream.
#[derive(Debug)]
struct Transcoded {
    chunks: Vec<Value>,
    done: bool,
    error: Option<ApiError>,
}

impl Transcoded {
    fn deltas(&self, field: &str) -> String {
        self.chunks
            .iter()
            .filter_map(|chunk| chunk.pointer(&format!("/choices/0/delta/{field}")))
            .filter_map(Value::as_str)
            .collect()
    }

    fn finish_reasons(&self) -> Vec<&str> {
        self.chunks
            .iter()
            .filter_map(|chunk| chunk.pointer("/choices/0/finish_reason"))
            .filter_map(Value::as_str)
            .collect()
    }

    fn tool_call_deltas(&self) -> Vec<&Value> {
        self.chunks
            .iter()
            .filter_map(|chunk| chunk.pointer("/choices/0/delta/tool_calls"))
            .filter_map(Value::as_array)
            .flatten()
            .collect()
    }

    fn arguments(&self, index: u64) -> String {
        self.tool_call_deltas()
            .into_iter()
            .filter(|call| call["index"] == index)
            .filter_map(|call| call.pointer("/function/arguments"))
            .filter_map(Value::as_str)
            .collect()
    }

    fn usage(&self) -> Option<&Value> {
        self.chunks.iter().find_map(|chunk| chunk.get("usage"))
    }
}

async fn transcode_items(items: Vec<Result<Bytes, ApiError>>) -> Transcoded {
    let mut transcoded = Transcoded {
        chunks: Vec::new(),
        done: false,
        error: None,
    };
    let output = transcode_responses_sse(stream::iter(items));
    futures_util::pin_mut!(output);
    while let Some(item) = output.next().await {
        assert!(!transcoded.done, "nothing may follow [DONE]");
        assert!(transcoded.error.is_none(), "nothing may follow an error");
        let frame = match item {
            Ok(frame) => frame,
            Err(error) => {
                transcoded.error = Some(error);
                continue;
            }
        };
        let frame = std::str::from_utf8(&frame).expect("frames are UTF-8");
        let data = frame
            .strip_prefix("data: ")
            .and_then(|frame| frame.strip_suffix("\n\n"))
            .expect("every frame is one data line");
        if data == "[DONE]" {
            transcoded.done = true;
        } else {
            transcoded
                .chunks
                .push(serde_json::from_str(data).expect("chunks are JSON"));
        }
    }
    transcoded
}

async fn transcode(wire: &str) -> Transcoded {
    transcode_items(vec![Ok(Bytes::copy_from_slice(wire.as_bytes()))]).await
}

/// Splits the wire at deterministic pseudo-random points, including inside
/// `data:` prefixes, JSON strings and multi-byte UTF-8 characters.
fn random_slices(wire: &str, seed: u64) -> Vec<Result<Bytes, ApiError>> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let bytes = wire.as_bytes();
    let mut slices = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let length = usize::try_from(state % 9).expect("small length") + 1;
        let end = (start + length).min(bytes.len());
        slices.push(Ok(Bytes::copy_from_slice(&bytes[start..end])));
        start = end;
    }
    slices
}

fn wire(events: &[Value]) -> String {
    events.iter().fold(String::new(), |mut wire, event| {
        write!(wire, "data: {event}\n\n").expect("writing to a String cannot fail");
        wire
    })
}

fn completed_event(wire: &str) -> Value {
    wire.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|data| serde_json::from_str::<Value>(data).ok())
        .find(|event| event["type"] == "response.completed")
        .expect("fixture has a completed event")
}

#[tokio::test]
async fn transcodes_a_text_stream_into_chat_chunks() {
    let transcoded = transcode(TEXT).await;

    assert!(transcoded.error.is_none());
    assert!(transcoded.done);
    assert_eq!(
        transcoded.chunks[0],
        json!({"id": "resp_1", "object": "chat.completion.chunk", "created": 1_796_996_175_u64,
               "model": "gpt-6.1-terra",
               "choices": [{"index": 0, "delta": {"role": "assistant", "content": ""},
                            "finish_reason": null}]})
    );
    assert_eq!(transcoded.deltas("content"), "pong");
    assert_eq!(transcoded.finish_reasons(), ["stop"]);
    assert_eq!(
        transcoded.chunks.last(),
        Some(&json!({"id": "resp_1", "object": "chat.completion.chunk",
                     "created": 1_796_996_175_u64, "model": "gpt-6.1-terra", "choices": [],
                     "usage": {"prompt_tokens": 11, "completion_tokens": 5, "total_tokens": 16,
                               "prompt_tokens_details": {"cached_tokens": 0},
                               "completion_tokens_details": {"reasoning_tokens": 0}}}))
    );
}

#[tokio::test]
async fn output_is_independent_of_upstream_chunk_boundaries() {
    for fixture in [TEXT, TOOL, PARALLEL, INCOMPLETE, REASONING] {
        let whole = transcode(fixture).await;
        for seed in 1..=16 {
            let sliced = transcode_items(random_slices(fixture, seed)).await;
            assert_eq!(sliced.chunks, whole.chunks, "seed {seed}");
            assert!(sliced.done && sliced.error.is_none(), "seed {seed}");
        }
    }
}

#[tokio::test]
async fn tolerates_event_lines_and_crlf_framing() {
    let framed = TEXT.split("\n\n").filter(|frame| !frame.is_empty()).fold(
        String::new(),
        |mut framed, frame| {
            let kind = serde_json::from_str::<Value>(&frame["data: ".len()..])
                .ok()
                .and_then(|event| event["type"].as_str().map(str::to_owned))
                .unwrap_or_default();
            write!(framed, "event: {kind}\r\n{frame}\r\n\r\n")
                .expect("writing to a String cannot fail");
            framed
        },
    );

    assert_eq!(
        transcode(&framed).await.chunks,
        transcode(TEXT).await.chunks
    );
}

#[tokio::test]
async fn streams_a_tool_call_with_id_name_then_argument_deltas() {
    let transcoded = transcode(TOOL).await;
    let calls = transcoded.tool_call_deltas();

    assert_eq!(
        calls[0],
        &json!({"index": 0, "id": "call_1", "type": "function",
                "function": {"name": "get_weather", "arguments": ""}})
    );
    assert!(calls[1..].iter().all(|call| call.get("id").is_none()));
    assert_eq!(transcoded.arguments(0), r#"{"city":"Madrid"}"#);
    assert_eq!(transcoded.finish_reasons(), ["tool_calls"]);
    assert_eq!(
        transcoded.usage().map(|usage| &usage["total_tokens"]),
        Some(&json!(65))
    );
    assert!(transcoded.done);
}

#[tokio::test]
async fn assigns_stable_indexes_to_parallel_calls() {
    let transcoded = transcode(PARALLEL).await;
    let openings = transcoded
        .tool_call_deltas()
        .into_iter()
        .filter_map(|call| Some((call["index"].as_u64()?, call.get("id")?.as_str()?)))
        .collect::<Vec<_>>();

    assert_eq!(openings, [(0, "call_1"), (1, "call_2")]);
    assert_eq!(transcoded.arguments(0), r#"{"city":"Madrid"}"#);
    assert_eq!(transcoded.arguments(1), r#"{"city":"Paris"}"#);
    assert_eq!(transcoded.finish_reasons(), ["tool_calls"]);
}

#[tokio::test]
async fn reports_an_incomplete_response_as_length() {
    let transcoded = transcode(INCOMPLETE).await;

    assert_eq!(
        transcoded.deltas("content"),
        "Rivers are among the most important natural features of our planet."
    );
    assert_eq!(transcoded.finish_reasons(), ["length"]);
    assert_eq!(
        transcoded.usage().map(|usage| &usage["completion_tokens"]),
        Some(&json!(16))
    );
    assert!(transcoded.done);
}

#[tokio::test]
async fn streams_reasoning_summaries_as_reasoning_content() {
    let transcoded = transcode(REASONING).await;
    let completed = completed_event(REASONING);

    assert_eq!(
        transcoded.deltas("reasoning_content"),
        completed["response"]["output"][0]["summary"][0]["text"]
    );
    assert_eq!(transcoded.deltas("content"), "24");
    let reasoning_tokens =
        &completed["response"]["usage"]["output_tokens_details"]["reasoning_tokens"];
    assert!(reasoning_tokens.as_u64().is_some_and(|tokens| tokens > 0));
    assert_eq!(
        transcoded
            .usage()
            .map(|usage| &usage["completion_tokens_details"]["reasoning_tokens"]),
        Some(reasoning_tokens)
    );
}

#[tokio::test]
async fn separates_reasoning_summary_parts() {
    let wire = wire(&[
        json!({"type": "response.created", "response": {"id": "resp_1"}}),
        json!({"type": "response.reasoning_summary_text.delta", "item_id": "rs_1",
               "summary_index": 0, "delta": "First."}),
        json!({"type": "response.reasoning_summary_text.delta", "item_id": "rs_1",
               "summary_index": 1, "delta": "Second"}),
        json!({"type": "response.reasoning_summary_text.delta", "item_id": "rs_1",
               "summary_index": 1, "delta": "."}),
        json!({"type": "response.completed", "response": {"status": "completed"}}),
    ]);

    assert_eq!(
        transcode(&wire).await.deltas("reasoning_content"),
        "First.\n\nSecond."
    );
}

#[tokio::test]
async fn completes_arguments_missing_from_the_deltas() {
    let wire = wire(&[
        json!({"type": "response.output_item.added", "item": {"type": "function_call",
               "id": "fc_1", "call_id": "call_1", "name": "f", "arguments": ""}}),
        json!({"type": "response.function_call_arguments.delta", "item_id": "fc_1",
               "delta": "{\"a\""}),
        json!({"type": "response.output_item.done", "item": {"type": "function_call",
               "id": "fc_1", "call_id": "call_1", "name": "f", "arguments": "{\"a\":1}"}}),
        json!({"type": "response.completed", "response": {"status": "completed"}}),
    ]);

    assert_eq!(transcode(&wire).await.arguments(0), r#"{"a":1}"#);
}

#[tokio::test]
async fn forwards_failures_as_chat_error_chunks_without_done() {
    let envelope: Value = serde_json::from_str(TOP_P_ERROR).expect("fixture is JSON");
    let captured = &envelope["error"];
    let event = json!({"type": "error", "code": captured["code"],
                       "message": captured["message"], "param": captured["param"]});
    let failed = json!({"type": "response.failed", "response": {"id": "resp_1",
        "status": "failed",
        "error": {"code": "server_is_overloaded", "message": "Service overloaded"}}});

    for (event, expected_message) in [
        (event, captured["message"].clone()),
        (failed, json!("Service overloaded")),
    ] {
        let wire = format!(
            "{}data: {event}\n\ndata: [DONE]\n\n",
            &TEXT[..TEXT.find("\n\n").expect("frame") + 2]
        );
        let transcoded = transcode(&wire).await;
        let error = &transcoded.chunks.last().expect("error chunk")["error"];

        assert!(!transcoded.done);
        assert!(transcoded.error.is_none());
        assert_eq!(error["message"], expected_message);
        assert_ne!(error["type"], "error");
    }
}

#[tokio::test]
async fn keeps_overload_failures_retryable_for_the_bridges() {
    let wire = format!(
        "data: {}\n\n",
        json!({"type": "response.failed", "response": {"status": "failed",
               "error": {"code": "server_is_overloaded", "message": "busy"}}})
    );
    let transcoded = transcode(&wire).await;

    assert!(matches!(
        upstream_error(&transcoded.chunks[0]["error"]),
        ApiError::ServerOverloaded(..)
    ));
}

#[tokio::test]
async fn rejects_streams_that_end_before_completion() {
    let completed = TEXT
        .find("data: {\"type\":\"response.completed\"")
        .expect("completed");
    let cases = [
        TEXT[..completed].to_owned(),
        format!("{}data: [DONE]\n\n", &TEXT[..completed]),
    ];
    for wire in cases {
        let transcoded = transcode(&wire).await;

        assert_eq!(transcoded.deltas("content"), "pong");
        assert!(transcoded.finish_reasons().is_empty());
        assert!(!transcoded.done);
        assert!(matches!(
            transcoded.error,
            Some(ApiError::InvalidUpstream(_))
        ));
    }
}

#[tokio::test]
async fn rejects_inconsistent_or_malformed_events() {
    let cases = [
        "data: {not json}\n\n".to_owned(),
        format!(
            "data: {}\n\n",
            json!({"type": "response.function_call_arguments.delta", "item_id": "fc_9",
                   "delta": "{}"})
        ),
        format!(
            "data: {}\n\n",
            json!({"type": "response.output_text.delta", "item_id": "msg_1"})
        ),
    ];
    for wire in cases {
        let transcoded = transcode(&wire).await;
        assert!(
            matches!(transcoded.error, Some(ApiError::InvalidUpstream(_))),
            "{wire}"
        );
        assert!(!transcoded.done);
    }
}

#[tokio::test]
async fn preserves_upstream_transport_failures() {
    let first_frame = &TEXT[..TEXT.find("\n\n").expect("frame") + 2];
    let transcoded = transcode_items(vec![
        Ok(Bytes::copy_from_slice(first_frame.as_bytes())),
        Err(ApiError::UpstreamTimeout(UpstreamTimeoutPhase::Inactivity)),
    ])
    .await;

    assert!(matches!(
        transcoded.error,
        Some(ApiError::UpstreamTimeout(UpstreamTimeoutPhase::Inactivity))
    ));
    assert!(!transcoded.done);
}
