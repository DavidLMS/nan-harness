#[allow(clippy::wildcard_imports)]
use super::*;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;

#[cfg(test)]
mod tests;

pub(super) fn restore_command(paths: &DesktopPaths) -> Result<i32, CliError> {
    let _lock = SessionLock::acquire(paths)?;
    ensure_recovery_is_safe(paths)?;
    restore_session(paths)?;
    quarantine_recreated_profile_for_restore(paths)?;
    park_managed_profile_if_owned(paths)?;
    cleanup_stale_diagnostic_profiles(paths)?;
    eprintln!("{}", nan_harness_i18n::messages::orchestration_hermes_desktop_managed_launch_state_restored_and_its_nan_profile_parked(nan_harness_i18n::locale()));
    Ok(0)
}

pub(super) fn print_dry_run(
    arguments: &HermesDesktopArgs,
    _working_directory: &Path,
    _paths: &DesktopPaths,
) -> Result<i32, CliError> {
    // Same model precedence as a real launch, minus the catalog lookup that
    // needs the network, so a rejected model fails here too.
    let model = match arguments.run.model.as_deref() {
        Some(model) => model.to_owned(),
        None => PersistenceManager::from_environment()?
            .last_desktop_selection(DesktopHarnessKind::Hermes)?
            .map_or_else(|| DEFAULT_MODEL_ID.to_owned(), |selection| selection.model),
    };
    crate::runner::validate_direct_chat_gateway_model(&model, arguments.no_chat_gateway)?;
    let mut plan = DesktopLaunchPlan::new(
        DesktopHarnessKind::Hermes,
        if arguments.no_chat_gateway {
            DesktopTransport::DirectChatCompletions
        } else {
            DesktopTransport::ChatCompletionsGateway
        },
    );
    plan.executable = arguments
        .desktop_executable
        .as_ref()
        .or(arguments.run.executable.as_ref())
        .cloned();
    plan.selected_model.clone_from(&arguments.run.model);
    plan.web_search_policy = crate::runner::web_search_policy(&arguments.run);
    plan.persistent_profile = !arguments.no_chat_gateway;
    plan.native_arguments.clone_from(&arguments.run.arguments);
    plan.session_max_tokens = arguments.run.session_max_tokens;
    plan.context_limit = arguments
        .run
        .context
        .map(|requested| {
            let model = arguments.run.model.as_deref().unwrap_or(DEFAULT_MODEL_ID);
            let window = coding_model_profile(model)
                .unwrap_or_else(|| CodingModelProfile::generic(model))
                .context_window;
            ContextLimit::for_harness(HarnessKind::Hermes, requested, window)
        })
        .transpose()
        .map_err(CliError::InvalidPlan)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&plan).map_err(HermesDesktopError::Serialize)?
    );
    Ok(0)
}

pub(super) async fn run_desktop_session(
    arguments: &HermesDesktopArgs,
    interactive: bool,
    working_directory: &Path,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
    paths: &DesktopPaths,
) -> Result<i32, CliError> {
    let desktop_executable = arguments
        .desktop_executable
        .as_deref()
        .map(validate_desktop_executable)
        .transpose()?;
    let _lock = SessionLock::acquire(paths)?;
    prepare_session_state(paths)?;
    let Some(prepared) =
        prepare_desktop_launch(arguments, desktop_executable.as_deref(), interactive, paths)
            .await?
    else {
        return Ok(0);
    };
    let PreparedDesktopLaunch {
        discovery,
        desktop_executable,
        launch_arguments,
        manager,
        selected_model,
        mut gateway,
    } = prepared;

    let marker_before_launch = marker_fingerprint(&paths.update_marker);
    let (executable, launch_arguments) = launch_target(
        &discovery.harness.executable,
        desktop_executable.as_deref(),
        launch_arguments,
        &arguments.run.arguments,
    );
    let mut child = match spawn_desktop(&executable, &launch_arguments, paths, working_directory) {
        Ok(child) => child,
        Err(error) => {
            restore_session(paths)?;
            if let Some(running) = gateway.take() {
                let _ = running.shutdown().await;
            }
            park_managed_profile_if_owned(paths)?;
            return Err(error.into());
        }
    };
    eprintln!(
        "{}", nan_harness_i18n::messages::orchestration_hermes_desktop_launched_through_nan_profile_with_model(nan_harness_i18n::locale(), &(PROFILE_NAME), &(selected_model)));

    let mut signals = termination_signals();
    let lifecycle = supervise_desktop(
        &mut child,
        gateway.as_mut(),
        paths,
        marker_before_launch,
        &mut signals,
    )
    .await;
    let (exit_code, usage) =
        finish_desktop_session(lifecycle, gateway, paths, bridge_diagnostics).await?;
    if exit_code == 0
        && let Err(error) =
            manager.save_last_desktop_selection(DesktopHarnessKind::Hermes, &selected_model)
    {
        eprintln!(
            "{}",
            nan_harness_i18n::messages::chatgpt_selection_save_failed(
                nan_harness_i18n::locale(),
                &(nan_harness_i18n::TerminalMessage::terminal_message(
                    &error,
                    nan_harness_i18n::locale()
                ))
            )
        );
    }
    if let Some(usage) = usage {
        let outcome = if exit_code == 0 {
            nan_harness_runtime::ExecutionOutcome::Succeeded
        } else {
            nan_harness_runtime::ExecutionOutcome::Failed
        };
        if let Some(summary) = crate::usage_summary::render_snapshot_with_budget(
            &usage,
            outcome,
            arguments.run.session_max_tokens,
        ) {
            eprintln!("{summary}");
        }
    }
    Ok(exit_code)
}

