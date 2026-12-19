use super::arguments::{RunKind, headless_arguments};
use super::constants::{
    CONFORMANCE_SCHEMA_VERSION, KIMI_TIMEOUT, OPENCLAW_MEDIA_CREDENTIALS_CLEARED,
    PROVIDER_CLEANUP_MARGIN, PUBLISHED_SCENARIO_NAMES, TEST_CREDENTIAL, WRAPPER_TIMEOUT,
};
use super::helpers::duration_milliseconds;
use super::prime_cleanup::prime_status_path;
use super::registry::{
    HarnessRegistration, RegistryError, harness_registration, validate_harness_registry,
};
use super::report::{
    ConformanceOutcome, ConformanceReport, ConformanceStatus, ReportShapeError,
    validate_published_scenario_set,
};
use crate::scripted_provider::ScriptedProvider;
use crate::terminal::{TerminalCommand, TerminalError, TerminalOutput};
use crate::workspace::ConformanceWorkspace;
use nan_harness_core::HarnessKind;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use thiserror::Error;

#[cfg(test)]
mod inventory_diagnostic;
#[cfg(test)]
mod kimi_startup_diagnostic;
mod scenarios;
use super::environment;

#[derive(Debug, Error)]
pub enum ConformanceError {
    #[error(transparent)]
    Registry(RegistryError),
    #[error(transparent)]
    Terminal(#[from] TerminalError),
    #[error("could not prepare isolated conformance environment: {0}")]
    Environment(std::io::Error),
    #[error(transparent)]
    ReportShape(ReportShapeError),
}

#[derive(Debug)]
pub struct PublishedConformanceRunner {
    nan_harness: PathBuf,
    harness: HarnessKind,
    hermes_stream_json: bool,
    #[cfg(test)]
    mimo_inventory_format: Option<inventory_diagnostic::MimoFormat>,
    #[cfg(test)]
    kimi_runtime_environment: bool,
    #[cfg(test)]
    kimi_canonical_helper: bool,
}

impl PublishedConformanceRunner {
    #[must_use]
    pub fn new(nan_harness: impl Into<PathBuf>, harness: HarnessKind) -> Self {
        let nan_harness = nan_harness.into();
        let nan_harness = if nan_harness.is_absolute() {
            nan_harness
        } else {
            std::env::current_dir()
                .map_or(nan_harness.clone(), |directory| directory.join(nan_harness))
        };
        Self {
            nan_harness,
            harness,
            hermes_stream_json: false,
            #[cfg(test)]
            mimo_inventory_format: None,
            #[cfg(test)]
            kimi_runtime_environment: false,
            #[cfg(test)]
            kimi_canonical_helper: false,
        }
    }

    /// Select Hermes 0.22's native machine frontend instead of its console UI.
    #[must_use]
    pub fn with_hermes_stream_json(mut self, enabled: bool) -> Self {
        self.hermes_stream_json = enabled;
        self
    }

    /// Runs the deterministic published-release contracts.
    ///
    /// # Errors
    ///
    /// Returns [`ConformanceError`] when the registry cannot be validated or a command cannot be
    /// started.
    pub async fn run(self) -> Result<ConformanceReport, ConformanceError> {
        validate_harness_registry().map_err(ConformanceError::Registry)?;
        let registration = *harness_registration(self.harness).ok_or(
            ConformanceError::Registry(RegistryError::Missing(self.harness)),
        )?;
        let started = Instant::now();
        let (inventory, observation, inventory_failure_reasons, inventory_process, available_tools) =
            scenarios::run_inventory(&self, registration).await;
        let inventory_operational = inventory.status == ConformanceStatus::Passed;
        let scenarios = vec![
            inventory,
            self.run_tool_contracts(registration, &available_tools)
                .await,
            scenarios::run_sentinel(&self, registration).await,
            scenarios::run_external_prerequisite(
                &self,
                registration,
                inventory_operational,
                &available_tools,
            )
            .await,
        ];
        validate_published_scenario_set(&scenarios).map_err(ConformanceError::ReportShape)?;
        let outcome = scenarios.iter().all(|scenario| {
            scenario.status == ConformanceStatus::Passed
                || (scenario.name == PUBLISHED_SCENARIO_NAMES[3]
                    && scenario.status == ConformanceStatus::Skipped)
        });
        let report = ConformanceReport {
            schema_version: CONFORMANCE_SCHEMA_VERSION,
            harness: self.harness,
            scenarios,
            observations: observation.into_iter().collect(),
            inventory_failure_reasons,
            inventory_process,
            outcome: if outcome {
                ConformanceOutcome::Passed
            } else {
                ConformanceOutcome::Failed
            },
            duration_milliseconds: duration_milliseconds(started.elapsed()),
        };
        report
            .validate_shape()
            .map_err(ConformanceError::ReportShape)?;
        Ok(report)
    }

