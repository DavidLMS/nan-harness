use super::arguments::{
    direct_chat_gateway_disabled, direct_chat_gateway_notice, validate_direct_chat_gateway_model,
    validate_limit_request,
};
use super::discovery::{discovery_options, locate_or_install_harness};
use super::models::{
    LaunchModel, LaunchModelSource, fallback_model, format_exit_bookend,
    format_launch_announcement, model_for_launch, should_attempt_fallback, successful_selection,
};
use super::personality::{random_startup_message, random_success_message};
use super::resolution::{
    generate_launch_id, offline_requested_model, resolve_explicit_model, valid_model_profile,
};
use super::signals::install_signal_handlers;
#[allow(clippy::wildcard_imports)]
use super::*;

#[derive(Clone, Copy)]
pub(super) struct HarnessRunMode {
    disable_direct_chat_gateway: bool,
    interactive: bool,
}

mod gentle_shell;

pub(super) async fn run_simple_harness(
    cli: &Cli,
    interactive: bool,
    working_directory: &Path,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
) -> Option<Result<i32, RunError>> {
    if let Command::GentleShell(arguments) = &cli.command {
        return Some(
            gentle_shell::run(
                arguments,
                interactive,
                working_directory,
                bridge_diagnostics,
            )
            .await,
        );
    }
    let (kind, arguments, adapter): (HarnessKind, &HarnessRunArgs, &dyn HarnessAdapter) = match &cli
        .command
    {
        Command::Claude(arguments) => (HarnessKind::ClaudeCode, &arguments.run, &ClaudeCodeAdapter),
        Command::Codex(arguments) => (HarnessKind::Codex, &arguments.run, &CodexAdapter),
        Command::OpenCode(arguments) | Command::OpenCode2(arguments) => {
            (HarnessKind::OpenCode, &arguments.run, &OpenCodeAdapter)
        }
        Command::Mimo(arguments) => (HarnessKind::MimoCode, &arguments.run, &MimoCodeAdapter),
        Command::ZCode(arguments) => (HarnessKind::ZCode, &arguments.run, &ZCodeAdapter),
        Command::Hermes(arguments) => (HarnessKind::Hermes, &arguments.run, &HermesAdapter),
        Command::Pi(arguments) => (HarnessKind::Pi, &arguments.run, &PiAdapter),
        Command::Omp(arguments) => (HarnessKind::Omp, &arguments.run, &OmpAdapter),
        Command::Prime(arguments) => (HarnessKind::PrimeAgent, &arguments.run, &PrimeAgentAdapter),
        Command::DeepSeek(arguments) => (
            HarnessKind::DeepSeekHarness,
            &arguments.run,
            &DeepSeekHarnessAdapter,
        ),
        Command::OpenClaw(arguments) => (HarnessKind::OpenClaw, &arguments.run, &OpenClawAdapter),
        Command::Cline(arguments) => (HarnessKind::Cline, &arguments.run, &ClineAdapter),
        Command::Qwen(arguments) => (HarnessKind::QwenCode, &arguments.run, &QwenCodeAdapter),
        Command::Kimi(arguments) => (HarnessKind::KimiCode, &arguments.run, &KimiCodeAdapter),
        Command::Vibe(arguments) => (
            HarnessKind::MistralVibe,
            &arguments.run,
            &MistralVibeAdapter,
        ),
        Command::Aider(arguments) => (HarnessKind::Aider, &arguments.run, &AiderAdapter),
        Command::Goose(arguments) => (HarnessKind::Goose, &arguments.run, &GooseAdapter),
        Command::Fx(arguments) => (HarnessKind::Fx, &arguments.run, &FxAdapter),
        _ => return None,
    };
    let mode = HarnessRunMode {
        disable_direct_chat_gateway: direct_chat_gateway_disabled(cli),
        interactive,
    };
    if let Err(error) = validate_limit_request(
        kind,
        arguments.session_max_tokens,
        arguments.context,
        mode.disable_direct_chat_gateway,
    ) {
        return Some(Err(error.into()));
    }
    if let Err(error) = validate_direct_chat_gateway_model(
        &model_for_launch(kind, arguments).id,
        mode.disable_direct_chat_gateway,
    ) {
        return Some(Err(error.into()));
    }
    let selected;
    let arguments = if let Command::OpenCode(options) | Command::OpenCode2(options) = &cli.command {
        let alias = matches!(cli.command, Command::OpenCode2(_));
        if alias && options.major == Some(1) {
            return Some(Err(commands::opencode_selection::selection_error().into()));
        }
        let major = if alias { Some(2) } else { options.major };
        let path = match commands::opencode_selection::resolve(
            arguments.executable.as_deref(),
            major,
            arguments.dry_run,
            interactive,
        ) {
            Ok(Some(path)) => path,
            Ok(None) => return Some(Ok(0)),
            Err(error) => return Some(Err(error.into())),
        };
        selected = HarnessRunArgs {
            executable: Some(path),
            ..arguments.clone()
        };
        &selected
    } else {
        arguments
    };
    Some(
        run_harness(
            kind,
            arguments,
            adapter,
            mode,
            working_directory,
            bridge_diagnostics,
        )
        .await,
    )
}

