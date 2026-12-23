//! Hosted renderer experiment with one input owner and no OCR fallback.

use super::{ComposerFailure, Gui};
use crate::provider::{ProviderBoundary, ProviderGate};
use crate::report::{CheckStep, ProbeResult, Reason};
use nan_harness_private_fs::{open_private_new, open_private_read};
use serde::{Deserialize, Serialize};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
    connection_path: std::path::PathBuf,
    owner_pid: u32,
    prompt: &'a str,
    expected_marker: &'a str,
    timeout_ms: u32,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DomAction {
    Ready,
    Submit,
    Retry,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DomPurpose {
    Response,
    Failure,
}

#[derive(Clone, Copy)]
pub(crate) struct DomTurn<'a> {
    pub(crate) prompt: &'a str,
    pub(crate) marker: &'a str,
    pub(crate) action: DomAction,
    pub(crate) purpose: DomPurpose,
}

#[derive(Serialize)]
struct QualificationRequest<'a> {
    #[serde(flatten)]
    request: Request<'a>,
    action: DomAction,
    purpose: DomPurpose,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum DriverError {
    Unclassified,
    InvalidRequest,
    LauncherUnowned,
    EndpointUnowned,
    TargetAmbiguous,
    TargetInvalid,
    ComposerAmbiguous,
    SendUnavailable,
    StaleResponse,
    InputMismatch,
    ResponseTimeout,
    SubmitActionTimeout,
    SubmitActionIntercepted,
    SubmitActionDetached,
    SubmitActionFailed,
    ResponseObservationFailed,
    AttachmentOrActionFailed,
    ReadinessTimeout,
    ReadinessControlChanged,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct EndpointFacts {
    endpoint_owned: bool,
    target_verified: bool,
    attached: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct InputFacts {
    unique_composer: bool,
    input_readback: bool,
    input_submitted: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SubmissionFacts {
    unique_send_control: bool,
    can_send: bool,
    input_cleared: bool,
    send_blocker: Option<SendBlocker>,
    send_mechanism: SendMechanism,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum SendMechanism {
    Pointer,
    SemanticKeyboard,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum SendBlocker {
    Modal,
    Menu,
    Tooltip,
    ComposerDragRegion,
    Other,
    Unmeasured,
    Focus,
    Disabled,
    Inert,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TurnFacts {
    user_turn_observed: bool,
    assistant_turn_count: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RequestFailure {
    Aborted,
    Connection,
    Tls,
    Other,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct NetworkFacts {
    request_failed_count: usize,
    request_failure_category: Option<RequestFailure>,
    api_error_status: Option<u16>,
    api_error_response_count: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResponseFacts {
    response_verified: bool,
    synthetic_text_present: bool,
    #[serde(default)]
    provider_response_verified: bool,
    #[serde(default)]
    provider_generation_count: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetryHitTarget {
    #[serde(rename = "self")]
    Control,
    Composer,
    ErrorCard,
    Menu,
    Modal,
    Other,
    None,
    Unmeasured,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetryHitTag {
    Html,
    Body,
    Button,
    Div,
    Span,
    Svg,
    Other,
    None,
    Unmeasured,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetryHitRegion {
    ThreadViewport,
    PaneOverlay,
    PaneHost,
    NarrowOverlay,
    FloatingPane,
    TreeGroup,
    PanelHeader,
    PanelPageHeader,
    ZoneTabstrip,
    WindowDragHandle,
    GatewayConnecting,
    Onboarding,
    CommandBackdrop,
    DialogOverlay,
    ComposerRoot,
    ComposerDock,
    ComposerDragRegion,
    ComposerBounds,
    ComposerPortal,
    ParticleField,
    ChatDropOverlay,
    TitlebarDrag,
    Dialog,
    Popover,
    Tooltip,
    Other,
    None,
    Unmeasured,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct RetryGeometryFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "retryRectInViewport")]
    rect_in_viewport: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "retryAncestorClipped")]
    ancestor_clipped: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "retryPointerEventsNone")]
    pointer_events_none: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "retryHitTag")]
    hit_tag: Option<RetryHitTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "retryHitRegion")]
    hit_region: Option<RetryHitRegion>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct RetryFocusFacts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryFocusAfterAcquire"
    )]
    after_acquire: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryFocusBeforeAction"
    )]
    before_action: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryButtonConnected"
    )]
    button_connected: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryAncestorHidden"
    )]
    ancestor_hidden: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryAncestorInert"
    )]
    ancestor_inert: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryFieldsetDisabled"
    )]
    fieldset_disabled: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryDocumentFocused"
    )]
    document_focused: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryActiveTag"
    )]
    active_tag: Option<RetryHitTag>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryActiveRegion"
    )]
    active_region: Option<RetryHitRegion>,
}

impl RetryFocusFacts {
    fn complete(&self) -> bool {
        self.after_acquire.is_some()
            && self.before_action.is_some()
            && self.button_connected.is_some()
            && self.ancestor_hidden.is_some()
            && self.ancestor_inert.is_some()
            && self.fieldset_disabled.is_some()
            && self.document_focused.is_some()
            && self.active_tag.is_some()
            && self.active_region.is_some()
    }

    fn verified(&self) -> bool {
        self.after_acquire == Some(true)
            && self.before_action == Some(true)
            && self.button_connected == Some(true)
            && self.ancestor_hidden == Some(false)
            && self.ancestor_inert == Some(false)
            && self.fieldset_disabled == Some(false)
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetrySampleStatus {
    Unmeasured,
    NativeControlInvalid,
    Detached,
    Hidden,
    Disabled,
    Inert,
    ForeignDocument,
    Clipped,
    PointerEventsNone,
    Transformed,
    OutsideViewport,
    NoOwnedPoint,
    Owned,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetryReveal {
    None,
    CommandDismissed,
    OnboardingSkipped,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetryScopeFailure {
    InitialScopeIncomplete,
    InitialScopeInvalid,
    Endpoint,
    RetryCount,
    RetryDisabled,
    RetryMissing,
    RetryChanged,
    UserCount,
    UserText,
    ErrorTurn,
    DocumentChanged,
    PairChanged,
    UserChanged,
    AlertChanged,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetryScopePhase {
    InitialReproof,
    InitialStability,
    Sampling,
    SamplingRemount,
    OnboardingReadiness,
    CommandReadiness,
    FinalReproof,
    FinalRemount,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RetrySubtreeSettlement {
    Completed,
    Rejected,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "keep independent DOM identity observations explicit in the closed diagnostic contract"
)]
struct RetryScopeObservation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_boundary_verified: Option<bool>,
    phase: RetryScopePhase,
    document_same: bool,
    current_pair_present: bool,
    current_pair_same: bool,
    current_pair_connected: bool,
    held_pair_connected: bool,
    current_group_same: bool,
    held_group_connected: bool,
    current_user_same: bool,
    held_user_connected: bool,
    current_alert_same: bool,
    held_alert_connected: bool,
    held_retry_connected: bool,
    current_user_count: u8,
}

impl RetryScopeObservation {
    fn replaced_group(&self) -> bool {
        self.session_boundary_verified == Some(true)
            && self.document_same
            && self.current_pair_present
            && self.current_pair_connected
            && self.current_user_count == 1
            && ![
                self.current_pair_same,
                self.current_group_same,
                self.current_user_same,
                self.current_alert_same,
                self.held_group_connected,
                self.held_pair_connected,
                self.held_user_connected,
                self.held_alert_connected,
                self.held_retry_connected,
            ]
            .into_iter()
            .any(|connected| connected)
    }

    fn valid(&self, failure: Option<&RetryScopeFailure>) -> bool {
        let reason = if !self.document_same {
            RetryScopeFailure::DocumentChanged
        } else if !self.current_pair_same || !self.current_pair_connected {
            RetryScopeFailure::PairChanged
        } else if self.current_user_count != 1
            || !self.current_user_same
            || !self.held_user_connected
        {
            RetryScopeFailure::UserChanged
        } else if !self.current_alert_same || !self.held_alert_connected {
            RetryScopeFailure::AlertChanged
        } else {
            return false;
        };
        failure == Some(&reason)
            && (self.session_boundary_verified != Some(true) || self.document_same)
            && self.current_user_count <= 2
            && (self.current_pair_present
                || !(self.current_pair_same
                    || self.current_pair_connected
                    || self.current_group_same
                    || self.current_user_same
                    || self.current_user_count != 0))
            && (!self.current_pair_same || self.current_pair_connected == self.held_pair_connected)
            && (!self.current_group_same
                || self.current_pair_connected == self.held_group_connected)
            && (!self.current_user_same || self.current_user_count == 1)
            && (!self.current_user_same || self.current_pair_connected == self.held_user_connected)
            && (!(self.current_alert_same && self.current_pair_present)
                || self.current_pair_connected == self.held_alert_connected)
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct RetrySampleFacts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryScopeFailure"
    )]
    scope_failure: Option<RetryScopeFailure>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryScopeObservation"
    )]
    scope_observation: Option<RetryScopeObservation>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retrySubtreeSettlement"
    )]
    subtree_settlement: Option<RetrySubtreeSettlement>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryReveal"
    )]
    reveal: Option<RetryReveal>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retrySampleStatus"
    )]
    status: Option<RetrySampleStatus>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryHitAncestor"
    )]
    hit_ancestor: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryHitSharesTurnPair"
    )]
    hit_shares_turn_pair: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "retryHitContainsComposer"
    )]
    hit_contains_composer: Option<bool>,
}

