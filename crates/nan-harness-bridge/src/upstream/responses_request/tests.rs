use super::chat_to_responses;
use crate::error::ApiError;
use serde_json::{Value, json};

const MODEL: &str = "gpt-6.1-terra";

fn chat(extra: &Value) -> Value {
    let mut body = json!({
        "model": MODEL,
        "messages": [{"role": "user", "content": "hi"}],
    });
    for (key, value) in extra.as_object().expect("test fields are an object") {
        body[key] = value.clone();
    }
    body
}

fn translate(extra: &Value) -> Value {
    chat_to_responses(&chat(extra)).expect("request should translate")
}

fn rejection(body: &Value) -> String {
    match chat_to_responses(body) {
        Err(ApiError::InvalidRequest(message)) => message,
        other => panic!("expected an invalid request, got {other:?}"),
    }
}

#[test]
fn translates_a_multi_turn_tool_conversation_in_order() {
    let body = chat(&json!({
        "messages": [
            {"role": "system", "content": "Be brief."},
            {"role": "user", "content": "Weather in Madrid and Paris?"},
            {
                "role": "assistant",
                "content": "Checking both.",
                "reasoning_content": "Two cities, two calls.",
                "tool_calls": [
                    {"id": "call_1", "type": "function",
                     "function": {"name": "get_weather", "arguments": "{\"city\":\"Madrid\"}"}},
                    {"id": "call_2", "type": "function",
                     "function": {"name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}}
                ]
            },
            {"role": "tool", "tool_call_id": "call_1", "content": "{\"temp_c\":21}"},
            {"role": "tool", "tool_call_id": "call_2",
             "content": [{"type": "text", "text": "cloudy"}, {"type": "text", "text": "14C"}]},
            {"role": "developer", "content": [{"type": "text", "text": "Answer in Spanish."}]},
            {"role": "assistant", "content": null, "tool_calls": []},
            {"role": "user", "content": "Summarize."}
        ]
    }));

    let translated = chat_to_responses(&body).expect("conversation should translate");

    assert_eq!(
        translated["input"],
        json!([
            {"type": "message", "role": "developer",
             "content": [{"type": "input_text", "text": "Be brief."}]},
            {"type": "message", "role": "user",
             "content": [{"type": "input_text", "text": "Weather in Madrid and Paris?"}]},
            {"type": "message", "role": "assistant",
             "content": [{"type": "output_text", "text": "Checking both."}]},
            {"type": "function_call", "call_id": "call_1", "name": "get_weather",
             "arguments": "{\"city\":\"Madrid\"}"},
            {"type": "function_call", "call_id": "call_2", "name": "get_weather",
             "arguments": "{\"city\":\"Paris\"}"},
            {"type": "function_call_output", "call_id": "call_1", "output": "{\"temp_c\":21}"},
            {"type": "function_call_output", "call_id": "call_2", "output": "cloudy\n14C"},
            {"type": "message", "role": "developer",
             "content": [{"type": "input_text", "text": "Answer in Spanish."}]},
            {"type": "message", "role": "user",
             "content": [{"type": "input_text", "text": "Summarize."}]}
        ])
    );
    assert_eq!(translated["model"], MODEL);
    assert_eq!(translated["store"], false);
}

#[test]
fn translates_text_and_image_parts() {
    let data_url = "data:image/png;base64,iVBORw0KGgo=";
    let translated = translate(&json!({
        "messages": [{"role": "user", "content": [
            {"type": "text", "text": "What colour?"},
            {"type": "image_url", "image_url": {"url": data_url}},
            {"type": "image_url", "image_url": {"url": "https://example.test/a.png", "detail": "low"}},
            {"type": "image_url", "image_url": "https://example.test/b.png"}
        ]}]
    }));

    assert_eq!(
        translated["input"][0]["content"],
        json!([
            {"type": "input_text", "text": "What colour?"},
            {"type": "input_image", "image_url": data_url, "detail": "auto"},
            {"type": "input_image", "image_url": "https://example.test/a.png", "detail": "low"},
            {"type": "input_image", "image_url": "https://example.test/b.png", "detail": "auto"}
        ])
    );
}

#[test]
fn maps_assistant_content_parts_and_refusals() {
    let translated = translate(&json!({
        "messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": [
                {"type": "text", "text": "Part one."},
                {"type": "refusal", "refusal": "Not that."}
            ]},
            {"role": "assistant", "content": ""}
        ]
    }));

    assert_eq!(
        translated["input"][1],
        json!({"type": "message", "role": "assistant", "content": [
            {"type": "output_text", "text": "Part one."},
            {"type": "refusal", "refusal": "Not that."}
        ]})
    );
    assert_eq!(translated["input"].as_array().map(Vec::len), Some(2));
}

#[test]
fn maps_function_tools_with_chat_strictness() {
    let parameters = json!({"type": "object", "properties": {"city": {"type": "string"}}});
    let translated = translate(&json!({
        "tools": [
            {"type": "function", "function": {
                "name": "get_weather", "description": "Weather.", "parameters": parameters}},
            {"type": "function", "function": {
                "name": "strict_tool", "parameters": parameters, "strict": true}},
            {"type": "function", "function": {"name": "no_arguments"}}
        ],
        "parallel_tool_calls": false
    }));

    assert_eq!(
        translated["tools"],
        json!([
            {"type": "function", "name": "get_weather", "description": "Weather.",
             "parameters": parameters, "strict": false},
            {"type": "function", "name": "strict_tool", "parameters": parameters, "strict": true},
            {"type": "function", "name": "no_arguments",
             "parameters": {"type": "object", "properties": {}}, "strict": false}
        ])
    );
    assert_eq!(translated["parallel_tool_calls"], false);
}

