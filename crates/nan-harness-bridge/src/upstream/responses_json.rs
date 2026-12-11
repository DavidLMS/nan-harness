//! Translates a non-streaming NaN `/v1/responses` body into a Chat Completions
//! body, and holds the Responses-to-Chat mappings shared with the stream
//! transcoder. NaN's HTTP error bodies already use the Chat error envelope.

use crate::error::ApiError;
use crate::stream_common::upstream_error;
use serde_json::{Value, json};

#[cfg(test)]
mod tests;

pub(crate) fn responses_json_to_chat_json(response: &Value) -> Result<Value, ApiError> {
    match response.get("status").and_then(Value::as_str) {
        Some("completed" | "incomplete") => {}
        Some("failed") => return Err(failure(response)),
        _ => {
            return Err(ApiError::InvalidUpstream(
                "Responses body has no terminal status".to_owned(),
            ));
        }
    }
    let mut content = String::new();
    let mut summaries = Vec::new();
    let mut tool_calls = Vec::new();
    for item in response
        .get("output")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match item.get("type").and_then(Value::as_str) {
            Some("message") => content.push_str(&message_text(item)),
            Some("reasoning") => summaries.extend(summary_texts(item)),
            Some("function_call") => tool_calls.push(tool_call(item)?),
            _ => {}
        }
    }

    let finish_reason = finish_reason(response, !tool_calls.is_empty());
    let mut message = json!({"role": "assistant", "content": content});
    if !summaries.is_empty() {
        message["reasoning_content"] = Value::String(summaries.join(REASONING_SEPARATOR));
    }
    if !tool_calls.is_empty() {
        message["tool_calls"] = Value::Array(tool_calls);
    }
    let mut chat = json!({
        "id": response.get("id").cloned().unwrap_or_default(),
        "object": "chat.completion",
        "created": response.get("created_at").cloned().unwrap_or(json!(0)),
        "model": response.get("model").cloned().unwrap_or_default(),
        "choices": [{"index": 0, "message": message, "finish_reason": finish_reason}],
    });
    if let Some(usage) = response.get("usage").and_then(chat_usage) {
        chat["usage"] = usage;
    }
    Ok(chat)
}

/// Separates reasoning summary parts, which Responses delivers as separate
/// paragraphs while Chat carries one `reasoning_content` string.
pub(super) const REASONING_SEPARATOR: &str = "\n\n";

pub(super) fn finish_reason(response: &Value, has_tool_calls: bool) -> &'static str {
    if response.get("status").and_then(Value::as_str) == Some("incomplete") {
        return match response
            .pointer("/incomplete_details/reason")
            .and_then(Value::as_str)
        {
            Some("content_filter") => "content_filter",
            _ => "length",
        };
    }
    if has_tool_calls { "tool_calls" } else { "stop" }
}

pub(super) fn chat_usage(usage: &Value) -> Option<Value> {
    let input = usage.get("input_tokens")?.as_u64()?;
    let output = usage.get("output_tokens")?.as_u64()?;
    let detail = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);
    Some(json!({
        "prompt_tokens": input,
        "completion_tokens": output,
        "total_tokens": usage
            .get("total_tokens")
            .and_then(Value::as_u64)
            .unwrap_or_else(|| input.saturating_add(output)),
        "prompt_tokens_details": {"cached_tokens": detail("/input_tokens_details/cached_tokens")},
        "completion_tokens_details": {
            "reasoning_tokens": detail("/output_tokens_details/reasoning_tokens")
        },
    }))
}

/// Projects a Responses error onto the Chat error envelope that the bridges'
/// stream parsers already classify (`server_is_overloaded` stays retryable).
pub(super) fn chat_error(error: Option<&Value>) -> Value {
    let error = error.filter(|error| error.is_object());
    let field = |name: &str| {
        error
            .and_then(|error| error.get(name))
            .filter(|value| !value.is_null())
            .cloned()
    };
    json!({"error": {
        "message": field("message").unwrap_or_else(|| json!("NaN Responses request failed")),
        "type": field("type").unwrap_or_else(|| json!("server_error")),
        "code": field("code").unwrap_or(Value::Null),
        "param": field("param").unwrap_or(Value::Null),
    }})
}

pub(super) fn tool_call(item: &Value) -> Result<Value, ApiError> {
    let field = |name: &str| {
        item.get(name).and_then(Value::as_str).ok_or_else(|| {
            ApiError::InvalidUpstream(format!("Responses function call has no string '{name}'"))
        })
    };
    Ok(json!({
        "id": field("call_id")?,
        "type": "function",
        "function": {"name": field("name")?, "arguments": field("arguments")?},
    }))
}

fn failure(response: &Value) -> ApiError {
    upstream_error(&chat_error(response.get("error"))["error"])
}

fn message_text(item: &Value) -> String {
    item.get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|part| match part.get("type").and_then(Value::as_str) {
            Some("output_text") => part.get("text").and_then(Value::as_str),
            Some("refusal") => part.get("refusal").and_then(Value::as_str),
            _ => None,
        })
        .collect()
}

fn summary_texts(item: &Value) -> impl Iterator<Item = String> + '_ {
    item.get("summary")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}
