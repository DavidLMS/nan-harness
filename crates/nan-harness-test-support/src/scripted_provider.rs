mod lifecycle;
mod polling;
mod protocol;
mod responses;
mod state;

pub use lifecycle::{ScriptedProvider, ScriptedProviderError};
pub use responses::{ResponsesFunctionCall, ResponsesHttpError, ResponsesTurn};

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ScriptedToolCall {
    pub name: String,
    pub input: Value,
    pub result_expected: bool,
}

/// How NaN refuses function tools on `/v1/chat/completions` for a Responses-only model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatToolsRule {
    /// Any request with non-empty `tools` is refused.
    Refused,
    /// Refused unless the request sets `reasoning_effort` to `none`.
    RefusedUnlessReasoningEffortNone,
}

#[derive(Debug, Clone)]
struct ResponsesOnlyModel {
    model: String,
    chat_tools: ChatToolsRule,
}

#[derive(Debug, Clone)]
pub struct ProviderScenario {
    pub tool_calls: Vec<ScriptedToolCall>,
    pub final_marker: String,
    poll_exec: bool,
    api_key: Option<String>,
    responses_turns: Vec<ResponsesTurn>,
    responses_only_models: Vec<ResponsesOnlyModel>,
}

impl ProviderScenario {
    #[must_use]
    pub fn inventory(final_marker: impl Into<String>) -> Self {
        Self::sequence([], final_marker)
    }

    #[must_use]
    pub fn tool(
        tool_name: impl Into<String>,
        tool_input: Value,
        final_marker: impl Into<String>,
    ) -> Self {
        Self::sequence(
            [ScriptedToolCall {
                name: tool_name.into(),
                input: tool_input,
                result_expected: true,
            }],
            final_marker,
        )
    }

    /// Read through unified exec, polling only the session returned by that call.
    #[must_use]
    pub fn exec_read(input: Value, final_marker: impl Into<String>) -> Self {
        let mut scenario = Self::tool("exec_command", input, final_marker);
        scenario.poll_exec = true;
        scenario
    }

    #[must_use]
    pub fn sequence(
        tool_calls: impl IntoIterator<Item = ScriptedToolCall>,
        final_marker: impl Into<String>,
    ) -> Self {
        Self {
            tool_calls: tool_calls.into_iter().collect(),
            final_marker: final_marker.into(),
            poll_exec: false,
            api_key: None,
            responses_turns: Vec::new(),
            responses_only_models: Vec::new(),
        }
    }

    /// Serves `/v1/responses` answers from `turns`, one turn per request in order.
    ///
    /// Requests after the last turn receive a plain text answer carrying `final_marker`,
    /// which also marks the exchange as completed. The chat script is unaffected.
    #[must_use]
    pub fn responses(
        turns: impl IntoIterator<Item = ResponsesTurn>,
        final_marker: impl Into<String>,
    ) -> Self {
        let mut scenario = Self::inventory(final_marker);
        scenario.responses_turns = turns.into_iter().collect();
        scenario
    }

    /// Emulates a NaN model that only accepts function tools on `/v1/responses`.
    ///
    /// Such a model refuses chat requests with tools as `chat_tools` describes, and refuses
    /// `top_p` on `/v1/responses`. Models not registered here are unrestricted, so the
    /// restriction is off by default.
    #[must_use]
    pub fn with_responses_only_model(
        mut self,
        model: impl Into<String>,
        chat_tools: ChatToolsRule,
    ) -> Self {
        self.responses_only_models.push(ResponsesOnlyModel {
            model: model.into(),
            chat_tools,
        });
        self
    }

    /// Requires the supplied synthetic bearer credential on chat requests.
    #[must_use]
    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Returns NaN's refusal message when a chat request asks a Responses-only model for tools.
    fn chat_tools_refusal(&self, body: &Value) -> Option<String> {
        let model = body.get("model")?.as_str()?;
        let rule = self.responses_only_model(model)?;
        if !has_function_tools(body) {
            return None;
        }
        match rule.chat_tools {
            ChatToolsRule::Refused => Some(format!(
                "{model} does not support function tools on /v1/chat/completions. Use /v1/responses for tools."
            )),
            ChatToolsRule::RefusedUnlessReasoningEffortNone => {
                (body.get("reasoning_effort").and_then(Value::as_str) != Some("none")).then(|| {
                    format!(
                        "{model} supports function tools on /v1/chat/completions only with reasoning_effort none. Use /v1/responses for tools with reasoning."
                    )
                })
            }
        }
    }

    /// Returns NaN's refusal message when a Responses-only model receives `top_p`.
    fn top_p_refusal(&self, body: &Value) -> Option<String> {
        let model = body.get("model")?.as_str()?;
        let top_p_sent = body.get("top_p").is_some_and(|value| !value.is_null());
        (top_p_sent && self.responses_only_model(model).is_some())
            .then(|| "Unsupported parameter: 'top_p' is not supported with this model.".to_owned())
    }

    fn responses_only_model(&self, model: &str) -> Option<&ResponsesOnlyModel> {
        self.responses_only_models
            .iter()
            .find(|candidate| candidate.model == model)
    }
}

fn has_function_tools(body: &Value) -> bool {
    body.get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| !tools.is_empty())
}
