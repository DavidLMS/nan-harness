use crate::error::{ApiError, BridgeError};
use crate::timeouts::{
    INITIAL_RESPONSE_TIMEOUT, STREAM_INACTIVITY_TIMEOUT, with_initial_response_timeout,
};
use crate::upstream_capture::record_json;
mod attempt;
mod response;
mod responses_json;
mod responses_request;
mod responses_stream;

pub(crate) use attempt::{RetryLease, UpstreamAttempt};
use nan_harness_coordinator::{
    AttemptOutcome, CaptureLeg, CaptureRequest, CaptureSink, CoordinatorClient, EndpointKind,
    RequestLane, RequestPriority,
};
use nan_harness_core::{InferenceApi, SecretValue, known_coding_model};
use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE};
pub(crate) use response::{
    CoordinatedBody, FINAL_ERROR_FALLBACK_MESSAGE, FinalErrorBody, UpstreamResponse,
};
pub(crate) use responses_json::responses_json_to_chat_json;
pub(crate) use responses_request::chat_to_responses;
pub(crate) use responses_stream::transcode_responses_sse;
use serde_json::Value;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const COORDINATOR_WAIT_BUDGET: Duration = Duration::from_hours(1);
const MAX_ATTEMPTS: u8 = 3;

#[derive(Clone)]
pub(crate) struct NanClient {
    client: reqwest::Client,
    chat_endpoint: String,
    responses_endpoint: String,
    api_key: Arc<SecretValue>,
    coordinator: Option<CoordinatorClient>,
    session_budget_enabled: bool,
    capture: CaptureSink,
    next_request_id: Arc<AtomicU64>,
}

#[derive(Clone)]
pub(crate) struct UpstreamCapture {
    handle: Option<CaptureRequest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestCache {
    Default,
    Bypass,
}

struct SendPolicy<'a> {
    api: InferenceApi,
    endpoint_kind: EndpointKind,
    model: Option<&'a str>,
    classification: Option<(RequestLane, RequestPriority)>,
    cache: RequestCache,
    budget: Option<&'a mut SendBudget>,
}

pub(crate) struct SendBudget {
    remaining: usize,
    remaining_retry_wait: Duration,
    remaining_non_rate_limit_wait: Duration,
}

impl SendBudget {
    pub(crate) const fn new(max_sends: usize) -> Self {
        Self {
            remaining: max_sends,
            remaining_retry_wait: Duration::from_mins(2),
            remaining_non_rate_limit_wait: Duration::from_secs(45),
        }
    }

    pub(crate) const fn remaining(&self) -> usize {
        self.remaining
    }

    pub(crate) const fn is_exhausted(&self) -> bool {
        self.remaining == 0
    }

    // Reserve whole pauses, never shorten a provider hint to fit the budget.
    // This budget follows the logical request through semantic recovery; time
    // spent receiving a healthy response does not consume it.
    // Semantic recovery uses the non-429 allowance as well as the total.
    pub(crate) fn reserve_retry_wait(&mut self, delay: Duration) -> bool {
        self.reserve_wait(delay, AttemptOutcome::InvalidResponse)
    }

    fn reserve_wait(&mut self, delay: Duration, outcome: AttemptOutcome) -> bool {
        let Some(remaining) = self.remaining_retry_wait.checked_sub(delay) else {
            return false;
        };
        if outcome != AttemptOutcome::RateLimited {
            let Some(other_remaining) = self.remaining_non_rate_limit_wait.checked_sub(delay)
            else {
                return false;
            };
            self.remaining_non_rate_limit_wait = other_remaining;
        }
        self.remaining_retry_wait = remaining;
        true
    }

    fn consume(&mut self) -> Result<(), ApiError> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or_else(|| ApiError::InvalidUpstream("request send budget exhausted".to_owned()))?;
        Ok(())
    }
}

impl NanClient {
    #[cfg(test)]
    pub(crate) fn new(
        provider_base_url: &str,
        api_key: Arc<SecretValue>,
        launch_id: &str,
    ) -> Result<Self, BridgeError> {
        Self::new_with_budget(provider_base_url, api_key, launch_id, None)
    }