impl RetrySampleFacts {
    fn complete(&self) -> bool {
        self.reveal.is_some()
            && self.status.is_some()
            && self.hit_ancestor.is_some()
            && self.hit_shares_turn_pair.is_some()
            && self.hit_contains_composer.is_some()
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct QualificationFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error_observed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retry_control: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retry_hit_owned: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retry_hit_owned_points: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retry_point_stable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retry_hit_target: Option<RetryHitTarget>,
    #[serde(flatten)]
    geometry: RetryGeometryFacts,
    #[serde(flatten)]
    focus: RetryFocusFacts,
    #[serde(flatten)]
    sample: RetrySampleFacts,
}

impl QualificationFacts {
    fn pointer_verified(&self) -> bool {
        self.sample.status == Some(RetrySampleStatus::Owned)
            && self.retry_hit_owned == Some(true)
            && self.retry_hit_target == Some(RetryHitTarget::Control)
            && self
                .retry_hit_owned_points
                .is_some_and(|count| (1..=9).contains(&count))
            && self.retry_point_stable == Some(true)
            && self.geometry.rect_in_viewport == Some(true)
            && self.geometry.ancestor_clipped == Some(false)
            && self.geometry.pointer_events_none == Some(false)
    }

    fn retry_verified(&self, mechanism: &SendMechanism) -> bool {
        match mechanism {
            SendMechanism::Pointer => self.pointer_verified(),
            SendMechanism::SemanticKeyboard => self.focus.verified(),
        }
    }

    fn valid_action(
        &self,
        qualification: bool,
        input: &InputFacts,
        submission: &SubmissionFacts,
    ) -> bool {
        matches!(
            (qualification, self.error_observed, self.retry_control),
            (false, None, None) | (true, Some(_), Some(_))
        ) && (!qualification
            || self.retry_hit_owned.is_some()
                && self.retry_hit_owned_points.is_some_and(|count| count <= 9)
                && self.retry_point_stable.is_some()
                && self.geometry.rect_in_viewport.is_some()
                && self.geometry.ancestor_clipped.is_some()
                && self.geometry.pointer_events_none.is_some()
                && self.focus.complete()
                && self.sample.complete())
            && (self.retry_hit_owned != Some(true)
                || self.retry_hit_target == Some(RetryHitTarget::Control))
            && (!qualification
                || !input.input_submitted
                || !matches!(submission.send_mechanism, SendMechanism::Pointer)
                || self.pointer_verified())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum FirstRunPreparation {
    Absent,
    Dismissed,
    Blocked,
    Uncertain,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Facts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider_boundary: Option<ProviderBoundary>,
    schema_version: u8,
    mechanism: String,
    #[serde(flatten)]
    endpoint: EndpointFacts,
    #[serde(flatten)]
    input: InputFacts,
    #[serde(flatten)]
    submission: SubmissionFacts,
    #[serde(flatten)]
    turns: TurnFacts,
    #[serde(flatten)]
    network: NetworkFacts,
    #[serde(flatten)]
    response: ResponseFacts,
    #[serde(flatten)]
    qualification: QualificationFacts,
    error_category: Option<DriverError>,
    playwright_version: Option<String>,
    observed_runtime_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_run_preparation: Option<FirstRunPreparation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    send_focus_attempts: Option<u8>,
}

/// The driver's bounded keyboard Send focus acquisitions per turn.
const SEND_FOCUS_ATTEMPTS: u8 = 3;

impl Facts {
    /// The keyboard Send never held focus after every bounded acquisition, so
    /// the driver refused before pressing Enter. Nothing reached the provider
    /// and no turn appeared; a cleaned session may retry this interaction.
    fn focus_refused_before_dispatch(&self, action: DomAction) -> bool {
        matches!(action, DomAction::Submit)
            && matches!(
                self.submission.send_mechanism,
                SendMechanism::SemanticKeyboard
            )
            && matches!(
                self.error_category,
                Some(DriverError::SubmitActionIntercepted)
            )
            && matches!(self.submission.send_blocker, Some(SendBlocker::Focus))
            && self.send_focus_attempts == Some(SEND_FOCUS_ATTEMPTS)
            && self.endpoint.endpoint_owned
            && self.endpoint.target_verified
            && self.endpoint.attached
            && self.input.unique_composer
            && self.input.input_readback
            && self.submission.unique_send_control
            && self.submission.can_send
            && self.qualification.error_observed == Some(false)
            && self.qualification.retry_control == Some(false)
            && self.turns.assistant_turn_count == 0
            && self
                .provider_boundary
                .as_ref()
                .is_some_and(ProviderBoundary::chat_untouched)
            && ![
                self.input.input_submitted,
                self.submission.input_cleared,
                self.turns.user_turn_observed,
                self.response.response_verified,
                self.response.provider_response_verified,
            ]
            .into_iter()
            .any(|evidence| evidence)
    }
}

const DOM_FACT_KEYS: &[&str] = &[
    "schemaVersion",
    "mechanism",
    "endpointOwned",
    "targetVerified",
    "attached",
    "uniqueComposer",
    "inputReadback",
    "inputSubmitted",
    "responseVerified",
    "syntheticTextPresent",
    "errorCategory",
    "playwrightVersion",
    "observedRuntimeVersion",
    "providerResponseVerified",
    "providerGenerationCount",
    "inputCleared",
    "userTurnObserved",
    "assistantTurnCount",
    "uniqueSendControl",
    "canSend",
    "sendBlocker",
    "sendMechanism",
    "requestFailedCount",
    "requestFailureCategory",
    "apiErrorStatus",
    "apiErrorResponseCount",
];

const DOM_QUALIFICATION_KEYS: &[&str] = &[
    "errorObserved",
    "retryControl",
    "retryHitOwned",
    "retryHitOwnedPoints",
    "retryPointStable",
    "retrySampleStatus",
    "retryReveal",
    "retryHitAncestor",
    "retryHitSharesTurnPair",
    "retryHitContainsComposer",
    "retryHitTarget",
    "retryRectInViewport",
    "retryAncestorClipped",
    "retryPointerEventsNone",
    "retryHitTag",
    "retryHitRegion",
    "retryFocusAfterAcquire",
    "retryFocusBeforeAction",
    "retryButtonConnected",
    "retryAncestorHidden",
    "retryAncestorInert",
    "retryFieldsetDisabled",
    "retryDocumentFocused",
    "retryActiveTag",
    "retryActiveRegion",
];

const DOM_OPTIONAL_SCOPE_KEYS: &[&str] = &[
    "providerBoundary",
    "retryScopeFailure",
    "retryScopeObservation",
    "retrySubtreeSettlement",
    "firstRunPreparation",
    "sendFocusAttempts",
];

// Check the closed wire envelope before Serde can normalize optional enums.
fn valid_fact_keys(
    object: &serde_json::Map<String, serde_json::Value>,
    qualification: bool,
) -> bool {
    let extra = if qualification {
        DOM_QUALIFICATION_KEYS.len()
    } else {
        0
    };
    let count = (24 + extra)..=(26 + extra);
    let optional_scope = DOM_OPTIONAL_SCOPE_KEYS
        .iter()
        .filter(|key| object.contains_key(**key))
        .count();
    if (!qualification && optional_scope != 0)
        || object.get("firstRunPreparation").is_some_and(|value| {
            value.as_str().is_none_or(|value| {
                !["absent", "dismissed", "blocked", "uncertain"].contains(&value)
            })
        })
        || [
            "retryScopeObservation",
            "retrySubtreeSettlement",
            "providerBoundary",
            "sendFocusAttempts",
        ]
        .iter()
        .any(|key| object.get(*key).is_some_and(serde_json::Value::is_null))
        || object
            .get("retryScopeObservation")
            .and_then(|value| value.get("sessionBoundaryVerified"))
            .is_some_and(|value| !value.is_boolean())
        || !count.contains(&(object.len() - optional_scope))
        || object.keys().any(|key| {
            !DOM_FACT_KEYS.contains(&key.as_str())
                && !DOM_QUALIFICATION_KEYS.contains(&key.as_str())
                && !DOM_OPTIONAL_SCOPE_KEYS.contains(&key.as_str())
        })
    {
        return false;
    }
    if DOM_QUALIFICATION_KEYS
        .iter()
        .any(|key| qualification != object.contains_key(*key))
    {
        return false;
    }
    true
}

fn read_facts(path: &Path, qualification: bool) -> Result<Facts, Reason> {
    let mut bytes = Vec::new();
    open_private_read(path)
        .and_then(|(file, _)| file.take(8193).read_to_end(&mut bytes))
        .map_err(|_| Reason::IsolationUnavailable)?;
    if bytes.len() > 8192 {
        return Err(Reason::IsolationUnavailable);
    }
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| Reason::IsolationUnavailable)?;
    let object = value.as_object().ok_or(Reason::IsolationUnavailable)?;
    if !valid_fact_keys(object, qualification) {
        return Err(Reason::IsolationUnavailable);
    }
    let facts: Facts = serde_json::from_value(value).map_err(|_| Reason::IsolationUnavailable)?;
    let version = |value: &Option<String>| {
        value.as_ref().is_none_or(|value| {
            !value.is_empty()
                && value.len() <= 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".- ".contains(&byte))
        })
    };
    if facts.schema_version != 1
        || facts
            .provider_boundary
            .as_ref()
            .is_some_and(|boundary| !boundary.valid())
        || matches!(
            facts.first_run_preparation,
            Some(FirstRunPreparation::Blocked | FirstRunPreparation::Uncertain)
        ) && facts.input.input_submitted
        || facts.send_focus_attempts.is_some_and(|attempts| {
            !(1..=SEND_FOCUS_ATTEMPTS).contains(&attempts)
                || !matches!(
                    facts.submission.send_mechanism,
                    SendMechanism::SemanticKeyboard
                )
        })
        || facts.mechanism
            != if qualification {
                "hermes-renderer-qualification"
            } else {
                "hermes-playwright-dom"
            }
        || !facts
            .qualification
            .valid_action(qualification, &facts.input, &facts.submission)
        || facts
            .qualification
            .sample
            .scope_observation
            .as_ref()
            .is_some_and(|value| !value.valid(facts.qualification.sample.scope_failure.as_ref()))
        || !version(&facts.playwright_version)
        || !version(&facts.observed_runtime_version)
        || facts.turns.assistant_turn_count > 4096
        || facts.network.request_failed_count > 4096
        || facts.network.api_error_response_count > 4096
        || facts
            .network
            .api_error_status
            .is_some_and(|status| !(400..=599).contains(&status))
        || facts.input.input_submitted
            && !(facts.endpoint.endpoint_owned
                && facts.endpoint.target_verified
                && facts.endpoint.attached
                && facts.input.unique_composer
                && facts.input.input_readback
                && ((facts.submission.unique_send_control && facts.submission.can_send)
                    || qualification && facts.qualification.retry_control == Some(true))
                && facts.submission.send_blocker.is_none())
        || facts.response.response_verified
            && !(facts.endpoint.endpoint_owned
                && facts.endpoint.target_verified
                && facts.endpoint.attached
                && facts.input.unique_composer
                && facts.input.input_readback
                && facts.input.input_submitted
                && facts.response.synthetic_text_present
                && facts.error_category.is_none())
    {
        return Err(Reason::IsolationUnavailable);
    }
    Ok(facts)
}

pub(crate) struct RendererSession<'a> {
    process: &'a mut crate::process::ProbeProcess,
    directory: &'a Path,
    owner: u32,
    readiness_deadline: Instant,
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    codex_profile: Option<&'a crate::probe::FreshCodexProfile>,
}