struct PreparedDesktopLaunch {
    discovery: DiscoveryReport,
    desktop_executable: Option<PathBuf>,
    launch_arguments: Vec<String>,
    manager: PersistenceManager,
    selected_model: String,
    gateway: Option<RunningChatCompletionsGateway>,
}

pub(super) fn prepare_session_state(paths: &DesktopPaths) -> Result<(), HermesDesktopError> {
    if running_desktop()?.is_some() {
        return Err(HermesDesktopError::AlreadyRunning);
    }
    if live_update_owner(&paths.update_marker)?.is_some() {
        return Err(HermesDesktopError::UpdateAlreadyRunning);
    }
    if paths.session_receipt.exists() {
        restore_session(paths)?;
    }
    park_managed_profile_if_owned(paths)?;
    cleanup_stale_diagnostic_profiles(paths)
}

async fn prepare_desktop_launch(
    arguments: &HermesDesktopArgs,
    desktop_executable: Option<&Path>,
    interactive: bool,
    paths: &DesktopPaths,
) -> Result<Option<PreparedDesktopLaunch>, CliError> {
    let Some(discovery) = discover_or_install_harness(HarnessKind::Hermes, &arguments.run)? else {
        return Ok(None);
    };
    validate_desktop_compatibility(
        &discovery.harness.executable,
        &discovery.harness.detected_version,
        arguments.run.allow_unsupported,
        arguments.run.allow_untested,
    )?;
    for warning in &discovery.warnings {
        eprintln!(
            "{}",
            nan_harness_i18n::messages::orchestration_warning(
                nan_harness_i18n::locale(),
                &(warning)
            )
        );
    }
    check_required_runtime(HarnessKind::Hermes)?;
    let mut config =
        credentials::resolve_or_onboard(arguments.run.provider_base_url.clone(), interactive)
            .await?;
    let models = if let Some(models) = config.model_catalog.take() {
        models
    } else {
        discover_models(&config.config).await?
    };
    let manager = PersistenceManager::from_environment()?;
    let remembered_model = if arguments.run.model.is_none() {
        manager
            .last_desktop_selection(DesktopHarnessKind::Hermes)?
            .map(|selection| selection.model)
    } else {
        None
    };
    let selected_model = select_model(
        &models,
        arguments
            .run
            .model
            .as_deref()
            .or(remembered_model.as_deref()),
    )?
    .to_owned();
    crate::runner::validate_direct_chat_gateway_model(&selected_model, arguments.no_chat_gateway)?;
    let context_limit = arguments
        .run
        .context
        .map(|requested| {
            let model = models
                .iter()
                .find(|model| model.id == selected_model)
                .map_or_else(
                    || CodingModelProfile::generic(&selected_model),
                    Clone::clone,
                );
            ContextLimit::for_harness(HarnessKind::Hermes, requested, model.context_window)
        })
        .transpose()
        .map_err(CliError::InvalidPlan)?;
    let gateway = prepare_profile_session_with_limits(
        arguments.no_chat_gateway,
        paths,
        &config.config,
        &models,
        &selected_model,
        !arguments.run.search.no_search,
        ProfileSessionLimits {
            context_limit: context_limit.as_ref(),
            session_max_tokens: arguments.run.session_max_tokens,
        },
    )
    .await?;
    Ok(Some(PreparedDesktopLaunch {
        discovery,
        desktop_executable: desktop_executable.map(Path::to_path_buf),
        launch_arguments: desktop_arguments(paths, &arguments.run.arguments),
        manager,
        selected_model,
        gateway,
    }))
}

