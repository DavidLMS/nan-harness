//! Translates a Chat Completions request into a NaN `/v1/responses` request.
//!
//! NaN accepts function tools for its GPT models only on `/v1/responses`, so
//! the upstream layer pivots every bridge's Chat request through here. The
//! output is built only from fields with a Responses meaning. Fields that
//! change the requested result but have no Responses equivalent are rejected
//! by name. Every other Chat field is a sampling knob or vendor extension and
//! is dropped: NaN rejects some (`top_p` returns HTTP 400), ignores others
//! (`stop`), and Responses always reports usage (`stream_options`).

use crate::error::ApiError;
use serde_json::{Map, Value, json};

#[cfg(test)]
mod tests;

pub(crate) fn chat_to_responses(chat_body: &Value) -> Result<Value, ApiError> {
    let chat = chat_body
        .as_object()
        .ok_or_else(|| invalid("request body must be a JSON object"))?;
    reject_unsupported_fields(chat)?;
    let model = chat
        .get("model")
        .and_then(Value::as_str)
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| invalid("request requires a non-empty 'model'"))?;
    let messages = chat
        .get("messages")
        .and_then(Value::as_array)
        .filter(|messages| !messages.is_empty())
        .ok_or_else(|| invalid("request requires a non-empty 'messages' array"))?;

    let mut body = Map::from_iter([
        ("model".to_owned(), Value::String(model.to_owned())),
        (
            "input".to_owned(),
            Value::Array(translate_messages(messages)?),
        ),
        (
            "reasoning".to_owned(),
            reasoning(present(chat, "reasoning_effort"))?,
        ),
        // Each request carries its whole conversation; nothing is kept upstream.
        ("store".to_owned(), Value::Bool(false)),
    ]);
    for field in [
        "stream",
        "temperature",
        "parallel_tool_calls",
        "user",
        "metadata",
    ] {
        if let Some(value) = present(chat, field) {
            body.insert(field.to_owned(), value.clone());
        }
    }
    if let Some(limit) =
        present(chat, "max_completion_tokens").or_else(|| present(chat, "max_tokens"))
    {
        body.insert("max_output_tokens".to_owned(), output_limit(limit));
    }
    if let Some(tools) = present(chat, "tools") {
        body.insert("tools".to_owned(), translate_tools(tools)?);
    }
    if let Some(choice) = present(chat, "tool_choice") {
        body.insert("tool_choice".to_owned(), translate_tool_choice(choice)?);
    }
    if let Some(format) = present(chat, "response_format")
        .map(text_format)
        .transpose()?
        .flatten()
    {
        body.insert("text".to_owned(), json!({"format": format}));
    }
    Ok(Value::Object(body))
}

/// NaN silently ignores a `max_output_tokens` below 16 (live probe,
/// 2026-12-11: a limit of 1 returned an unbounded answer, while 16 stopped as
/// `incomplete`). Raise smaller limits to the smallest bound NaN honours.
const MIN_OUTPUT_TOKENS: u64 = 16;

fn output_limit(limit: &Value) -> Value {
    match limit.as_u64() {
        Some(tokens) if tokens < MIN_OUTPUT_TOKENS => Value::from(MIN_OUTPUT_TOKENS),
        _ => limit.clone(),
    }
}

fn reject_unsupported_fields(chat: &Map<String, Value>) -> Result<(), ApiError> {
    if present(chat, "n").is_some_and(|n| n.as_u64() != Some(1)) {
        return Err(unsupported("n", "only one choice can be generated"));
    }
    if present(chat, "logprobs").is_some_and(|logprobs| logprobs != &Value::Bool(false)) {
        return Err(unsupported("logprobs", "log probabilities are unavailable"));
    }
    if present(chat, "top_logprobs").is_some_and(|count| count.as_u64() != Some(0)) {
        return Err(unsupported(
            "top_logprobs",
            "log probabilities are unavailable",
        ));
    }
    for field in ["functions", "function_call"] {
        if present(chat, field).is_some() {
            return Err(unsupported(field, "use 'tools' and 'tool_choice'"));
        }
    }
    if present(chat, "audio").is_some() {
        return Err(unsupported("audio", "audio output is unavailable"));
    }
    Ok(())
}