// A passive inventory must finish successfully before a turn controller can
// borrow its binding. The auxiliary page is allowed only for the Codex adapter.
fn inventory_receipt_valid(value: &serde_json::Value, codex: bool) -> bool {
    value["schemaVersion"] == 1
        && value["mechanism"] == "renderer-inventory"
        && value["observerStage"] == "complete"
        && value.get("errorCategory") == Some(&serde_json::Value::Null)
        && value["endpointOwned"] == true
        && value["launcherOwned"] == true
        && value["attached"] == true
        && (value["pageCount"] == 1
            || (codex
                && value["pageCount"] == 2
                && value["codexSession"]["pageCount"] == 2
                && value["codexSession"]["bindingVerified"] == true
                && value["codexSession"]["auxiliaryInert"] == true
                && value["codexSession"]["codingComposerReady"] == true))
}

fn renderer_guard(
    process: &mut impl crate::process::Observation,
    owner: u32,
) -> Result<(), Reason> {
    if process.id() != Some(owner) {
        return Err(Reason::IsolationUnavailable);
    }
    if process
        .try_wait()
        .map_err(|_| Reason::ActionUnsupported)?
        .is_some()
    {
        return Err(Reason::ApplicationExited);
    }
    Ok(())
}

impl<'a> RendererSession<'a> {
    pub(crate) fn new(
        process: &'a mut crate::process::ProbeProcess,
        directory: &'a Path,
    ) -> Result<Self, Reason> {
        let owner = process.id().ok_or(Reason::ApplicationExited)?;
        renderer_guard(process, owner)?;
        Ok(Self {
            process,
            directory,
            owner,
            readiness_deadline: Instant::now() + Duration::from_secs(125),
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            codex_profile: None,
        })
    }

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    pub(crate) fn bind_codex_profile(
        &mut self,
        profile: Option<&'a crate::probe::FreshCodexProfile>,
    ) {
        self.codex_profile = profile;
    }