fn launch_target(
    cli_executable: &str,
    desktop_executable: Option<&Path>,
    cli_arguments: Vec<String>,
    desktop_arguments: &[String],
) -> (PathBuf, Vec<String>) {
    desktop_executable.map_or_else(
        || (PathBuf::from(cli_executable), cli_arguments),
        |path| (path.to_path_buf(), desktop_arguments.to_vec()),
    )
}

fn validate_desktop_executable(path: &Path) -> Result<PathBuf, HermesDesktopError> {
    if !path.is_absolute() {
        return Err(HermesDesktopError::InvalidDesktopExecutable);
    }
    let canonical =
        fs::canonicalize(path).map_err(|_| HermesDesktopError::InvalidDesktopExecutable)?;
    let metadata =
        fs::metadata(&canonical).map_err(|_| HermesDesktopError::InvalidDesktopExecutable)?;
    if !metadata.is_file() {
        return Err(HermesDesktopError::InvalidDesktopExecutable);
    }
    #[cfg(unix)]
    if metadata.permissions().mode() & 0o111 == 0 {
        return Err(HermesDesktopError::InvalidDesktopExecutable);
    }
    Ok(canonical)
}

#[cfg(test)]
async fn prepare_profile_session(
    no_chat_gateway: bool,
    paths: &DesktopPaths,
    config: &nan_harness_runtime::ResolvedConfig,
    models: &[CodingModelProfile],
    selected_model: &str,
    web_search_enabled: bool,
) -> Result<Option<RunningChatCompletionsGateway>, HermesDesktopError> {
    prepare_profile_session_with_limits(
        no_chat_gateway,
        paths,
        config,
        models,
        selected_model,
        web_search_enabled,
        ProfileSessionLimits {
            context_limit: None,
            session_max_tokens: None,
        },
    )
    .await
}

struct ProfileSessionLimits<'a> {
    context_limit: Option<&'a ContextLimit>,
    session_max_tokens: Option<u64>,
}

async fn prepare_profile_session_with_limits(
    no_chat_gateway: bool,
    paths: &DesktopPaths,
    config: &nan_harness_runtime::ResolvedConfig,
    models: &[CodingModelProfile],
    selected_model: &str,
    web_search_enabled: bool,
    limits: ProfileSessionLimits<'_>,
) -> Result<Option<RunningChatCompletionsGateway>, HermesDesktopError> {
    if no_chat_gateway {
        let profile = create_diagnostic_profile(paths)?;
        write_profile_config(
            &profile,
            &config.provider_base_url,
            models,
            selected_model,
            false,
        )?;
        apply_context_override(&profile, limits.context_limit)?;
        config
            .secrets
            .with_secret(&config.provider_credential_ref, |provider_key| {
                begin_session(paths, &profile, SessionMode::Diagnostic, provider_key)
            })
            .map_err(HermesDesktopError::Secret)??;
        return Ok(None);
    }

    let mut ownership = ensure_managed_profile(paths)?;
    activate_managed_profile(paths, &ownership)?;
    remove_legacy_profile_display_name(&paths.managed_profile)?;
    let result = async {
        let listener = bind_stable_gateway(paths, &mut ownership).await?;
        let running = nan_harness_runtime::start_chat_completions_gateway_with_budget(
            config,
            listener,
            selected_model,
            web_search_enabled,
            limits.session_max_tokens,
        )
        .map_err(HermesDesktopError::Gateway)?;
        if let Err(error) = write_profile_config(
            &paths.managed_profile,
            &running.client_base_url(),
            models,
            selected_model,
            web_search_enabled,
        ) {
            let _ = running.shutdown().await;
            return Err(error);
        }
        apply_context_override(&paths.managed_profile, limits.context_limit)?;
        let setup = running.with_session_token(|token| {
            begin_session(
                paths,
                &paths.managed_profile,
                SessionMode::Persistent,
                token,
            )
        });
        if let Err(error) = setup {
            let _ = running.shutdown().await;
            return Err(error);
        }
        Ok(running)
    }
    .await;
    match result {
        Ok(gateway) => Ok(Some(gateway)),
        Err(error) => {
            restore_session(paths)?;
            park_managed_profile_if_owned(paths)?;
            Err(error)
        }
    }
}