pub(super) async fn run_harness(
    kind: HarnessKind,
    arguments: &HarnessRunArgs,
    adapter: &dyn HarnessAdapter,
    mode: HarnessRunMode,
    working_directory: &Path,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
) -> Result<i32, RunError> {
    let Some(executable) = locate_or_install_harness(kind, arguments)? else {
        return Ok(0);
    };
    if arguments.dry_run {
        let discovery = inspect_harness(kind, &executable, discovery_options(arguments))
            .map_err(CliError::Discovery)?;
        for warning in discovery.terminal_warnings(nan_harness_i18n::locale()) {
            eprintln!(
                "{}",
                nan_harness_i18n::messages::harness_warning(nan_harness_i18n::locale(), &(warning))
            );
        }
        return run_discovered_harness(
            arguments,
            adapter,
            mode,
            None,
            working_directory,
            bridge_diagnostics,
            &discovery,
        )
        .await
        .map_err(|error| RunError::after_discovery(error, discovery.harness));
    }

    let options = discovery_options(arguments);
    let inspection =
        tokio::task::spawn_blocking(move || inspect_harness(kind, &executable, options));
    let launch_preparation =
        prepare_terminal_launch(arguments.provider_base_url.clone(), mode.interactive);
    let (inspection, launch_preparation) = tokio::join!(inspection, launch_preparation);
    let inspection = inspection.map_err(CliError::PreflightTaskFailed)?;
    let launch_preparation = match launch_preparation {
        Err(error @ CliError::Credential(_)) => return Err(error.into()),
        result => result,
    };
    let discovery = inspection.map_err(CliError::Discovery)?;
    for warning in discovery.terminal_warnings(nan_harness_i18n::locale()) {
        eprintln!(
            "{}",
            nan_harness_i18n::messages::harness_warning(nan_harness_i18n::locale(), &(warning))
        );
    }
    let result = match launch_preparation {
        Ok(launch) => {
            run_discovered_harness(
                arguments,
                adapter,
                mode,
                Some(&launch),
                working_directory,
                bridge_diagnostics,
                &discovery,
            )
            .await
        }
        Err(error) => Err(error),
    };
    result.map_err(|error| RunError::after_discovery(error, discovery.harness))
}

#[derive(Debug)]
struct PreparedTerminalLaunch {
    config: nan_harness_runtime::ResolvedConfig,
    model_catalog: Vec<CodingModelProfile>,
}

async fn prepare_terminal_launch(
    provider_base_url: Option<String>,
    interactive: bool,
) -> Result<PreparedTerminalLaunch, CliError> {
    let mut launch_config: commands::credentials::ResolvedLaunchConfig =
        commands::credentials::resolve_or_onboard(provider_base_url, interactive).await?;
    let model_catalog = match launch_config.model_catalog.take() {
        Some(models) => models,
        None => LaunchSession::new(&launch_config.config)
            .model_catalog()
            .await?
            .to_vec(),
    };
    Ok(PreparedTerminalLaunch {
        config: launch_config.config,
        model_catalog,
    })
}