    // A renderer operation borrows both the original process and profile custody.
    fn guard(&mut self) -> Result<(), Reason> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self
            .codex_profile
            .is_some_and(|profile| !profile.verifies_owned(self.readiness_deadline))
        {
            return Err(self.inventory_failure("profile-custody", Reason::IsolationUnavailable));
        }
        renderer_guard(self.process, self.owner)
            .map_err(|reason| self.inventory_failure("process-custody", reason))
    }

    fn inventory_failure(&self, stage: &str, reason: Reason) -> Reason {
        let value = serde_json::json!({"schemaVersion":1,
            "mechanism":"renderer-inventory-failure", "diagnosticsOnly":true,
            "stage":stage, "reason":reason});
        // First failure at each boundary is sufficient. Diagnostic I/O cannot
        // replace the original failure or grant authority to continue.
        let _ = open_private_new(
            &self
                .directory
                .join(format!("renderer-failure-{}-{stage}.json", self.owner)),
        )
        .and_then(|mut file| file.write_all(value.to_string().as_bytes()));
        reason
    }

    pub(crate) fn prepare_hermes_profile(&mut self, workspace: &Path) -> Result<(), Reason> {
        crate::probe::hermes_readiness::prepare(workspace, self.readiness_deadline, || self.guard())
    }

    pub(crate) fn inventory(&mut self) -> Result<(), Reason> {
        self.inventory_request(None, None)
    }

    pub(crate) fn inventory_with_workspace(&mut self, workspace: &Path) -> Result<(), Reason> {
        let canonical = workspace
            .canonicalize()
            .map_err(|_| Reason::IsolationUnavailable)?;
        if !workspace.is_absolute() || workspace.is_symlink() || !canonical.is_dir() {
            return Err(Reason::IsolationUnavailable);
        }
        self.inventory_request(Some(&canonical), None)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn inventory_with_native_activation(
        &mut self,
        workspace: &Path,
        executable: &Path,
    ) -> Result<(), Reason> {
        if inventory_driver_limit() != Duration::from_secs(105) {
            return self.inventory_with_workspace(workspace);
        }
        let canonical = workspace
            .canonicalize()
            .map_err(|_| Reason::IsolationUnavailable)?;
        let executable = executable
            .canonicalize()
            .map_err(|_| Reason::IsolationUnavailable)?;
        if !workspace.is_absolute()
            || workspace.is_symlink()
            || !canonical.is_dir()
            || !executable.is_file()
        {
            return Err(Reason::IsolationUnavailable);
        }
        self.inventory_request(Some(&canonical), Some(&executable))
    }

    fn inventory_request(
        &mut self,
        workspace: Option<&Path>,
        executable: Option<&Path>,
    ) -> Result<(), Reason> {
        let directory = self.directory;
        let owner = self.owner;
        self.guard()?;
        let driver = std::env::var_os("NANH_DESKTOP_RENDERER_DRIVER")
            .map(std::path::PathBuf::from)
            .ok_or(Reason::IsolationUnavailable)?;
        if !driver.is_absolute() || !driver.is_file() || driver.is_symlink() {
            return Err(Reason::IsolationUnavailable);
        }
        let native = executable
            .map(|_| crate::native::Native::new())
            .transpose()?;
        let request_path = directory.join(format!("renderer-inventory-{owner}.private"));
        let output_path = directory.join(format!("renderer-inventory-{owner}.json"));
        let mut request = serde_json::json!({"ownerPid": owner, "connectionPath": directory.join(format!("connection-{owner}.json"))});
        if let Some(workspace) = workspace {
            request["ownedWorkspace"] = serde_json::json!(workspace);
        }
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        #[cfg(not(windows))]
        if let Some(profile) = self.codex_profile {
            request["codexProfileLoan"] = profile.private_request(self.readiness_deadline)?;
        }
        #[cfg(windows)]
        if let Some(profile) = self.codex_profile {
            if !profile.prepared_for_renderer(self.readiness_deadline) {
                return Err(Reason::IsolationUnavailable);
            }
            request["codexProfileIsolation"] = serde_json::json!("prepared-windows");
            request["inventoryDeadlineUnixMs"] = serde_json::json!(inventory_deadline_unix_ms(
                self.readiness_deadline,
                Instant::now(),
                std::time::SystemTime::now(),
            )?);
        }
        #[cfg(target_os = "macos")]
        if let (Some(executable), Some(native)) = (executable, native.as_ref()) {
            let ticks = nix::time::clock_gettime(nix::time::ClockId::CLOCK_MONOTONIC)
                .map_err(|_| Reason::IsolationUnavailable)?;
            let cutoff = u64::try_from(ticks.tv_sec())
                .ok()
                .and_then(|seconds| seconds.checked_mul(1_000_000_000))
                .and_then(|value| {
                    u64::try_from(ticks.tv_nsec())
                        .ok()
                        .and_then(|nanos| value.checked_add(nanos))
                })
                .and_then(|value| value.checked_add(105_000_000_000))
                .ok_or(Reason::IsolationUnavailable)?;
            let helper = native
                .executable()
                .canonicalize()
                .map_err(|_| Reason::IsolationUnavailable)?;
            request["nativeActivation"] = serde_json::json!({
                "helper": helper, "executable": executable, "cutoffNanos": cutoff.to_string()
            });
        }
        open_private_new(&request_path)
            .and_then(|mut file| file.write_all(request.to_string().as_bytes()))
            .map_err(|_| Reason::IsolationUnavailable)?;
        let outcome = run_driver(
            &driver,
            &request_path,
            &output_path,
            false,
            inventory_driver_limit(),
            || self.guard(),
        );
        std::fs::remove_file(request_path)
            .map_err(|_| self.inventory_failure("request-removal", Reason::IsolationUnavailable))?;
        drop(native);
        outcome.map_err(|reason| self.inventory_failure("driver", reason))?;
        self.guard()?;
        let mut bytes = Vec::new();
        open_private_read(&output_path)
            .and_then(|(file, _)| file.take(8193).read_to_end(&mut bytes))
            .map_err(|_| self.inventory_failure("receipt-read", Reason::IsolationUnavailable))?;
        if bytes.len() > 8192 {
            return Err(self.inventory_failure("receipt-size", Reason::IsolationUnavailable));
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| self.inventory_failure("receipt-json", Reason::IsolationUnavailable))?;
        if !inventory_receipt_valid(
            &value,
            std::env::var("NANH_DESKTOP_RENDERER_APP").as_deref() == Ok("chatgpt-desktop"),
        ) {
            return Err(Reason::ActionUnsupported);
        }
        Ok(())
    }

    pub(crate) fn turn(
        &mut self,
        turn: DomTurn<'_>,
        provider: &ProviderGate,
    ) -> Result<(), Reason> {
        self.guard()?;
        let directory = self.directory;
        let owner = self.owner;
        let driver = std::env::var_os("FEASIBILITY_HERMES_DOM_DRIVER")
            .map(std::path::PathBuf::from)
            .ok_or(Reason::IsolationUnavailable)?;
        if !driver.is_absolute()
            || !std::fs::symlink_metadata(&driver)
                .is_ok_and(|metadata| metadata.file_type().is_file())
        {
            return Err(Reason::IsolationUnavailable);
        }
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|_| Reason::IsolationUnavailable)?;
        let stem = format!("qualification-{owner}-{}", u64::from_le_bytes(nonce));
        let request_path = directory.join(format!("{stem}.private"));
        let output_path = directory.join(format!("{stem}.json"));
        let (request_ms, process_limit) = qualification_timing(
            matches!(turn.action, DomAction::Ready) && crate::probe::hermes_readiness::enabled(),
            self.readiness_deadline,
        )?;
        let request = QualificationRequest {
            request: Request {
                connection_path: directory.join(format!("connection-{owner}.json")),
                owner_pid: owner,
                prompt: turn.prompt,
                expected_marker: turn.marker,
                timeout_ms: request_ms,
            },
            action: turn.action,
            purpose: turn.purpose,
        };
        let bytes = serde_json::to_vec(&request).map_err(|_| Reason::IsolationUnavailable)?;
        open_private_new(&request_path)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|_| Reason::IsolationUnavailable)?;
        let outcome = run_driver(
            &driver,
            &request_path,
            &output_path,
            true,
            process_limit,
            || self.guard(),
        );
        std::fs::remove_file(&request_path).map_err(|_| Reason::IsolationUnavailable)?;
        // Failed actions still retain independent provider evidence. This is
        // observation only and never grants a second submission.
        let mut facts = match read_facts(&output_path, true) {
            Ok(facts) => facts,
            Err(reason) => return Err(outcome.err().unwrap_or(reason)),
        };
        facts.provider_boundary = Some(provider.boundary());
        facts.response.provider_response_verified = provider.fixture_response_verified();
        facts.response.provider_generation_count =
            Some(provider.generation_count()).filter(|count| *count <= 4096);
        let bytes = serde_json::to_vec(&facts).map_err(|_| Reason::IsolationUnavailable)?;
        let final_path = output_path.with_extension("closed");
        open_private_new(&final_path)
            .and_then(|mut file| file.write_all(&bytes))
            .and_then(|()| std::fs::rename(final_path, &output_path))
            .map_err(|_| Reason::IsolationUnavailable)?;
        outcome?;
        if matches!(turn.action, DomAction::Ready) {
            return readiness_result(&facts);
        }
        submission_result(&facts, turn.action, turn.purpose)?;
        match turn.purpose {
            DomPurpose::Failure
                if facts.qualification.error_observed == Some(true)
                    && facts.qualification.retry_control == Some(true)
                    && provider.failure_observed() =>
            {
                Ok(())
            }
            DomPurpose::Response
                if facts.response.response_verified && provider.fixture_response_verified() =>
            {
                Ok(())
            }
            _ => Err(Reason::ResponseMismatch),
        }
    }
}

fn submission_result(facts: &Facts, action: DomAction, purpose: DomPurpose) -> Result<(), Reason> {
    let sample = &facts.qualification.sample;
    // No replacement target is adopted. A complete cleaned session can retry
    // this pre-dispatch selector loss; submitted response mismatches cannot.
    let replaced = matches!((action, purpose), (DomAction::Retry, DomPurpose::Response))
        && !facts.input.input_submitted
        && facts.endpoint.endpoint_owned
        && facts.endpoint.target_verified
        && facts.endpoint.attached
        && facts.input.unique_composer
        && facts.input.input_readback
        && facts.qualification.error_observed == Some(true)
        && facts.qualification.retry_control == Some(true)
        && !facts.response.response_verified
        && !facts.response.provider_response_verified
        && matches!(facts.error_category, Some(DriverError::SendUnavailable))
        && sample.scope_failure == Some(RetryScopeFailure::PairChanged)
        && matches!(
            sample.subtree_settlement,
            None | Some(RetrySubtreeSettlement::Rejected)
        )
        && sample
            .scope_observation
            .as_ref()
            .is_some_and(RetryScopeObservation::replaced_group);
    if replaced {
        return Err(Reason::SelectorNotMatched);
    }
    if facts.focus_refused_before_dispatch(action) {
        return Err(Reason::FocusChanged);
    }
    if !facts.input.input_submitted
        || facts.error_category.is_some()
        || matches!(action, DomAction::Retry)
            && !facts
                .qualification
                .retry_verified(&facts.submission.send_mechanism)
    {
        return Err(Reason::ResponseMismatch);
    }
    Ok(())
}

fn readiness_result(facts: &Facts) -> Result<(), Reason> {
    if !facts.endpoint.endpoint_owned
        || !facts.endpoint.target_verified
        || !facts.endpoint.attached
        || facts.input.input_submitted
    {
        return Err(Reason::IsolationUnavailable);
    }
    match facts.error_category {
        None => Ok(()),
        Some(DriverError::ReadinessTimeout) => Err(Reason::Timeout),
        Some(DriverError::ReadinessControlChanged) => Err(Reason::SelectorNotMatched),
        _ => Err(Reason::IsolationUnavailable),
    }
}

fn inventory_driver_limit() -> Duration {
    inventory_driver_limit_for(std::env::consts::OS, |key| std::env::var(key).ok())
}