/// Requests a reasoning summary so reasoning text can stream back as
/// `reasoning_content`. NaN accepts every effort value, including `none` and
/// `max`, so the harness's effort passes through unchanged.
fn reasoning(effort: Option<&Value>) -> Result<Value, ApiError> {
    match effort {
        None => Ok(json!({"summary": "auto"})),
        Some(Value::String(effort)) if effort == "none" => Ok(json!({"effort": "none"})),
        Some(Value::String(effort)) => Ok(json!({"effort": effort, "summary": "auto"})),
        Some(_) => Err(invalid("'reasoning_effort' must be a string")),
    }
}

fn translate_messages(messages: &[Value]) -> Result<Vec<Value>, ApiError> {
    let mut input = Vec::with_capacity(messages.len());
    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("every message requires a string 'role'"))?;
        match role {
            // Developer messages keep each instruction at its conversation
            // position, which a single top-level `instructions` string cannot.
            "system" | "developer" => input.push(input_message("developer", message)?),
            "user" => input.push(input_message("user", message)?),
            "assistant" => translate_assistant(message, &mut input)?,
            "tool" => input.push(function_call_output(message)?),
            other => return Err(invalid(format!("unsupported message role '{other}'"))),
        }
    }
    Ok(input)
}

fn input_message(role: &str, message: &Value) -> Result<Value, ApiError> {
    let content = match message.get("content") {
        Some(Value::String(text)) => vec![json!({"type": "input_text", "text": text})],
        Some(Value::Array(parts)) => parts.iter().map(input_part).collect::<Result<_, _>>()?,
        _ => {
            return Err(invalid(format!(
                "{role} message content must be a string or an array of parts"
            )));
        }
    };
    Ok(json!({"type": "message", "role": role, "content": content}))
}

fn input_part(part: &Value) -> Result<Value, ApiError> {
    match part_type(part)? {
        "text" => Ok(json!({"type": "input_text", "text": part_text(part)?})),
        "image_url" => input_image(part),
        other => Err(invalid(format!(
            "unsupported message content part '{other}'"
        ))),
    }
}

fn input_image(part: &Value) -> Result<Value, ApiError> {
    let (url, detail) = match part.get("image_url") {
        Some(Value::String(url)) => (Some(url.as_str()), None),
        Some(image) => (
            image.get("url").and_then(Value::as_str),
            image.get("detail").and_then(Value::as_str),
        ),
        None => (None, None),
    };
    let url = url.ok_or_else(|| invalid("image_url content part requires a string 'url'"))?;
    Ok(json!({"type": "input_image", "image_url": url, "detail": detail.unwrap_or("auto")}))
}

/// Prior reasoning (`reasoning_content`) is dropped: NaN continues a
/// `store: false` tool conversation correctly without it.
fn translate_assistant(message: &Value, input: &mut Vec<Value>) -> Result<(), ApiError> {
    let content = match message.get("content") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(text)) if text.is_empty() => Vec::new(),
        Some(Value::String(text)) => vec![json!({"type": "output_text", "text": text})],
        Some(Value::Array(parts)) => parts.iter().map(output_part).collect::<Result<_, _>>()?,
        Some(_) => {
            return Err(invalid(
                "assistant message content must be a string, an array of parts or null",
            ));
        }
    };
    if !content.is_empty() {
        input.push(json!({"type": "message", "role": "assistant", "content": content}));
    }
    let calls = match message.get("tool_calls") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(calls)) => calls,
        Some(_) => return Err(invalid("assistant 'tool_calls' must be an array")),
    };
    for call in calls {
        input.push(function_call(call)?);
    }
    Ok(())
}

fn output_part(part: &Value) -> Result<Value, ApiError> {
    match part_type(part)? {
        "text" => Ok(json!({"type": "output_text", "text": part_text(part)?})),
        "refusal" => {
            let refusal = part
                .get("refusal")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("refusal content part requires a string 'refusal'"))?;
            Ok(json!({"type": "refusal", "refusal": refusal}))
        }
        other => Err(invalid(format!(
            "unsupported assistant content part '{other}'"
        ))),
    }
}