async fn run_discovered_harness(
    arguments: &HarnessRunArgs,
    adapter: &dyn HarnessAdapter,
    mode: HarnessRunMode,
    launch: Option<&PreparedTerminalLaunch>,
    working_directory: &Path,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
    discovery: &DiscoveryReport,
) -> Result<i32, CliError> {
    let kind = discovery.harness.kind;
    let working_directory = working_directory.to_string_lossy().into_owned();
    let launch_id = generate_launch_id()?;
    let mut launch_model = model_for_launch(kind, arguments);
    if let Some(notice) =
        direct_chat_gateway_notice(mode.disable_direct_chat_gateway, arguments.dry_run)
    {
        eprintln!("{notice}");
    }
    if arguments.dry_run {
        return print_dry_run_plan(
            adapter,
            &launch_id,
            &discovery.harness,
            &launch_model,
            arguments,
            &working_directory,
        );
    }

    check_required_runtime(kind)?;
    let launch_config = launch.ok_or(CliError::CredentialInvariant)?;
    let (session, resolved_model) =
        prepare_launch_session(kind, &mut launch_model, launch_config).await?;
    let plan = build_launch_plan(
        adapter,
        &launch_id,
        &discovery.harness,
        resolved_model,
        arguments,
        &working_directory,
    )?;
    let cancellation = CancellationToken::new();
    let signal_task = install_signal_handlers(cancellation.clone());
    let supervisor = if mode.disable_direct_chat_gateway {
        Supervisor::new().without_direct_chat_gateway()
    } else {
        Supervisor::new()
    };
    if let Some(message) = random_startup_message(mode.interactive) {
        eprintln!();
        eprintln!("{message}");
        eprintln!();
    }
    eprintln!("{}", format_launch_announcement(kind, &launch_model));
    let execution = execute_with_fallback(
        &supervisor,
        &plan,
        &session,
        &cancellation,
        &launch_model,
        mode.disable_direct_chat_gateway,
        kind,
        adapter,
        &launch_id,
        &discovery.harness,
        arguments,
        &working_directory,
    )
    .await;
    signal_task.abort();
    let (report, effective_launch_model) = execution?;
    finish_harness_run(
        kind,
        &effective_launch_model,
        mode.interactive,
        report,
        bridge_diagnostics,
    )
}

pub(super) fn build_launch_plan(
    adapter: &dyn HarnessAdapter,
    launch_id: &LaunchId,
    harness: &DetectedHarness,
    model: ResolvedModel,
    arguments: &HarnessRunArgs,
    working_directory: &str,
) -> Result<LaunchPlan, CliError> {
    let context_limit = arguments
        .context
        .map(|requested| {
            let profile = valid_model_profile(&model.resolved_id)?;
            nan_harness_core::ContextLimit::for_harness(
                adapter.kind(),
                requested,
                profile.context_window,
            )
            .map_err(CliError::InvalidPlan)
        })
        .transpose()?;
    let context = PlanContext {
        launch_id: launch_id.clone(),
        harness: harness.clone(),
        model,
        working_directory: working_directory.to_owned(),
        user_arguments: arguments.arguments.clone(),
        web_search_policy: web_search_policy(arguments),
        media: commands::media_policy::launch_media(
            adapter.kind(),
            arguments,
            &std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(PathBuf::from)
                .unwrap_or_default(),
            Path::new(working_directory),
        ),
        observability_format: ObservabilityFormat::Human,
        session_max_tokens: arguments.session_max_tokens,
        context_limit,
    };
    build_validated_plan(adapter, &context).map_err(CliError::InvalidPlan)
}