fn inventory_driver_limit_for(
    platform: &str,
    environment: impl Fn(&str) -> Option<String>,
) -> Duration {
    let runner = match platform {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        _ => return Duration::from_secs(35),
    };
    let public_setup_trial = [
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
        ("RUNNER_OS", runner),
        ("NANH_DESKTOP_RENDERER_APP", "chatgpt-desktop"),
        ("NANH_CODEX_PUBLIC_ONBOARDING", "engineering"),
    ]
    .into_iter()
    .all(|(key, expected)| environment(key).as_deref() == Some(expected));
    // Windows cold setup retains slower native ownership checks across every
    // action. Allocate its 120s clock once; the parent adds teardown headroom.
    Duration::from_secs(if public_setup_trial {
        match platform {
            "windows" => 135,
            "macos" => 105,
            _ => 75,
        }
    } else {
        35
    })
}

impl Gui {
    pub(crate) fn inventory_renderer(
        &self,
        directory: &Path,
        owner: u32,
        composer_observations: &mut Vec<ComposerFailure>,
    ) -> Result<(), Reason> {
        self.observe_hosted_startup(composer_observations)?;
        if std::env::var("NANH_DESKTOP_QUALIFICATION_MODE").as_deref() == Ok("startup-baseline") {
            let count = |selector: &str| {
                self.app.as_ref().and_then(|app| {
                    app.locator(selector)
                        .elements()
                        .ok()
                        .and_then(|elements| (elements.len() <= 4096).then_some(elements.len()))
                })
            };
            let inventory = serde_json::json!({"appPresent": self.app.is_some(),
                "editableCount": count("text_area[visible=\"true\"][editable=\"true\"], text_field[visible=\"true\"][editable=\"true\"]"),
                "retryCount": count("button[visible=\"true\"][name=\"Retry\"], button[visible=\"true\"][name=\"Try again\"]"),
                "loginCount": count("button[visible=\"true\"][name=\"Sign in\"], button[visible=\"true\"][name=\"Log in\"]")});
            let composer_inventory = self.claude_composer_inventory();
            // The first guard proved the scope for these passive source counts.
            // Preserve this diagnostic even if the final guard rejects a later
            // window change; recording never authorizes input or acceptance.
            if let Some(counts) = composer_inventory {
                super::claude_native_probe::record(directory, owner, &counts);
            }
            #[cfg(target_os = "linux")]
            self.record_linux_classic_visibility(directory, owner);
            self.observe_hosted_startup(composer_observations)?;
            #[cfg(windows)]
            self.record_claude_windows_uia(directory);
            #[cfg(target_os = "macos")]
            self.claude_chat_navigation(directory, owner, composer_observations)?;
            let value = serde_json::json!({"schemaVersion":1, "mechanism":"renderer-startup-baseline", "diagnosticsOnly":true, "windowAcquired":true, "rendererInstrumented":false, "accessibilityInventory": inventory});
            open_private_new(&directory.join(format!("baseline-{owner}.json")))
                .and_then(|mut file| file.write_all(value.to_string().as_bytes()))
                .map_err(|_| Reason::IsolationUnavailable)?;
            return Err(Reason::ActionUnsupported);
        }
        let driver = std::env::var_os("NANH_DESKTOP_RENDERER_DRIVER")
            .map(std::path::PathBuf::from)
            .ok_or(Reason::IsolationUnavailable)?;
        if !driver.is_absolute() || !driver.is_file() || driver.is_symlink() {
            return Err(Reason::IsolationUnavailable);
        }
        let request_path = directory.join(format!("renderer-inventory-{owner}.private"));
        let output_path = directory.join(format!("renderer-inventory-{owner}.json"));
        let request = serde_json::json!({"ownerPid": owner,
            "connectionPath": directory.join(format!("connection-{owner}.json"))});
        open_private_new(&request_path)
            .and_then(|mut file| file.write_all(request.to_string().as_bytes()))
            .map_err(|_| Reason::IsolationUnavailable)?;
        let outcome = self.run_dom_driver(&driver, &request_path, &output_path, false);
        std::fs::remove_file(request_path).map_err(|_| Reason::IsolationUnavailable)?;
        outcome?;
        // An inventory can never satisfy input, response, tool or recovery acceptance.
        Err(Reason::ActionUnsupported)
    }

    pub(crate) fn probe_dom(
        &self,
        directory: &Path,
        owner: u32,
        marker: &str,
        result: &mut ProbeResult,
        provider: &ProviderGate,
    ) -> Result<(), Reason> {
        if self.kind == nan_harness_core::DesktopHarnessKind::ChatGpt {
            return self.probe_codex_dom(directory, owner, marker, result, provider);
        }
        // DOM targets are owned through native window and socket ancestry proofs.
        // Requiring an AX foreground provider would defeat this renderer adapter.
        self.visual.guard()?;
        let driver = std::env::var_os("FEASIBILITY_HERMES_DOM_DRIVER")
            .map(std::path::PathBuf::from)
            .ok_or(Reason::IsolationUnavailable)?;
        if !driver.is_absolute()
            || !std::fs::symlink_metadata(&driver)
                .is_ok_and(|metadata| metadata.file_type().is_file())
        {
            return Err(Reason::IsolationUnavailable);
        }
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|_| Reason::IsolationUnavailable)?;
        let stem = format!("{owner}-{}", u64::from_le_bytes(nonce));
        let request_path = directory.join(format!("request-{stem}.private"));
        let output_path = directory.join(format!("dom-{stem}.json"));
        let request = Request {
            connection_path: directory.join(format!("connection-{owner}.json")),
            owner_pid: owner,
            prompt: "Check this connection",
            expected_marker: marker,
            timeout_ms: 30_000,
        };
        let bytes = serde_json::to_vec(&request).map_err(|_| Reason::IsolationUnavailable)?;
        open_private_new(&request_path)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|_| Reason::IsolationUnavailable)?;
        let outcome = self.run_dom_driver(&driver, &request_path, &output_path, false);
        std::fs::remove_file(&request_path).map_err(|_| Reason::IsolationUnavailable)?;
        outcome?;
        let mut facts = read_facts(&output_path, false)?;
        facts.response.provider_response_verified = provider.fixture_response_verified();
        facts.response.provider_generation_count =
            Some(provider.generation_count()).filter(|count| *count <= 4096);
        let bytes = serde_json::to_vec(&facts).map_err(|_| Reason::IsolationUnavailable)?;
        let final_path = output_path.with_extension("closed");
        open_private_new(&final_path)
            .and_then(|mut file| file.write_all(&bytes))
            .and_then(|()| std::fs::rename(final_path, &output_path))
            .map_err(|_| Reason::IsolationUnavailable)?;
        if facts.input.input_submitted {
            result.steps.push(CheckStep::InputSubmitted);
        }
        if !facts.response.response_verified {
            return Err(Reason::ResponseMismatch);
        }
        if !facts.response.provider_response_verified {
            return Err(Reason::ProviderFailed);
        }
        result.steps.push(CheckStep::ResponseVerified);
        Ok(())
    }

    fn run_dom_driver(
        &self,
        driver: &Path,
        request: &Path,
        output: &Path,
        qualification: bool,
    ) -> Result<(), Reason> {
        run_driver(
            driver,
            request,
            output,
            qualification,
            Duration::from_secs(if qualification { 65 } else { 35 }),
            || self.visual.guard(),
        )
    }
}

// Profile preparation and ready observation retain one original watch;
// the outer worker also governs all subsequent turns and cleanup.
#[cfg(any(windows, test))]
fn inventory_deadline_unix_ms(
    deadline: Instant,
    now: Instant,
    wall_clock: std::time::SystemTime,
) -> Result<u64, Reason> {
    // Node startup consumes this budget too. Preserve five seconds for its
    // closed receipt and exit before the parent's original custody cutoff.
    let remaining = deadline
        .saturating_duration_since(now)
        .checked_sub(Duration::from_secs(5))
        .filter(|remaining| !remaining.is_zero())
        .ok_or(Reason::Timeout)?;
    let cutoff = wall_clock
        .checked_add(remaining)
        .and_then(|cutoff| cutoff.duration_since(std::time::UNIX_EPOCH).ok())
        .ok_or(Reason::IsolationUnavailable)?;
    u64::try_from(cutoff.as_millis()).map_err(|_| Reason::IsolationUnavailable)
}

