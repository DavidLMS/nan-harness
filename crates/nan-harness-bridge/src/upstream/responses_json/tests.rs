use super::responses_json_to_chat_json;
use crate::error::ApiError;
use serde_json::{Value, json};

fn fixture(source: &str) -> Value {
    serde_json::from_str(source).expect("fixture is JSON")
}

#[test]
fn translates_parallel_function_calls() {
    let chat = responses_json_to_chat_json(&fixture(include_str!(
        "../responses_fixtures/parallel.json"
    )))
    .expect("completed response should translate");

    assert_eq!(
        chat,
        json!({
            "id": "resp_1",
            "object": "chat.completion",
            "created": 1_796_996_198_u64,
            "model": "gpt-6.1-terra",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [
                        {"id": "call_1", "type": "function",
                         "function": {"name": "get_weather", "arguments": "{\"city\":\"Madrid\"}"}},
                        {"id": "call_2", "type": "function",
                         "function": {"name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}}
                    ]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {
                "prompt_tokens": 57,
                "completion_tokens": 48,
                "total_tokens": 105,
                "prompt_tokens_details": {"cached_tokens": 0},
                "completion_tokens_details": {"reasoning_tokens": 0}
            }
        })
    );
}

#[test]
fn translates_reasoning_summary_and_text() {
    let response = fixture(include_str!("../responses_fixtures/reasoning.json"));
    let chat = responses_json_to_chat_json(&response).expect("completed response");
    let message = &chat["choices"][0]["message"];

    assert_eq!(message["content"], "Hi there, friend!");
    assert_eq!(
        message["reasoning_content"],
        response["output"][0]["summary"][0]["text"]
    );
    assert!(message.get("tool_calls").is_none());
    assert_eq!(chat["choices"][0]["finish_reason"], "stop");
    assert_eq!(
        chat["usage"]["completion_tokens_details"]["reasoning_tokens"],
        36
    );
}

#[test]
fn reports_an_incomplete_response_as_length() {
    let chat = responses_json_to_chat_json(&fixture(include_str!(
        "../responses_fixtures/incomplete.json"
    )))
    .expect("incomplete response is still a result");

    assert_eq!(chat["choices"][0]["finish_reason"], "length");
    assert_eq!(chat["choices"][0]["message"]["content"], "");
    assert!(
        chat["choices"][0]["message"]
            .get("reasoning_content")
            .is_none()
    );
    assert_eq!(chat["usage"]["completion_tokens"], 16);
}

#[test]
fn maps_incomplete_reasons_to_finish_reasons() {
    for (reason, expected) in [
        ("max_output_tokens", "length"),
        ("content_filter", "content_filter"),
    ] {
        let response = json!({"status": "incomplete", "incomplete_details": {"reason": reason},
                              "output": []});
        let chat = responses_json_to_chat_json(&response).expect("incomplete response");
        assert_eq!(chat["choices"][0]["finish_reason"], expected, "{reason}");
    }
}

#[test]
fn turns_failed_or_unfinished_responses_into_errors() {
    let failed = |error: Value| json!({"status": "failed", "error": error, "output": []});
    let message = |error: ApiError| match error {
        ApiError::InvalidUpstream(message) => message,
        other => panic!("expected an invalid upstream error, got {other:?}"),
    };

    let overloaded = responses_json_to_chat_json(&failed(
        json!({"code": "server_is_overloaded", "message": "busy"}),
    ));
    assert!(matches!(overloaded, Err(ApiError::ServerOverloaded(..))));

    let failure = responses_json_to_chat_json(&failed(json!({"code": "500", "message": "boom"})))
        .expect_err("failed response");
    assert_eq!(message(failure), "boom");

    for unfinished in [json!({"status": "in_progress"}), json!({"output": []})] {
        let error = responses_json_to_chat_json(&unfinished).expect_err("no terminal status");
        assert!(message(error).contains("terminal status"));
    }

    let malformed_call = json!({"status": "completed",
                                "output": [{"type": "function_call", "name": "f"}]});
    let error = responses_json_to_chat_json(&malformed_call).expect_err("call without id");
    assert!(message(error).contains("'call_id'"));
}