pub(super) fn print_dry_run_plan(
    adapter: &dyn HarnessAdapter,
    launch_id: &LaunchId,
    harness: &DetectedHarness,
    launch_model: &LaunchModel,
    arguments: &HarnessRunArgs,
    working_directory: &str,
) -> Result<i32, CliError> {
    let plan = build_launch_plan(
        adapter,
        launch_id,
        harness,
        offline_requested_model(launch_model)?,
        arguments,
        working_directory,
    )?;
    let normalized = serde_json::to_string_pretty(&plan).map_err(CliError::SerializePlan)?;
    println!("{normalized}");
    Ok(0)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn execute_with_fallback(
    supervisor: &Supervisor,
    plan: &LaunchPlan,
    session: &LaunchSession<'_>,
    cancellation: &CancellationToken,
    launch_model: &LaunchModel,
    disable_direct_chat_gateway: bool,
    kind: HarnessKind,
    adapter: &dyn HarnessAdapter,
    launch_id: &LaunchId,
    harness: &DetectedHarness,
    arguments: &HarnessRunArgs,
    working_directory: &str,
) -> Result<(nan_harness_runtime::ExecutionReport, LaunchModel), CliError> {
    let result = supervisor
        .execute_in_session(plan, session, cancellation)
        .await;
    let error = match result {
        Ok(report) => return Ok((report, launch_model.clone())),
        Err(error) => error,
    };
    let fallback =
        fallback_for_error(session, launch_model, &error, disable_direct_chat_gateway).await;
    let Some(fallback) = fallback else {
        return Err(error.into());
    };

    eprintln!(
        "{}", nan_harness_i18n::messages::harness_warning_model_is_no_longer_available_for_this_credential_using(nan_harness_i18n::locale(), &(fallback.id), &(launch_model.id)));
    let fallback_plan = build_launch_plan(
        adapter,
        launch_id,
        harness,
        offline_requested_model(&fallback)?,
        arguments,
        working_directory,
    )?;
    eprintln!("{}", format_launch_announcement(kind, &fallback));
    let report = supervisor
        .execute_in_session(&fallback_plan, session, cancellation)
        .await?;
    Ok((report, fallback))
}

pub(super) async fn fallback_for_error(
    session: &LaunchSession<'_>,
    launch_model: &LaunchModel,
    error: &RuntimeError,
    disable_direct_chat_gateway: bool,
) -> Option<LaunchModel> {
    if !should_attempt_fallback(launch_model, error) {
        return None;
    }
    let models = session.model_catalog().await.ok()?;
    fallback_model(launch_model, error, models, disable_direct_chat_gateway)
}

async fn prepare_launch_session<'a>(
    kind: HarnessKind,
    launch_model: &mut LaunchModel,
    launch_config: &'a PreparedTerminalLaunch,
) -> Result<(LaunchSession<'a>, ResolvedModel), CliError> {
    let config = &launch_config.config;
    let initial_session =
        LaunchSession::with_model_catalog(config, launch_config.model_catalog.clone());
    if launch_model.source != LaunchModelSource::Explicit {
        return Ok((initial_session, offline_requested_model(launch_model)?));
    }

    let _ = valid_model_profile(&launch_model.id)?;
    let resolution =
        resolve_explicit_model(kind, launch_model, initial_session.model_catalog().await?)?;
    if let Some(warning) = resolution.warning {
        eprintln!("{warning}");
    }
    if resolution.undiscovered {
        launch_model.source = LaunchModelSource::ExplicitUndiscovered;
    }
    Ok((
        LaunchSession::with_model_catalog(config, resolution.catalog),
        resolution.model,
    ))
}

pub(super) fn finish_harness_run(
    kind: HarnessKind,
    effective_launch_model: &LaunchModel,
    interactive: bool,
    report: nan_harness_runtime::ExecutionReport,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
) -> Result<i32, CliError> {
    usage_evidence::write_if_configured(&report).map_err(CliError::UsageEvidence)?;
    let usage_summary = usage_summary::render(&report);
    if let Some((exit_line, doctor_line)) =
        format_exit_bookend(kind, report.outcome, report.exit_code)
    {
        eprintln!("{exit_line}");
        eprintln!("{doctor_line}");
    }
    if let Some(selection) = successful_selection(kind, effective_launch_model, &report)
        && let Ok(manager) = PersistenceManager::from_environment()
        && let Err(error) = manager.save_last_selection(kind, &selection.model, selection.reasoning)
    {
        eprintln!(
            "{}",
            nan_harness_i18n::messages::harness_warning_could_not_save_the_last_model(
                nan_harness_i18n::locale(),
                &(nan_harness_i18n::TerminalMessage::terminal_message(
                    &error,
                    nan_harness_i18n::locale()
                )),
                &(kind)
            )
        );
    }
    bridge_diagnostics.extend(report.bridge_diagnostics);
    if let Some(usage_summary) = usage_summary {
        eprintln!();
        eprintln!("{usage_summary}");
    }
    if let Some(message) = random_success_message(interactive, report.outcome) {
        eprintln!();
        eprintln!("{message}");
        eprintln!();
    }
    Ok(report.exit_code)
}

pub(crate) const fn web_search_policy(arguments: &HarnessRunArgs) -> WebSearchPolicy {
    if arguments.search.no_search {
        WebSearchPolicy::Disabled
    } else if arguments.search.force_search {
        WebSearchPolicy::Force
    } else {
        WebSearchPolicy::Auto
    }
}