fn qualification_timing(windows_ready: bool, deadline: Instant) -> Result<(u32, Duration), Reason> {
    if !windows_ready {
        return Ok((45_000, Duration::from_secs(65)));
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    let request = remaining
        .checked_sub(Duration::from_secs(5))
        .ok_or(Reason::Timeout)?;
    if request.is_zero() {
        return Err(Reason::Timeout);
    }
    let milliseconds =
        u32::try_from(request.as_millis().min(120_000)).map_err(|_| Reason::Timeout)?;
    if milliseconds == 0 {
        return Err(Reason::Timeout);
    }
    Ok((milliseconds, remaining))
}

fn run_driver(
    driver: &Path,
    request: &Path,
    output: &Path,
    qualification: bool,
    limit: Duration,
    mut guard: impl FnMut() -> Result<(), Reason>,
) -> Result<(), Reason> {
    guard()?;
    let mut child = Command::new("node")
        .arg(driver)
        .arg(if qualification {
            "--qualify"
        } else {
            "--drive"
        })
        .arg(request)
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Reason::ActionUnsupported)?;
    let deadline = Instant::now() + limit;
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(_)) => break Ok(()),
            Err(_) => break Err(Reason::ActionUnsupported),
            Ok(None) => {}
        }
        if let Err(reason) = guard() {
            break Err(reason);
        }
        if Instant::now() >= deadline {
            break Err(Reason::Timeout);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if outcome.is_err() {
        let _ = child.kill();
        child.wait().map_err(|_| Reason::IsolationUnavailable)?;
    }
    outcome
}
#[cfg(test)]
mod tests {
    #[test]
    fn inventory_requires_completed_owned_evidence_before_borrowing_a_binding() {
        let valid = serde_json::json!({"schemaVersion":1,"mechanism":"renderer-inventory",
            "observerStage":"complete","errorCategory":null,"endpointOwned":true,
            "launcherOwned":true,"attached":true,"pageCount":1});
        assert!(inventory_receipt_valid(&valid, false));
        for (key, replacement) in [
            ("observerStage", serde_json::json!("final-inventory")),
            (
                "errorCategory",
                serde_json::json!("attachment-or-action-failed"),
            ),
            ("endpointOwned", serde_json::json!(false)),
            ("launcherOwned", serde_json::json!(false)),
            ("attached", serde_json::json!(false)),
            ("pageCount", serde_json::json!(2)),
        ] {
            let mut rejected = valid.clone();
            rejected[key] = replacement;
            assert!(!inventory_receipt_valid(&rejected, true));
        }
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("errorCategory");
        assert!(!inventory_receipt_valid(&missing, true));
        let mut auxiliary = valid;
        auxiliary["pageCount"] = serde_json::json!(2);
        auxiliary["codexSession"] = serde_json::json!({"pageCount":2,
            "bindingVerified":true,"auxiliaryInert":true,"codingComposerReady":true});
        assert!(inventory_receipt_valid(&auxiliary, true));
        assert!(!inventory_receipt_valid(&auxiliary, false));
        auxiliary["codexSession"]["auxiliaryInert"] = serde_json::json!(false);
        assert!(!inventory_receipt_valid(&auxiliary, true));
    }

    #[test]
    fn inventory_cutoff_reserves_exit_time_from_the_original_clock() {
        let now = Instant::now();
        let wall = std::time::UNIX_EPOCH + Duration::from_secs(1000);
        let original = now + Duration::from_secs(125);
        assert_eq!(
            inventory_deadline_unix_ms(original, now, wall),
            Ok(1_120_000)
        );
        let elapsed = Duration::from_secs(30);
        assert_eq!(
            inventory_deadline_unix_ms(original, now + elapsed, wall + elapsed),
            Ok(1_120_000)
        );
        for seconds in [0, 4, 5] {
            assert_eq!(
                inventory_deadline_unix_ms(now + Duration::from_secs(seconds), now, wall),
                Err(Reason::Timeout)
            );
        }
    }

    #[test]
    fn public_inventory_budget_matches_each_hosted_platform_only() {
        for (platform, runner) in [
            ("windows", "Windows"),
            ("linux", "Linux"),
            ("macos", "macOS"),
        ] {
            let environment = std::collections::HashMap::from([
                ("GITHUB_ACTIONS", "true"),
                ("RUNNER_ENVIRONMENT", "github-hosted"),
                ("RUNNER_OS", runner),
                ("NANH_DESKTOP_RENDERER_APP", "chatgpt-desktop"),
                ("NANH_CODEX_PUBLIC_ONBOARDING", "engineering"),
            ]);
            let read = |key: &str| environment.get(key).map(|value| (*value).to_owned());
            assert_eq!(
                inventory_driver_limit_for(platform, read),
                Duration::from_secs(match platform {
                    "windows" => 135,
                    "macos" => 105,
                    _ => 75,
                })
            );
            assert_eq!(
                inventory_driver_limit_for("freebsd", read),
                Duration::from_secs(35)
            );
            for (key, value) in [
                ("RUNNER_OS", "wrong"),
                ("RUNNER_ENVIRONMENT", "self-hosted"),
                ("NANH_DESKTOP_RENDERER_APP", "claude-desktop"),
                ("NANH_CODEX_PUBLIC_ONBOARDING", "unknown"),
            ] {
                let mut changed = environment.clone();
                changed.insert(key, value);
                assert_eq!(
                    inventory_driver_limit_for(platform, |name| changed
                        .get(name)
                        .map(|value| (*value).to_owned())),
                    Duration::from_secs(35)
                );
            }
        }
        assert_eq!(
            inventory_driver_limit_for("linux", |_| None),
            Duration::from_secs(35)
        );
    }

    use super::*;

    #[test]
    fn cold_readiness_retains_its_watch_and_leaves_driver_cleanup_time() {
        let deadline = Instant::now() + Duration::from_secs(20);
        let (request_ms, limit) = qualification_timing(true, deadline).unwrap();
        assert!(limit <= Duration::from_secs(20));
        assert!(Duration::from_millis(u64::from(request_ms)) + Duration::from_secs(5) <= limit);
        assert_eq!(
            qualification_timing(true, Instant::now()),
            Err(Reason::Timeout)
        );
        assert_eq!(
            qualification_timing(true, Instant::now() + Duration::from_secs(4)),
            Err(Reason::Timeout)
        );
        assert_eq!(
            qualification_timing(false, Instant::now()),
            Ok((45_000, Duration::from_secs(65)))
        );
    }

    use serde_json::json;

    struct ProcessObservation {
        owner: Option<u32>,
        exited: bool,
        unavailable: bool,
    }