    pub(crate) fn new_with_budget(
        provider_base_url: &str,
        api_key: Arc<SecretValue>,
        launch_id: &str,
        session_max_tokens: Option<u64>,
    ) -> Result<Self, BridgeError> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(STREAM_INACTIVITY_TIMEOUT)
            .build()
            .map_err(BridgeError::BuildClient)?;
        let base_url = provider_base_url.trim_end_matches('/');
        let coordinator = CoordinatorClient::try_new_with_budget(
            provider_base_url,
            &api_key,
            launch_id,
            session_max_tokens,
        )?;
        Ok(Self {
            client,
            chat_endpoint: format!("{base_url}/chat/completions"),
            responses_endpoint: format!("{base_url}/responses"),
            api_key,
            session_budget_enabled: coordinator.is_some() && session_max_tokens.is_some(),
            coordinator,
            capture: CaptureSink::new(launch_id),
            next_request_id: Arc::new(AtomicU64::new(1)),
        })
    }

    pub(crate) const fn has_session_budget(&self) -> bool {
        self.session_budget_enabled
    }

    pub(crate) async fn send(
        &self,
        body: &Value,
        harness_body: &[u8],
    ) -> Result<UpstreamResponse, ApiError> {
        let capture = self.begin_capture(harness_body);
        let model = body.get("model").and_then(Value::as_str);
        let (api, endpoint, body) = self.route(body)?;
        self.send_with_policy(
            endpoint,
            &body,
            SendPolicy {
                api,
                endpoint_kind: EndpointKind::Inference,
                model,
                classification: None,
                cache: RequestCache::Default,
                budget: None,
            },
            &capture,
        )
        .await
    }

    pub(crate) fn begin_capture(&self, harness_body: &[u8]) -> UpstreamCapture {
        let capture = self.capture.begin_request(self.next_request_id());
        if let Some(capture) = &capture {
            capture.record(CaptureLeg::HarnessRequest, harness_body);
        }
        UpstreamCapture { handle: capture }
    }

    pub(crate) async fn send_with_priority(
        &self,
        body: &Value,
        priority: RequestPriority,
        cache: RequestCache,
        capture: &UpstreamCapture,
        budget: &mut SendBudget,
    ) -> Result<UpstreamResponse, ApiError> {
        let model = body.get("model").and_then(Value::as_str);
        let (api, endpoint, body) = self.route(body)?;
        self.send_with_policy(
            endpoint,
            &body,
            SendPolicy {
                api,
                endpoint_kind: EndpointKind::Inference,
                model,
                classification: Some((RequestLane::Inference, priority)),
                cache,
                budget: Some(budget),
            },
            capture,
        )
        .await
    }

    /// Every bridge builds a Chat Completions request. Models that NaN serves
    /// only through `/v1/responses` are translated here, and their response is
    /// transcoded back to Chat by [`UpstreamResponse`].
    fn route<'a>(
        &'a self,
        body: &'a Value,
    ) -> Result<(InferenceApi, &'a str, Cow<'a, Value>), ApiError> {
        let api = inference_api(body.get("model").and_then(Value::as_str));
        let (endpoint, body) = match api {
            InferenceApi::ChatCompletions => (self.chat_endpoint.as_str(), Cow::Borrowed(body)),
            InferenceApi::Responses => (
                self.responses_endpoint.as_str(),
                Cow::Owned(chat_to_responses(body)?),
            ),
        };
        Ok((api, endpoint, body))
    }

    async fn send_with_policy(
        &self,
        endpoint: &str,
        body: &Value,
        policy: SendPolicy<'_>,
        capture: &UpstreamCapture,
    ) -> Result<UpstreamResponse, ApiError> {
        let SendPolicy {
            api,
            endpoint_kind,
            model,
            classification,
            cache,
            budget,
        } = policy;
        let mut local_budget = SendBudget::new(usize::from(MAX_ATTEMPTS));
        let budget = budget.unwrap_or(&mut local_budget);
        let request_id = self.next_request_id();
        let capture_handle = capture.handle.as_ref();
        let mut request_metadata = serde_json::json!({
            "method": "POST",
            "url": endpoint,
            "headers": {
                "accept": "text/event-stream, application/json",
                "content-type": "application/json",
                "authorization": "[REDACTED]",
            }
        });
        if cache == RequestCache::Bypass {
            request_metadata["headers"]["cache-control"] = Value::from("no-cache");
            request_metadata["headers"]["x-request-id"] = Value::from("[GENERATED]");
        }
        record_json(
            capture_handle,
            CaptureLeg::ProviderRequest,
            &request_metadata,
        );
        record_json(capture_handle, CaptureLeg::ProviderRequest, body);
        for attempt in 1..=MAX_ATTEMPTS {
            let mut lease = self
                .acquire_lease(endpoint_kind, model, classification)
                .await?;
            let send_started = Instant::now();
            budget.consume()?;
            let result = self.send_to(endpoint, body, cache, &request_id).await;
            if result.is_ok() {
                lease.headers_received(send_started.elapsed()).await;
            }
            let final_attempt = attempt == MAX_ATTEMPTS || budget.is_exhausted();
            match lease
                .finish_attempt(result, final_attempt, capture_handle, attempt, budget)
                .await
            {
                UpstreamAttempt::Retry => {}
                UpstreamAttempt::Complete(response) => {
                    if !response.status().is_success() {
                        lease.observe(AttemptOutcome::Terminal).await;
                    }
                    return Ok(UpstreamResponse::new(
                        response,
                        lease.into_inner(),
                        capture.handle.clone(),
                        api,
                    ));
                }
                UpstreamAttempt::Failed(error) => {
                    lease.observe_error(&error).await;
                    return Err(error);
                }
            }
        }
        unreachable!("bounded retry loop always returns on its final attempt")
    }

    async fn acquire_lease(
        &self,
        endpoint_kind: EndpointKind,
        model: Option<&str>,
        classification: Option<(RequestLane, RequestPriority)>,
    ) -> Result<RetryLease, ApiError> {
        let Some(coordinator) = &self.coordinator else {
            return Ok(RetryLease::new(None));
        };
        let lease = match classification {
            Some((lane, priority)) => {
                coordinator
                    .acquire_classified(
                        endpoint_kind,
                        model,
                        lane,
                        priority,
                        COORDINATOR_WAIT_BUDGET,
                    )
                    .await
            }
            None => {
                coordinator
                    .acquire(endpoint_kind, model, COORDINATOR_WAIT_BUDGET)
                    .await
            }
        }?;
        Ok(RetryLease::new(lease))
    }

    fn next_request_id(&self) -> String {
        format!(
            "request_{}_{}",
            std::process::id(),
            self.next_request_id.fetch_add(1, Ordering::Relaxed)
        )
    }

    async fn send_to(
        &self,
        endpoint: &str,
        body: &Value,
        cache: RequestCache,
        request_id: &str,
    ) -> Result<reqwest::Response, ApiError> {
        let request = self.api_key.with_secret(|api_key| {
            let request = self
                .client
                .post(endpoint)
                .header(CONTENT_TYPE, "application/json")
                .header(ACCEPT, "text/event-stream, application/json")
                .bearer_auth(api_key)
                .json(body);
            match cache {
                RequestCache::Default => request,
                RequestCache::Bypass => request
                    .header(CACHE_CONTROL, "no-cache")
                    .header("x-request-id", request_id),
            }
        });
        with_initial_response_timeout(request.send(), INITIAL_RESPONSE_TIMEOUT).await
    }
}

/// Selects NaN's endpoint for a model from the bundled catalog, which is also
/// the only source of a launch profile's `inference_api`. Unknown models keep
/// using Chat Completions.
pub(crate) fn inference_api(model: Option<&str>) -> InferenceApi {
    model
        .and_then(known_coding_model)
        .map_or(InferenceApi::ChatCompletions, |metadata| {
            metadata.inference_api
        })
}

impl UpstreamCapture {
    pub(crate) fn handle(&self) -> Option<CaptureRequest> {
        self.handle.clone()
    }
}

#[cfg(test)]
mod retry_tests;