async fn finish_desktop_session(
    lifecycle: Result<LifecycleCompletion, HermesDesktopError>,
    mut gateway: Option<RunningChatCompletionsGateway>,
    paths: &DesktopPaths,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
) -> Result<(i32, Option<nan_harness_runtime::ProviderUsageSnapshot>), HermesDesktopError> {
    let persistent_profile = gateway.is_some();
    let preserve_recovery = matches!(
        lifecycle,
        Ok(LifecycleCompletion::PreserveRecovery(_))
            | Err(HermesDesktopError::UpdateTimedOut | HermesDesktopError::UpdateStillRunning)
    ) || live_update_owner(&paths.update_marker)?.is_some();
    if !preserve_recovery {
        if running_desktop()?.is_some() {
            terminate_desktop().await?;
        }
        restore_session(paths)?;
        if persistent_profile {
            park_managed_profile(paths)?;
        }
    }

    let shutdown_result = if let Some(running) = gateway.take() {
        running.shutdown_with_usage().await.map(Some)
    } else {
        Ok(None)
    };
    let usage = match shutdown_result {
        Ok(Some((diagnostics, usage))) => {
            append_diagnostics(bridge_diagnostics, diagnostics);
            Some(usage)
        }
        Err(error) if lifecycle.is_ok() => return Err(HermesDesktopError::Gateway(error)),
        Ok(None) | Err(_) => None,
    };

    let exit_code = match lifecycle? {
        LifecycleCompletion::Closed(exit_code)
        | LifecycleCompletion::PreserveRecovery(exit_code) => exit_code,
    };
    Ok((exit_code, usage))
}

#[cfg(test)]
mod launch_target_tests {
    use super::launch_target;
    use super::validate_desktop_executable;
    use nan_harness_core::HarnessKind;
    use nan_harness_runtime::{DiscoveryOptions, inspect_harness};
    use std::path::{Path, PathBuf};

    #[test]
    fn desktop_override_keeps_cli_discovery_and_removes_cli_arguments() {
        let (executable, arguments) = launch_target(
            "/private/bin/hermes",
            Some(Path::new("/private/apps/hermes")),
            vec!["desktop".into(), "--skip-build".into()],
            &[],
        );
        assert_eq!(executable, PathBuf::from("/private/apps/hermes"));
        assert!(arguments.is_empty());
    }

    #[test]
    fn default_launch_still_uses_cli_and_desktop_subcommand() {
        let (executable, arguments) = launch_target(
            "/private/bin/hermes",
            None,
            vec!["desktop".into(), "--skip-build".into()],
            &["--user-flag".into()],
        );
        assert_eq!(executable, PathBuf::from("/private/bin/hermes"));
        assert_eq!(arguments, ["desktop", "--skip-build"]);
    }

    #[cfg(unix)]
    #[test]
    fn synthetic_cli_and_gui_fixtures_receive_separate_arguments() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;

        let directory = tempfile::tempdir().expect("fixture directory");
        let cli_log = directory.path().join("cli.log");
        let gui_log = directory.path().join("gui.log");
        let cli = directory.path().join("hermes-cli");
        let gui = directory.path().join("hermes-desktop");
        for (path, log) in [(&cli, &cli_log), (&gui, &gui_log)] {
            std::fs::write(
                path,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nif [ \"$1\" = \"--version\" ]; then printf 'Hermes 0.21.0\\n'; fi\n",
                    log.display()
                ),
            )
            .expect("fixture script");
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
                .expect("fixture executable");
        }
        let discovery = inspect_harness(HarnessKind::Hermes, &cli, DiscoveryOptions::default())
            .expect("CLI fixture should pass runtime discovery");
        assert_eq!(discovery.harness.executable, cli.to_string_lossy());
        let (selected, arguments) = launch_target(
            cli.to_str().expect("UTF-8 fixture path"),
            Some(&gui),
            vec!["desktop".into(), "--skip-build".into()],
            &["--user-flag".into()],
        );
        Command::new(&selected)
            .args(&arguments)
            .status()
            .expect("GUI fixture should run");
        assert_eq!(
            std::fs::read_to_string(cli_log).expect("CLI log"),
            "--version\n"
        );
        assert_eq!(
            std::fs::read_to_string(gui_log).expect("GUI log"),
            "--user-flag\n"
        );
    }

    #[test]
    fn explicit_desktop_path_requires_absolute_regular_executable() {
        let directory = tempfile::tempdir().expect("fixture directory");
        let file = directory.path().join("hermes-desktop");
        std::fs::write(&file, b"fixture").expect("fixture file");
        assert!(validate_desktop_executable(&directory.path().join("missing")).is_err());
        assert!(validate_desktop_executable(Path::new("relative/hermes")).is_err());
        assert!(validate_desktop_executable(directory.path()).is_err());
        #[cfg(unix)]
        assert!(validate_desktop_executable(&file).is_err());
        #[cfg(windows)]
        assert!(validate_desktop_executable(&file).is_ok());
    }
}