    impl crate::process::Observation for ProcessObservation {
        fn id(&self) -> Option<u32> {
            self.owner
        }
        fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
            if self.unavailable {
                return Err(std::io::Error::other("unavailable"));
            }
            if !self.exited {
                return Ok(None);
            }
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                Ok(Some(std::process::ExitStatus::from_raw(0)))
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::ExitStatusExt;
                Ok(Some(std::process::ExitStatus::from_raw(0)))
            }
        }
    }

    #[test]
    fn renderer_session_rejects_changed_dead_or_unobservable_owner() {
        for (owner, exited, unavailable, expected) in [
            (Some(42), false, false, Ok(())),
            (Some(43), false, false, Err(Reason::IsolationUnavailable)),
            (None, false, false, Err(Reason::IsolationUnavailable)),
            (Some(42), true, false, Err(Reason::ApplicationExited)),
            (Some(42), false, true, Err(Reason::ActionUnsupported)),
        ] {
            let mut observation = ProcessObservation {
                owner,
                exited,
                unavailable,
            };
            assert_eq!(renderer_guard(&mut observation, 42), expected);
        }
    }

    fn base_facts() -> serde_json::Value {
        json!({"schemaVersion":1,"mechanism":"hermes-playwright-dom","endpointOwned":true,"targetVerified":true,"attached":true,"uniqueComposer":true,"inputReadback":true,"inputSubmitted":false,"responseVerified":false,"syntheticTextPresent":false,"errorCategory":null,"playwrightVersion":"1.61.0","observedRuntimeVersion":"22.0.0","inputCleared":false,"userTurnObserved":false,"assistantTurnCount":0,"uniqueSendControl":false,"canSend":false,"sendBlocker":null,"sendMechanism":"semantic-keyboard","requestFailedCount":0,"requestFailureCategory":null,"apiErrorStatus":null,"apiErrorResponseCount":0})
    }

    #[test]
    fn readiness_timeout_requires_retained_custody_and_no_submission() {
        let mut value = base_facts();
        value["errorCategory"] = json!("readiness-timeout");
        let facts: Facts = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(readiness_result(&facts), Err(Reason::Timeout));
        for (key, invalid) in [
            ("endpointOwned", false),
            ("targetVerified", false),
            ("attached", false),
            ("inputSubmitted", true),
        ] {
            let mut changed = value.clone();
            changed[key] = json!(invalid);
            let facts: Facts = serde_json::from_value(changed).unwrap();
            assert_eq!(readiness_result(&facts), Err(Reason::IsolationUnavailable));
        }
        value["errorCategory"] = json!("attachment-or-action-failed");
        let facts: Facts = serde_json::from_value(value).unwrap();
        assert_eq!(readiness_result(&facts), Err(Reason::IsolationUnavailable));
    }

    #[test]
    fn readiness_control_change_requires_custody_and_no_submission() {
        let mut value = base_facts();
        value["errorCategory"] = json!("readiness-control-changed");
        let facts: Facts = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(readiness_result(&facts), Err(Reason::SelectorNotMatched));
        for (key, invalid) in [
            ("endpointOwned", false),
            ("targetVerified", false),
            ("attached", false),
            ("inputSubmitted", true),
        ] {
            let mut changed = value.clone();
            changed[key] = json!(invalid);
            let facts: Facts = serde_json::from_value(changed).unwrap();
            assert_eq!(readiness_result(&facts), Err(Reason::IsolationUnavailable));
        }
    }

    fn read(value: &serde_json::Value, qualification: bool) -> Result<Facts, Reason> {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("facts.json");
        open_private_new(&path)
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
            .unwrap();
        read_facts(&path, qualification)
    }

    #[test]
    fn provider_boundary_is_optional_bounded_and_closed() {
        let mut value: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../canary/tests/fixtures/hermes-retry-scope.json"
        ))
        .unwrap();
        assert!(read(&value, true).is_ok());
        let boundary = json!({"requestsSeen": 1, "chatArrivals": 1, "authRejected": 0,
            "modelsEntered": 0, "chatEntered": 0, "lastChatStatus": 400});
        value["providerBoundary"] = boundary.clone();
        assert!(read(&value, true).is_ok());
        for (key, invalid) in [
            ("requestsSeen", json!(4097)),
            ("chatEntered", json!(true)),
            ("lastChatStatus", json!(600)),
            ("text", json!("PRIVATE")),
        ] {
            let mut changed = value.clone();
            changed["providerBoundary"][key] = invalid;
            assert!(read(&changed, true).is_err());
        }
        value["providerBoundary"] = json!(null);
        assert!(read(&value, true).is_err());
    }

    fn focus_facts(value: &mut serde_json::Value) {
        for key in [
            "retryFocusAfterAcquire",
            "retryFocusBeforeAction",
            "retryButtonConnected",
            "retryAncestorHidden",
            "retryAncestorInert",
            "retryFieldsetDisabled",
            "retryDocumentFocused",
        ] {
            value[key] = json!(false);
        }
        value["retryHitOwnedPoints"] = json!(0);
        value["retryPointStable"] = json!(false);
        value["retrySampleStatus"] = json!("unmeasured");
        value["retryReveal"] = json!("none");
        value["retryHitAncestor"] = json!(false);
        value["retryHitSharesTurnPair"] = json!(false);
        value["retryHitContainsComposer"] = json!(false);
        value["retryActiveTag"] = json!("unmeasured");
        value["retryActiveRegion"] = json!("unmeasured");
    }

    #[test]
    fn optional_qualification_facts_are_an_atomic_pair() {
        let basic = base_facts();
        assert!(read(&basic, false).is_ok());
        for key in ["errorObserved", "retryControl"] {
            let mut partial = basic.clone();
            partial[key] = json!(false);
            assert!(read(&partial, false).is_err());
            partial["mechanism"] = json!("hermes-renderer-qualification");
            assert!(read(&partial, true).is_err());
        }
        let mut qualifier = basic;
        qualifier["mechanism"] = json!("hermes-renderer-qualification");
        qualifier["errorObserved"] = json!(false);
        qualifier["retryControl"] = json!(false);
        qualifier["retryHitOwned"] = json!(false);
        qualifier["retryRectInViewport"] = json!(false);
        qualifier["retryAncestorClipped"] = json!(false);
        qualifier["retryPointerEventsNone"] = json!(false);
        qualifier["retryHitTag"] = json!("unmeasured");
        qualifier["retryHitRegion"] = json!("unmeasured");
        qualifier["retryHitTarget"] = json!("unmeasured");
        focus_facts(&mut qualifier);
        assert!(read(&qualifier, true).is_ok());
        assert!(read(&qualifier, false).is_err());
        qualifier["retryScopeFailure"] = json!(null);
        assert!(read(&qualifier, true).is_ok());
        for reason in [
            "alert-changed",
            "initial-scope-incomplete",
            "initial-scope-invalid",
        ] {
            qualifier["retryScopeFailure"] = json!(reason);
            assert!(read(&qualifier, true).is_ok());
        }
        qualifier["retryScopeFailure"] = json!("PRIVATE");
        assert!(read(&qualifier, true).is_err());
        qualifier
            .as_object_mut()
            .unwrap()
            .remove("retryScopeFailure");
        qualifier["retryControl"] = serde_json::Value::Null;
        assert!(read(&qualifier, true).is_err());
    }

    #[test]
    fn first_run_preparation_is_closed_and_never_supplies_submission_proof() {
        let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../canary/tests/fixtures/hermes-first-run-preparation.json"
        ))
        .unwrap();
        assert_eq!(records.len(), 7);
        for record in &records {
            let facts = read(record, true).unwrap();
            let retained = serde_json::to_value(&facts).unwrap();
            assert_eq!(
                retained["firstRunPreparation"],
                record["firstRunPreparation"]
            );
            assert_eq!(retained["inputSubmitted"], record["inputSubmitted"]);
            assert!(!facts.response.response_verified);
            assert!(read(record, false).is_err());
        }
        for invalid in [
            json!(null),
            json!(true),
            json!({"dismissed": null}),
            json!("PRIVATE"),
        ] {
            let mut record = records[0].clone();
            record["firstRunPreparation"] = invalid;
            assert!(read(&record, true).is_err());
        }
        for stage in ["absent", "dismissed", "blocked", "uncertain"] {
            let mut record = records[0].clone();
            record["firstRunPreparation"] = json!(stage);
            assert_eq!(
                read(&record, true).is_ok(),
                ["absent", "dismissed"].contains(&stage)
            );
        }
        let mut legacy = records[0].clone();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("firstRunPreparation");
        assert!(read(&legacy, true).is_ok());
    }

    fn focus_interception() -> serde_json::Value {
        let mut value: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../canary/tests/fixtures/hermes-submit-focus-intercepted.json"
        ))
        .unwrap();
        // Shape of the hosted Windows probe whose first Send never held focus.
        value["providerBoundary"] = json!({"requestsSeen":1,"chatArrivals":0,"authRejected":0,
            "modelsEntered":1,"chatEntered":0,"lastChatStatus":null});
        value
    }

    #[test]
    fn exhausted_send_focus_before_dispatch_is_a_focus_change_not_a_response() {
        let value = focus_interception();
        let facts = read(&value, true).unwrap();
        for purpose in [DomPurpose::Response, DomPurpose::Failure] {
            assert_eq!(
                submission_result(&facts, DomAction::Submit, purpose),
                Err(Reason::FocusChanged)
            );
        }
        // Retry uses a pointer action and its own pre-dispatch proofs.
        assert_eq!(
            submission_result(&facts, DomAction::Retry, DomPurpose::Response),
            Err(Reason::ResponseMismatch)
        );

        // Any doubt about dispatch, a partial bounded acquisition, another
        // blocker or any provider/turn evidence keeps the strict classification.
        for (key, replacement) in [
            ("sendFocusAttempts", json!(2)),
            ("sendBlocker", json!("menu")),
            ("sendBlocker", json!("modal")),
            ("errorCategory", json!("submit-action-failed")),
            ("errorCategory", json!("submit-action-timeout")),
            ("inputCleared", json!(true)),
            ("userTurnObserved", json!(true)),
            ("assistantTurnCount", json!(1)),
            ("uniqueComposer", json!(false)),
            ("inputReadback", json!(false)),
            ("canSend", json!(false)),
            ("errorObserved", json!(true)),
            ("retryControl", json!(true)),
        ] {
            let mut changed = value.clone();
            changed[key] = replacement;
            let facts = read(&changed, true).unwrap();
            assert_eq!(
                submission_result(&facts, DomAction::Submit, DomPurpose::Response),
                Err(Reason::ResponseMismatch),
                "{key}"
            );
        }
        for (key, count) in [
            ("chatEntered", json!(1)),
            ("chatArrivals", json!(1)),
            ("lastChatStatus", json!(200)),
        ] {
            let mut changed = value.clone();
            changed["providerBoundary"][key] = count;
            let facts = read(&changed, true).unwrap();
            assert_eq!(
                submission_result(&facts, DomAction::Submit, DomPurpose::Response),
                Err(Reason::ResponseMismatch),
                "{key}"
            );
        }
        let mut absent = value.clone();
        for key in ["sendFocusAttempts", "providerBoundary"] {
            absent.as_object_mut().unwrap().remove(key);
            let facts = read(&absent, true).unwrap();
            assert_eq!(
                submission_result(&facts, DomAction::Submit, DomPurpose::Response),
                Err(Reason::ResponseMismatch),
                "{key}"
            );
        }
    }

    #[test]
    fn send_focus_attempts_are_closed_bounded_keyboard_evidence() {
        let value = focus_interception();
        for attempts in [1, 2, 3] {
            let mut changed = value.clone();
            changed["sendFocusAttempts"] = json!(attempts);
            assert!(read(&changed, true).is_ok());
        }
        for invalid in [json!(0), json!(4), json!(null), json!("3"), json!(-1)] {
            let mut changed = value.clone();
            changed["sendFocusAttempts"] = invalid;
            assert!(read(&changed, true).is_err());
        }
        let mut pointer = value.clone();
        pointer["sendMechanism"] = json!("pointer");
        assert!(read(&pointer, true).is_err());
        // The renderer feasibility driver never publishes qualification keys.
        let mut basic = base_facts();
        basic["sendFocusAttempts"] = json!(1);
        assert!(read(&basic, false).is_err());
    }

    #[test]
    fn retained_session_group_replacement_is_a_pre_dispatch_selector_failure() {
        let mut value: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../canary/tests/fixtures/hermes-retry-scope.json"
        ))
        .unwrap();
        value["retrySubtreeSettlement"] = json!("rejected");
        value["retryScopeObservation"]["sessionBoundaryVerified"] = json!(true);
        value["retryScopeObservation"]["heldGroupConnected"] = json!(false);
        value["retryScopeObservation"]["currentGroupSame"] = json!(false);
        let classify =
            |facts: &Facts| submission_result(facts, DomAction::Retry, DomPurpose::Response);
        let facts = read(&value, true).unwrap();
        assert_eq!(classify(&facts), Err(Reason::SelectorNotMatched));
        let mut without_adoption = read(&value, true).unwrap();
        without_adoption.qualification.sample.subtree_settlement = None;
        assert_eq!(classify(&without_adoption), Err(Reason::SelectorNotMatched));
        for (key, invalid) in [
            ("sessionBoundaryVerified", json!(false)),
            ("sessionBoundaryVerified", json!(null)),
            ("heldGroupConnected", json!(true)),
            ("heldRetryConnected", json!(true)),
            ("heldAlertConnected", json!(true)),
            ("heldUserConnected", json!(true)),
            ("heldPairConnected", json!(true)),
            ("currentUserCount", json!(2)),
            ("documentSame", json!(false)),
        ] {
            let mut changed = value.clone();
            changed["retryScopeObservation"][key] = invalid;
            assert!(
                read(&changed, true).is_err()
                    || classify(&read(&changed, true).unwrap()) != Err(Reason::SelectorNotMatched),
                "{key}"
            );
        }
        let mut legacy = value.clone();
        legacy["retryScopeObservation"]
            .as_object_mut()
            .unwrap()
            .remove("sessionBoundaryVerified");
        assert_eq!(
            classify(&read(&legacy, true).unwrap()),
            Err(Reason::ResponseMismatch)
        );
        for action in [DomAction::Ready, DomAction::Submit] {
            assert_eq!(
                submission_result(&facts, action, DomPurpose::Response),
                Err(Reason::ResponseMismatch)
            );
        }
        assert_eq!(
            submission_result(&facts, DomAction::Retry, DomPurpose::Failure),
            Err(Reason::ResponseMismatch)
        );
        for mutate in [
            |f: &mut Facts| f.endpoint.endpoint_owned = false,
            |f: &mut Facts| f.endpoint.target_verified = false,
            |f: &mut Facts| f.endpoint.attached = false,
            |f: &mut Facts| f.input.input_submitted = true,
            |f: &mut Facts| f.error_category = Some(DriverError::StaleResponse),
            |f: &mut Facts| {
                f.qualification.sample.subtree_settlement = Some(RetrySubtreeSettlement::Completed);
            },
        ] {
            let mut facts = read(&value, true).unwrap();
            mutate(&mut facts);
            assert_eq!(classify(&facts), Err(Reason::ResponseMismatch));
        }
    }

    #[test]
    fn retry_scope_observation_preserves_refusal_and_rejects_private_or_inconsistent_facts() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../canary/tests/fixtures/hermes-retry-scope.json"
        ))
        .unwrap();
        let facts = read(&value, true).unwrap();
        assert!(!facts.input.input_submitted);
        assert_eq!(
            facts.qualification.sample.scope_failure,
            Some(RetryScopeFailure::PairChanged)
        );
        assert!(read(&value, false).is_err());
        for (key, invalid) in [
            ("phase", json!("PRIVATE")),
            ("currentUserCount", json!(true)),
            ("currentUserCount", json!(3)),
            ("documentSame", json!("PRIVATE")),
            ("rawMessage", json!("PRIVATE")),
            ("currentPairPresent", json!(false)),
            ("currentPairConnected", json!(false)),
            ("currentUserSame", json!(true)),
            ("currentAlertSame", json!(true)),
        ] {
            let mut changed = value.clone();
            changed["retryScopeObservation"][key] = invalid;
            assert!(read(&changed, true).is_err(), "{key}");
        }
        for phase in [
            "initial-reproof",
            "initial-stability",
            "sampling",
            "sampling-remount",
            "onboarding-readiness",
            "command-readiness",
            "final-reproof",
            "final-remount",
        ] {
            let mut changed = value.clone();
            changed["retryScopeObservation"]["phase"] = json!(phase);
            assert!(read(&changed, true).is_ok());
        }
        for invalid in [serde_json::Value::Null, json!({}), json!([])] {
            let mut changed = value.clone();
            changed["retryScopeObservation"] = invalid;
            assert!(read(&changed, true).is_err());
        }
        let mut changed = value.clone();
        changed["retryScopeFailure"] = json!("alert-changed");
        assert!(read(&changed, true).is_err());
        changed.as_object_mut().unwrap().remove("retryScopeFailure");
        assert!(read(&changed, true).is_err());
        changed
            .as_object_mut()
            .unwrap()
            .remove("retryScopeObservation");
        assert!(read(&changed, true).is_ok(), "legacy facts remain valid");
    }

    #[test]
    fn subtree_settlement_status_is_optional_closed_and_does_not_supply_action_proof() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../canary/tests/fixtures/hermes-retry-scope.json"
        ))
        .unwrap();
        assert!(read(&value, true).is_ok());
        for status in ["completed", "rejected"] {
            let mut changed = value.clone();
            changed["retrySubtreeSettlement"] = json!(status);
            let facts = read(&changed, true).unwrap();
            assert!(!facts.input.input_submitted);
            assert!(!facts.response.response_verified);
            assert!(read(&changed, false).is_err());
        }
        for status in [json!(null), json!(true), json!({}), json!("PRIVATE")] {
            let mut changed = value.clone();
            changed["retrySubtreeSettlement"] = status;
            assert!(read(&changed, true).is_err());
        }
    }

    #[test]
    fn pointer_retry_requires_the_owned_control_at_the_hit_point() {
        let mut value = base_facts();
        value["mechanism"] = json!("hermes-renderer-qualification");
        value["errorObserved"] = json!(true);
        value["retryControl"] = json!(true);
        value["retryHitOwned"] = json!(true);
        value["retryRectInViewport"] = json!(false);
        value["retryAncestorClipped"] = json!(false);
        value["retryPointerEventsNone"] = json!(false);
        value["retryHitTag"] = json!("unmeasured");
        value["retryHitRegion"] = json!("unmeasured");
        value["retryHitTarget"] = json!("self");
        value["inputSubmitted"] = json!(true);
        value["sendMechanism"] = json!("pointer");
        focus_facts(&mut value);
        value["retryHitOwnedPoints"] = json!(1);
        value["retryPointStable"] = json!(true);
        value["retrySampleStatus"] = json!("owned");
        value["retryRectInViewport"] = json!(true);
        assert!(read(&value, true).is_ok());
        for key in ["retryPointStable", "retryRectInViewport"] {
            value[key] = json!(false);
            assert!(read(&value, true).is_err());
            value[key] = json!(true);
        }
        for status in ["no-owned-point", "hidden", "unmeasured", "PRIVATE"] {
            value["retrySampleStatus"] = json!(status);
            assert!(read(&value, true).is_err());
        }
        value["retrySampleStatus"] = json!("owned");
        for count in [0, 10] {
            value["retryHitOwnedPoints"] = json!(count);
            assert!(read(&value, true).is_err());
        }
        value["retryHitOwnedPoints"] = json!(1);
        for target in ["composer", "error-card", "other", "unmeasured", "PRIVATE"] {
            value["retryHitTarget"] = json!(target);
            assert!(read(&value, true).is_err());
        }
        value["retryHitTarget"] = json!("self");
        value["retryHitOwned"] = json!(false);
        assert!(read(&value, true).is_err());
    }

    #[test]
    fn retry_focus_proof_requires_both_observations_and_closed_categories() {
        let mut value = base_facts();
        focus_facts(&mut value);
        assert!(read(&value, false).is_err());
        let mut focus: RetryFocusFacts = serde_json::from_value(value.clone()).unwrap();
        assert!(focus.complete());
        assert!(!focus.verified());
        focus.after_acquire = Some(true);
        assert!(!focus.verified());
        focus.before_action = Some(true);
        focus.button_connected = Some(true);
        assert!(focus.verified());
        focus.ancestor_hidden = Some(true);
        assert!(!focus.verified());
        value["retryActiveRegion"] = json!("PRIVATE");
        assert!(serde_json::from_value::<RetryFocusFacts>(value).is_err());
    }
}