    async fn run_tool_contracts(
        &self,
        registration: HarnessRegistration,
        available_tools: &std::collections::BTreeSet<String>,
    ) -> super::report::ConformanceScenario {
        let mut scenario =
            scenarios::run_tool_round_trip(self, registration, available_tools).await;
        if registration.kind == HarnessKind::MimoCode {
            let check = super::mimo::mimo_native_configuration_check(&self.nan_harness).await;
            if check.status != ConformanceStatus::Passed {
                scenario.status = ConformanceStatus::Failed;
            }
            scenario.duration_milliseconds += check.duration_milliseconds;
            scenario.checks.push(check);
        }
        if registration.kind == HarnessKind::Codex {
            for (model, name) in [
                ("qwen3.8-flash", "reasoning-qwen38"),
                ("deepseek-v4-flash", "reasoning-deepseek-v4"),
            ] {
                let check =
                    super::codex_reasoning::codex_reasoning_check(&self.nan_harness, model, name)
                        .await;
                if check.status != ConformanceStatus::Passed {
                    scenario.status = ConformanceStatus::Failed;
                }
                scenario.duration_milliseconds += check.duration_milliseconds;
                scenario.checks.push(check);
            }
        }
        scenario
    }

    fn process_arguments(
        &self,
        registration: HarnessRegistration,
        workspace: &Path,
        provider_url: &str,
        kind: &RunKind,
        marker: &str,
    ) -> Vec<OsString> {
        let mut arguments = vec![
            OsString::from(registration.binary_name()),
            OsString::from("--provider-base-url"),
            OsString::from(provider_url),
            OsString::from("--"),
        ];
        arguments.extend(headless_arguments(
            registration.kind,
            kind,
            marker,
            workspace,
            self.hermes_stream_json,
        ));
        #[cfg(test)]
        inventory_diagnostic::select_format(
            &mut arguments,
            self.mimo_inventory_format,
            registration.kind,
            kind,
        );
        arguments
    }