#[test]
fn maps_every_tool_choice_form() {
    let cases = [
        (json!("auto"), json!("auto")),
        (json!("none"), json!("none")),
        (json!("required"), json!("required")),
        (
            json!({"type": "function", "function": {"name": "get_weather"}}),
            json!({"type": "function", "name": "get_weather"}),
        ),
    ];
    for (choice, expected) in cases {
        let translated = translate(&json!({"tool_choice": choice}));
        assert_eq!(translated["tool_choice"], expected, "choice {choice}");
    }
}

#[test]
fn maps_generation_limits_and_passthrough_fields() {
    let cases = [
        (json!({"max_tokens": 300}), "max_output_tokens", json!(300)),
        (json!({"max_tokens": 1}), "max_output_tokens", json!(16)),
        (json!({"max_tokens": 16}), "max_output_tokens", json!(16)),
        (
            json!({"max_tokens": 300, "max_completion_tokens": 200}),
            "max_output_tokens",
            json!(200),
        ),
        (json!({"temperature": 0.2}), "temperature", json!(0.2)),
        (json!({"stream": true}), "stream", json!(true)),
        (json!({"user": "user-1"}), "user", json!("user-1")),
        (
            json!({"metadata": {"k": "v"}}),
            "metadata",
            json!({"k": "v"}),
        ),
    ];
    for (fields, key, expected) in cases {
        assert_eq!(translate(&fields)[key], expected, "fields {fields}");
    }
}

#[test]
fn drops_fields_without_a_responses_meaning() {
    let translated = translate(&json!({
        "top_p": 0.5,
        "stop": ["END"],
        "stream_options": {"include_usage": true},
        "seed": 7,
        "frequency_penalty": 0.1,
        "presence_penalty": 0.1,
        "chat_template_kwargs": {"enable_thinking": true},
        "n": 1,
        "logprobs": false,
        "top_logprobs": 0
    }));

    let mut keys = translated
        .as_object()
        .expect("translated request is an object")
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    keys.sort();
    assert_eq!(keys, ["input", "model", "reasoning", "store"]);
}

#[test]
fn passes_reasoning_effort_through_and_requests_a_summary() {
    let cases = [
        (Value::Null, json!({"summary": "auto"})),
        (json!("none"), json!({"effort": "none"})),
        (json!("low"), json!({"effort": "low", "summary": "auto"})),
        (
            json!("xhigh"),
            json!({"effort": "xhigh", "summary": "auto"}),
        ),
        (json!("max"), json!({"effort": "max", "summary": "auto"})),
    ];
    for (effort, expected) in cases {
        let translated = translate(&json!({"reasoning_effort": effort}));
        assert_eq!(translated["reasoning"], expected, "effort {effort}");
    }
}

#[test]
fn maps_response_formats_to_text_formats() {
    let schema = json!({"type": "object", "properties": {"name": {"type": "string"}}});
    let cases = [
        (json!({"type": "text"}), Value::Null),
        (
            json!({"type": "json_object"}),
            json!({"format": {"type": "json_object"}}),
        ),
        (
            json!({"type": "json_schema", "json_schema": {
                "name": "person", "schema": schema, "strict": true}}),
            json!({"format": {"type": "json_schema", "name": "person",
                              "schema": schema, "strict": true}}),
        ),
    ];
    for (format, expected) in cases {
        let translated = translate(&json!({"response_format": format}));
        assert_eq!(translated["text"], expected, "format {format}");
    }
}

#[test]
fn rejects_fields_that_would_change_the_requested_result() {
    let cases = [
        (json!({"n": 2}), "'n'"),
        (json!({"logprobs": true}), "'logprobs'"),
        (json!({"top_logprobs": 3}), "'top_logprobs'"),
        (json!({"functions": []}), "'functions'"),
        (json!({"function_call": "auto"}), "'function_call'"),
        (json!({"audio": {"voice": "alloy"}}), "'audio'"),
    ];
    for (fields, field) in cases {
        let message = rejection(&chat(&fields));
        assert!(message.contains(field), "{message} should name {field}");
    }
}

#[test]
fn rejects_malformed_or_unsupported_shapes() {
    let cases = [
        (json!([]), "JSON object"),
        (
            json!({"messages": [{"role": "user", "content": "hi"}]}),
            "'model'",
        ),
        (json!({"model": MODEL, "messages": []}), "'messages'"),
        (chat(&json!({"messages": [{"content": "hi"}]})), "'role'"),
        (
            chat(&json!({"messages": [{"role": "function", "content": "x"}]})),
            "'function'",
        ),
        (
            chat(&json!({"messages": [{"role": "user"}]})),
            "user message content",
        ),
        (
            chat(&json!({"messages": [{"role": "user", "content": [
                {"type": "input_audio", "input_audio": {}}]}]})),
            "'input_audio'",
        ),
        (
            chat(&json!({"messages": [{"role": "tool", "content": "x"}]})),
            "'tool_call_id'",
        ),
        (
            chat(&json!({"messages": [{"role": "assistant", "tool_calls": [
                {"type": "function", "function": {"name": "f"}}]}]})),
            "'id'",
        ),
        (
            chat(&json!({"tools": [{"type": "custom", "custom": {"name": "patch"}}]})),
            "'custom'",
        ),
        (
            chat(&json!({"tool_choice": {"type": "allowed_tools"}})),
            "'tool_choice'",
        ),
        (
            chat(&json!({"response_format": {"type": "grammar"}})),
            "'response_format'",
        ),
        (chat(&json!({"reasoning_effort": 3})), "'reasoning_effort'"),
    ];
    for (body, expected) in cases {
        let message = rejection(&body);
        assert!(
            message.contains(expected),
            "{message} should mention {expected}"
        );
    }
}
