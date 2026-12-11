//! Transcodes a NaN `/v1/responses` SSE stream into the Chat Completions
//! chunk stream that every bridge already consumes from NaN.
//!
//! NaN frames each event as `data: {json}` with a `type` field and no
//! `event:` line, then ends with `data: [DONE]`. Event names are read from the
//! JSON, so `event:` lines are tolerated and ignored. Event types without a
//! Chat equivalent (part boundaries, `*.done` text echoes) are skipped.

use super::responses_json::{
    REASONING_SEPARATOR, chat_error, chat_usage, finish_reason, tool_call,
};
use crate::error::ApiError;
use crate::sse_framing::guard;
use crate::timeouts::map_sse_error;
use bytes::Bytes;
use eventsource_stream::Eventsource;
use futures_util::{Stream, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;

#[cfg(test)]
mod tests;

/// Yields Chat chunk frames ending in `data: [DONE]` after a completed or
/// incomplete response. A failed response yields the Chat error chunk and
/// ends without `[DONE]`; a stream that stops before its terminal event ends
/// with an error item rather than a silent success.
pub(crate) fn transcode_responses_sse<S>(source: S) -> impl Stream<Item = Result<Bytes, ApiError>>
where
    S: Stream<Item = Result<Bytes, ApiError>>,
{
    async_stream::stream! {
        let events = guard(source).eventsource();
        futures_util::pin_mut!(events);
        let mut transcoder = Transcoder::default();
        while let Some(event) = events.next().await {
            let translated = event
                .map_err(map_sse_error)
                .and_then(|event| transcoder.on_event(&event.data));
            match translated {
                Ok(chunks) => {
                    for chunk in chunks {
                        yield Ok(sse_data(&chunk.to_string()));
                    }
                }
                Err(error) => {
                    yield Err(error);
                    return;
                }
            }
            match transcoder.outcome {
                Some(Outcome::Completed) => {
                    yield Ok(sse_data("[DONE]"));
                    return;
                }
                Some(Outcome::Failed) => return,
                None => {}
            }
        }
        yield Err(truncated());
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Completed,
    Failed,
}

struct ToolCall {
    index: usize,
    arguments: String,
}

#[derive(Default)]
struct Transcoder {
    id: String,
    model: String,
    created: u64,
    started: bool,
    /// Chat tool-call indexes by Responses output item id, assigned in the
    /// order the function calls appear so parallel calls stay distinct.
    tool_calls: HashMap<String, ToolCall>,
    reasoning_part: Option<(String, u64)>,
    outcome: Option<Outcome>,
}

impl Transcoder {
    fn on_event(&mut self, data: &str) -> Result<Vec<Value>, ApiError> {
        let data = data.trim();
        if data.is_empty() {
            return Ok(Vec::new());
        }
        if data == "[DONE]" {
            return Err(truncated());
        }
        let event: Value = serde_json::from_str(data).map_err(|error| {
            ApiError::InvalidUpstream(format!("invalid streaming JSON: {error}"))
        })?;
        if let Some(response) = event.get("response") {
            self.update_metadata(response);
        }
        let mut chunks = Vec::new();
        match event.get("type").and_then(Value::as_str) {
            Some("response.created") => self.start(&mut chunks),
            Some("response.output_text.delta" | "response.refusal.delta") => {
                let delta = text_delta(&event)?;
                self.push_delta(&mut chunks, &json!({"content": delta}));
            }
            Some("response.reasoning_summary_text.delta") => {
                self.reasoning_delta(&event, "summary_index", &mut chunks)?;
            }
            Some("response.reasoning_text.delta") => {
                self.reasoning_delta(&event, "content_index", &mut chunks)?;
            }
            Some("response.output_item.added") if is_function_call(&event) => {
                self.add_tool_call(&event["item"], &mut chunks)?;
            }
            Some("response.function_call_arguments.delta") => {
                self.arguments_delta(&event, &mut chunks)?;
            }
            Some("response.output_item.done") if is_function_call(&event) => {
                self.finish_tool_call(&event["item"], &mut chunks)?;
            }
            Some("response.completed" | "response.incomplete") => {
                self.complete(&event["response"], &mut chunks);
            }
            Some("response.failed") => self.fail(event.pointer("/response/error"), &mut chunks),
            Some("error") => {
                // The Responses error event carries the error fields beside
                // its own `type`, which must not become the error type.
                let error = event.get("error").cloned().unwrap_or_else(|| {
                    json!({"message": event["message"], "code": event["code"],
                           "param": event["param"]})
                });
                self.fail(Some(&error), &mut chunks);
            }
            None if event.get("error").is_some() => self.fail(event.get("error"), &mut chunks),
            _ => {}
        }
        Ok(chunks)
    }

    fn update_metadata(&mut self, response: &Value) {
        if let Some(id) = response.get("id").and_then(Value::as_str) {
            id.clone_into(&mut self.id);
        }
        if let Some(model) = response.get("model").and_then(Value::as_str) {
            model.clone_into(&mut self.model);
        }
        if let Some(created) = response.get("created_at").and_then(Value::as_u64) {
            self.created = created;
        }
    }

    /// Chat streams open with an assistant role delta before any content.
    fn start(&mut self, chunks: &mut Vec<Value>) {
        if !self.started {
            self.started = true;
            chunks.push(self.chunk(
                &json!([{"index": 0, "delta": {"role": "assistant", "content": ""},
                         "finish_reason": null}]),
            ));
        }
    }

    fn push_delta(&mut self, chunks: &mut Vec<Value>, delta: &Value) {
        self.start(chunks);
        chunks.push(self.chunk(&json!([{"index": 0, "delta": delta, "finish_reason": null}])));
    }

    fn reasoning_delta(
        &mut self,
        event: &Value,
        part_field: &str,
        chunks: &mut Vec<Value>,
    ) -> Result<(), ApiError> {
        let delta = text_delta(event)?;
        let part = (
            item_id(event)?.to_owned(),
            event.get(part_field).and_then(Value::as_u64).unwrap_or(0),
        );
        let separator = match &self.reasoning_part {
            Some(previous) if *previous != part => REASONING_SEPARATOR,
            _ => "",
        };
        self.reasoning_part = Some(part);
        self.push_delta(
            chunks,
            &json!({"reasoning_content": format!("{separator}{delta}")}),
        );
        Ok(())
    }

    fn add_tool_call(&mut self, item: &Value, chunks: &mut Vec<Value>) -> Result<(), ApiError> {
        let id = item_field(item, "id")?;
        let mut call = tool_call(item)?;
        let index = self.tool_calls.len();
        call["index"] = json!(index);
        let arguments = item_field(item, "arguments")?.to_owned();
        self.tool_calls
            .insert(id.to_owned(), ToolCall { index, arguments });
        self.push_delta(chunks, &json!({"tool_calls": [call]}));
        Ok(())
    }

    fn arguments_delta(&mut self, event: &Value, chunks: &mut Vec<Value>) -> Result<(), ApiError> {
        let delta = text_delta(event)?;
        let call = self.tool_calls.get_mut(item_id(event)?).ok_or_else(|| {
            ApiError::InvalidUpstream(
                "function call arguments for an unknown output item".to_owned(),
            )
        })?;
        call.arguments.push_str(delta);
        let index = call.index;
        self.push_delta(
            chunks,
            &json!({"tool_calls": [{"index": index, "function": {"arguments": delta}}]}),
        );
        Ok(())
    }

    /// The completed item carries the full arguments; send any suffix the
    /// deltas did not, so a call is never forwarded with partial arguments.
    fn finish_tool_call(&mut self, item: &Value, chunks: &mut Vec<Value>) -> Result<(), ApiError> {
        let Some(call) = self.tool_calls.get_mut(item_field(item, "id")?) else {
            return self.add_tool_call(item, chunks);
        };
        let complete = item_field(item, "arguments")?;
        let remainder = complete
            .strip_prefix(call.arguments.as_str())
            .ok_or_else(|| {
                ApiError::InvalidUpstream(
                    "streamed function call arguments differ from the completed call".to_owned(),
                )
            })?;
        if remainder.is_empty() {
            return Ok(());
        }
        let delta =
            json!({"tool_calls": [{"index": call.index, "function": {"arguments": remainder}}]});
        complete.clone_into(&mut call.arguments);
        self.push_delta(chunks, &delta);
        Ok(())
    }

    fn complete(&mut self, response: &Value, chunks: &mut Vec<Value>) {
        let finish = finish_reason(response, !self.tool_calls.is_empty());
        self.start(chunks);
        chunks.push(self.chunk(&json!([{"index": 0, "delta": {}, "finish_reason": finish}])));
        if let Some(usage) = response.get("usage").and_then(chat_usage) {
            let mut chunk = self.chunk(&json!([]));
            chunk["usage"] = usage;
            chunks.push(chunk);
        }
        self.outcome = Some(Outcome::Completed);
    }

    fn fail(&mut self, error: Option<&Value>, chunks: &mut Vec<Value>) {
        chunks.push(chat_error(error));
        self.outcome = Some(Outcome::Failed);
    }

    fn chunk(&self, choices: &Value) -> Value {
        json!({
            "id": self.id,
            "object": "chat.completion.chunk",
            "created": self.created,
            "model": self.model,
            "choices": choices,
        })
    }
}

fn is_function_call(event: &Value) -> bool {
    event.pointer("/item/type").and_then(Value::as_str) == Some("function_call")
}

fn text_delta(event: &Value) -> Result<&str, ApiError> {
    item_field(event, "delta")
}

fn item_id(event: &Value) -> Result<&str, ApiError> {
    item_field(event, "item_id")
}

fn item_field<'a>(value: &'a Value, field: &str) -> Result<&'a str, ApiError> {
    value.get(field).and_then(Value::as_str).ok_or_else(|| {
        ApiError::InvalidUpstream(format!("Responses stream event has no string '{field}'"))
    })
}

fn truncated() -> ApiError {
    ApiError::InvalidUpstream("NaN Responses stream ended before the response completed".to_owned())
}

fn sse_data(data: &str) -> Bytes {
    Bytes::from(format!("data: {data}\n\n"))
}