    async fn run_process(
        &self,
        registration: HarnessRegistration,
        workspace: &ConformanceWorkspace,
        provider: &ScriptedProvider,
        kind: RunKind,
        marker: &str,
    ) -> Result<TerminalOutput, ConformanceError> {
        let arguments = self.process_arguments(
            registration,
            workspace.path(),
            provider.base_url(),
            &kind,
            marker,
        );
        let home = workspace.path().join("home");
        fs::create_dir_all(&home).map_err(ConformanceError::Environment)?;
        let command = TerminalCommand::new(&self.nan_harness, workspace.path())
            .clear_environment()
            .args(arguments)
            .env("CI", "1")
            .env(
                "PATH",
                if registration.kind == HarnessKind::PrimeAgent {
                    prime_status_path()
                } else {
                    std::env::var_os("PATH").unwrap_or_default()
                },
            )
            .env("NAN_API_KEY", TEST_CREDENTIAL)
            .env("NAN_NO_COMPATIBILITY_CHECK", "1")
            .env("NAN_NO_UPDATE_CHECK", "1")
            .env(
                "NAN_HARNESS_CONFIG_DIR",
                workspace.path().join("nan-config"),
            )
            .env("HOME", &home);
        let command = super::registry::trust_conformance_workspace(command, registration.kind);
        #[cfg(windows)]
        let mut command = environment::apply(command, workspace.path())
            .map_err(ConformanceError::Environment)?
            .timeout(timeout_for(registration.kind));
        #[cfg(not(windows))]
        let mut command =
            environment::apply(command, workspace.path()).timeout(timeout_for(registration.kind));
        if registration.kind == HarnessKind::ClaudeCode {
            command = command
                .env("CLAUDE_CONFIG_DIR", workspace.claude_config_path())
                .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
        }
        if registration.kind == HarnessKind::MimoCode {
            command = command.env("MIMOCODE_HOME", home.join("mimo"));
        }
        if registration.kind == HarnessKind::ZCode {
            command = command
                .env("ZCODE_DATA_BASE_DIR", home.join("zcode"))
                .env("ZCODE_ENDPOINT_ORIGIN", provider.base_url())
                .env("ZCODE_MODEL_TELEMETRY_ENABLED", "0")
                .env("ZCODE_TELEMETRY_REPORT_ENDPOINT", "");
        }
        if registration.kind == HarnessKind::OpenCode {
            command = command
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env("XDG_DATA_HOME", home.join("data"))
                .env("XDG_CACHE_HOME", home.join("cache"));
        }
        if matches!(
            registration.kind,
            HarnessKind::Pi | HarnessKind::Omp | HarnessKind::PrimeAgent
        ) {
            command = command
                .env("PI_CODING_AGENT_DIR", home.join("pi-agent"))
                .env("PI_OFFLINE", "1");
        }
        if registration.kind == HarnessKind::DeepSeekHarness {
            command = command
                .env("DSH_HOME", home.join("dsh"))
                .env("DSH_PERMISSION_MODE", "danger-full-access");
        }
        if registration.kind == HarnessKind::Hermes {
            command =
                super::hermes::configure(command, &home).map_err(ConformanceError::Environment)?;
        }
        if registration.kind == HarnessKind::OpenClaw {
            for (name, value) in OPENCLAW_MEDIA_CREDENTIALS_CLEARED {
                command = command.env(*name, *value);
            }
        }
        #[cfg(test)]
        {
            command = kimi_startup_diagnostic::configure(command, self, workspace.path())
                .map_err(ConformanceError::Environment)?;
        }
        command.run().await.map_err(|error| {
            use crate::terminal::TerminalError;
            let reason = match &error {
                TerminalError::Timeout { .. } => "timeout",
                TerminalError::Execute { .. } => "execute",
                TerminalError::MissingOutput { .. } => "missing-output",
                TerminalError::CaptureJoin { .. } => "capture-join",
                TerminalError::Capture { .. } => "capture-read",
                TerminalError::DescendantCleanup { .. } => "descendant-cleanup",
            };
            eprintln!("conformance terminal failure: {reason}");
            ConformanceError::Terminal(error)
        })
    }
}

pub(super) fn inventory_process_evidence(
    result: &Result<TerminalOutput, ConformanceError>,
) -> Option<super::report::InventoryProcessEvidence> {
    use super::report::{
        InventoryCleanupStage, InventoryCleanupStream, InventoryProcessEvidence,
        InventoryProcessStatus,
    };
    use crate::terminal::CleanupStage;

    match result {
        Ok(output) => Some(InventoryProcessEvidence {
            status: if output.status.success() {
                InventoryProcessStatus::Completed
            } else {
                InventoryProcessStatus::NonzeroExit
            },
            exit_code: output.status.code(),
            os_error_code: None,
            timeout_milliseconds: None,
            cleanup_stage: None,
            cleanup_stream: None,
        }),
        Err(ConformanceError::Terminal(error)) => Some(match error {
            TerminalError::Execute { source, .. } => InventoryProcessEvidence {
                status: InventoryProcessStatus::LaunchError,
                exit_code: None,
                os_error_code: source
                    .raw_os_error()
                    .and_then(|code| u32::try_from(code).ok()),
                timeout_milliseconds: None,
                cleanup_stage: None,
                cleanup_stream: None,
            },
            TerminalError::Timeout { timeout, .. } => InventoryProcessEvidence {
                status: InventoryProcessStatus::Timeout,
                exit_code: None,
                os_error_code: None,
                timeout_milliseconds: Some(
                    u64::try_from(timeout.as_millis().min(u128::from(u64::MAX)))
                        .unwrap_or(u64::MAX),
                ),
                cleanup_stage: None,
                cleanup_stream: None,
            },
            TerminalError::MissingOutput { .. } => InventoryProcessEvidence {
                status: InventoryProcessStatus::MissingOutput,
                exit_code: None,
                os_error_code: None,
                timeout_milliseconds: None,
                cleanup_stage: None,
                cleanup_stream: None,
            },
            TerminalError::CaptureJoin { .. } | TerminalError::Capture { .. } => {
                InventoryProcessEvidence {
                    status: InventoryProcessStatus::CaptureError,
                    exit_code: None,
                    os_error_code: None,
                    timeout_milliseconds: None,
                    cleanup_stage: None,
                    cleanup_stream: None,
                }
            }
            TerminalError::DescendantCleanup {
                stage,
                stream,
                os_error_code,
                ..
            } => InventoryProcessEvidence {
                status: InventoryProcessStatus::CleanupError,
                exit_code: None,
                os_error_code: *os_error_code,
                timeout_milliseconds: None,
                cleanup_stage: Some(match stage {
                    CleanupStage::Terminate => InventoryCleanupStage::Terminate,
                    CleanupStage::Wait => InventoryCleanupStage::Wait,
                    CleanupStage::WaitTimeout => InventoryCleanupStage::WaitTimeout,
                    CleanupStage::CaptureTimeout => InventoryCleanupStage::CaptureTimeout,
                }),
                cleanup_stream: Some(match *stream {
                    "stdout" => InventoryCleanupStream::Stdout,
                    "stderr" => InventoryCleanupStream::Stderr,
                    _ => unreachable!("terminal stream is closed"),
                }),
            },
        }),
        Err(ConformanceError::Environment(error)) => Some(InventoryProcessEvidence {
            status: InventoryProcessStatus::EnvironmentError,
            exit_code: None,
            os_error_code: error
                .raw_os_error()
                .and_then(|code| u32::try_from(code).ok()),
            cleanup_stage: None,
            cleanup_stream: None,
            timeout_milliseconds: None,
        }),
        Err(ConformanceError::Registry(_) | ConformanceError::ReportShape(_)) => None,
    }
}

fn timeout_for(kind: HarnessKind) -> Duration {
    if kind == HarnessKind::KimiCode {
        KIMI_TIMEOUT
    } else {
        WRAPPER_TIMEOUT.saturating_sub(PROVIDER_CLEANUP_MARGIN)
    }
}