fn function_call(call: &Value) -> Result<Value, ApiError> {
    let kind = call
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("function");
    if kind != "function" {
        return Err(invalid(format!("unsupported assistant tool call '{kind}'")));
    }
    let call_id = required_str(call, "id", "assistant tool call")?;
    let function = call.get("function").unwrap_or(&Value::Null);
    let name = required_str(function, "name", "assistant tool call function")?;
    let arguments = function
        .get("arguments")
        .and_then(Value::as_str)
        .unwrap_or("{}");
    Ok(json!({"type": "function_call", "call_id": call_id, "name": name, "arguments": arguments}))
}

fn function_call_output(message: &Value) -> Result<Value, ApiError> {
    let call_id = required_str(message, "tool_call_id", "tool message")?;
    let output = match message.get("content") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|part| match part_type(part)? {
                "text" => part_text(part),
                other => Err(invalid(format!("unsupported tool content part '{other}'"))),
            })
            .collect::<Result<Vec<_>, _>>()?
            .join("\n"),
        Some(_) => return Err(invalid("tool message content must be a string or an array")),
    };
    Ok(json!({"type": "function_call_output", "call_id": call_id, "output": output}))
}

fn translate_tools(tools: &Value) -> Result<Value, ApiError> {
    let tools = tools
        .as_array()
        .ok_or_else(|| invalid("'tools' must be an array"))?;
    tools.iter().map(translate_tool).collect()
}

/// Responses function tools default to `strict: true`, Chat tools to `false`;
/// harness schemas rarely satisfy strict mode, so Chat's default is explicit.
fn translate_tool(tool: &Value) -> Result<Value, ApiError> {
    let kind = tool.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind != "function" {
        return Err(invalid(format!(
            "unsupported tool type '{kind}'; only function tools are available"
        )));
    }
    let function = tool.get("function").unwrap_or(&Value::Null);
    let name = required_str(function, "name", "function tool")?;
    let parameters = function
        .get("parameters")
        .filter(|parameters| !parameters.is_null())
        .cloned()
        .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
    let strict = function
        .get("strict")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut translated = json!({
        "type": "function",
        "name": name,
        "parameters": parameters,
        "strict": strict,
    });
    if let Some(description) = function.get("description").filter(|value| !value.is_null()) {
        translated["description"] = description.clone();
    }
    Ok(translated)
}

fn translate_tool_choice(choice: &Value) -> Result<Value, ApiError> {
    if let Some(mode @ ("auto" | "none" | "required")) = choice.as_str() {
        return Ok(Value::String(mode.to_owned()));
    }
    let name = (choice.get("type").and_then(Value::as_str) == Some("function"))
        .then(|| choice.pointer("/function/name").and_then(Value::as_str))
        .flatten()
        .ok_or_else(|| invalid("'tool_choice' must be auto, none, required or a named function"))?;
    Ok(json!({"type": "function", "name": name}))
}

/// Returns `None` for plain text, which is the Responses default.
fn text_format(format: &Value) -> Result<Option<Value>, ApiError> {
    match format.get("type").and_then(Value::as_str) {
        Some("text") => Ok(None),
        Some("json_object") => Ok(Some(json!({"type": "json_object"}))),
        Some("json_schema") => {
            let schema = format.get("json_schema").unwrap_or(&Value::Null);
            let name = required_str(schema, "name", "response_format json_schema")?;
            let mut translated = json!({"type": "json_schema", "name": name});
            for field in ["schema", "strict", "description"] {
                if let Some(value) = schema.get(field).filter(|value| !value.is_null()) {
                    translated[field] = value.clone();
                }
            }
            Ok(Some(translated))
        }
        _ => Err(invalid(
            "'response_format' must be text, json_object or json_schema",
        )),
    }
}

fn present<'a>(chat: &'a Map<String, Value>, field: &str) -> Option<&'a Value> {
    chat.get(field).filter(|value| !value.is_null())
}

fn part_type(part: &Value) -> Result<&str, ApiError> {
    part.get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("every content part requires a string 'type'"))
}

fn part_text(part: &Value) -> Result<String, ApiError> {
    required_str(part, "text", "text content part").map(str::to_owned)
}

fn required_str<'a>(value: &'a Value, field: &str, owner: &str) -> Result<&'a str, ApiError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(format!("{owner} requires a string '{field}'")))
}

fn unsupported(field: &str, reason: &str) -> ApiError {
    invalid(format!(
        "'{field}' is not supported for models served through the Responses API: {reason}"
    ))
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::InvalidRequest(message.into())
}
