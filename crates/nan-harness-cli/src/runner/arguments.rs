#[allow(clippy::wildcard_imports)]
use super::*;

pub(super) fn command_working_directory(cli: &Cli) -> Result<Option<PathBuf>, CliError> {
    if harness_run_arguments(cli).is_some() || matches!(cli.command, Command::Doctor(_)) {
        return std::env::current_dir()
            .map(Some)
            .map_err(CliError::CurrentDirectory);
    }
    Ok(None)
}

pub(crate) fn harness_run_arguments(cli: &Cli) -> Option<(HarnessKind, &HarnessRunArgs)> {
    match &cli.command {
        Command::Claude(arguments) => Some((HarnessKind::ClaudeCode, &arguments.run)),
        Command::Codex(arguments) => Some((HarnessKind::Codex, &arguments.run)),
        Command::OpenCode(arguments) | Command::OpenCode2(arguments) => {
            Some((HarnessKind::OpenCode, &arguments.run))
        }
        Command::Mimo(arguments) => Some((HarnessKind::MimoCode, &arguments.run)),
        Command::ZCode(arguments) => Some((HarnessKind::ZCode, &arguments.run)),
        Command::Hermes(arguments) => Some((HarnessKind::Hermes, &arguments.run)),
        Command::HermesDesktop(arguments) => Some((HarnessKind::Hermes, &arguments.run)),
        Command::Pi(arguments) | Command::GentleShell(arguments) => {
            Some((HarnessKind::Pi, &arguments.run))
        }
        Command::Omp(arguments) => Some((HarnessKind::Omp, &arguments.run)),
        Command::Prime(arguments) => Some((HarnessKind::PrimeAgent, &arguments.run)),
        Command::DeepSeek(arguments) => Some((HarnessKind::DeepSeekHarness, &arguments.run)),
        Command::OpenClaw(arguments) => Some((HarnessKind::OpenClaw, &arguments.run)),
        Command::Cline(arguments) => Some((HarnessKind::Cline, &arguments.run)),
        Command::Qwen(arguments) => Some((HarnessKind::QwenCode, &arguments.run)),
        Command::Kimi(arguments) => Some((HarnessKind::KimiCode, &arguments.run)),
        Command::Vibe(arguments) => Some((HarnessKind::MistralVibe, &arguments.run)),
        Command::Aider(arguments) => Some((HarnessKind::Aider, &arguments.run)),
        Command::Goose(arguments) => Some((HarnessKind::Goose, &arguments.run)),
        Command::Fx(arguments) => Some((HarnessKind::Fx, &arguments.run)),
        Command::ChatGptDesktop(_)
        | Command::ClaudeDesktop(_)
        | Command::PenDesktop(_)
        | Command::ZedDesktop(_)
        | Command::Doctor(_)
        | Command::Auth { .. }
        | Command::Config(_)
        | Command::Update
        | Command::Search { .. }
        | Command::Uninstall(_)
        | Command::Telemetry { .. }
        | Command::Language { .. }
        | Command::Completions { .. }
        | Command::Diagnostics { .. }
        | Command::Coordinator
        | Command::RecordInstallation(_) => None,
    }
}

pub(crate) fn interactive_mode(cli: &Cli, terminal_interactive: bool) -> bool {
    terminal_interactive
        && !harness_run_arguments(cli)
            .is_some_and(|(kind, arguments)| non_interactive_mode(kind, arguments))
}

fn non_interactive_mode(kind: HarnessKind, arguments: &HarnessRunArgs) -> bool {
    match kind {
        HarnessKind::ClaudeCode | HarnessKind::Pi | HarnessKind::Omp | HarnessKind::PrimeAgent => {
            has_any_flag(&arguments.arguments, &["-p", "--print"])
        }
        HarnessKind::Hermes => {
            has_subcommand(&arguments.arguments, &["chat"])
                && has_any_flag(&arguments.arguments, &["-q", "--query"])
        }
        HarnessKind::DeepSeekHarness => {
            has_option_value(&arguments.arguments, "--profile", "headless")
        }
        HarnessKind::OpenClaw => {
            has_subcommand(&arguments.arguments, &["agent"])
                && has_any_flag(&arguments.arguments, &["-m", "--message"])
        }
        HarnessKind::Cline => has_any_flag(&arguments.arguments, &["--json"]),
        HarnessKind::ZCode => has_any_flag(&arguments.arguments, &["-p", "--prompt", "--target"]),
        HarnessKind::QwenCode | HarnessKind::KimiCode => {
            has_any_flag(&arguments.arguments, &["-p", "--prompt"])
        }
        HarnessKind::MistralVibe => {
            has_any_flag(&arguments.arguments, &["-p", "--prompt", "--prompt-file"])
        }
        HarnessKind::Aider => has_any_flag(&arguments.arguments, &["-m", "--message"]),
        HarnessKind::Codex => has_subcommand(&arguments.arguments, &["exec", "review"]),
        HarnessKind::OpenCode | HarnessKind::MimoCode | HarnessKind::Goose => {
            has_subcommand(&arguments.arguments, &["run"])
        }
        HarnessKind::Fx => has_subcommand(&arguments.arguments, &["ask"]),
    }
}

fn has_any_flag(arguments: &[String], flags: &[&str]) -> bool {
    arguments.iter().any(|argument| {
        flags.iter().any(|flag| {
            argument == flag
                || (flag.starts_with("--")
                    && argument
                        .strip_prefix(flag)
                        .is_some_and(|suffix| suffix.starts_with('=')))
        })
    })
}

fn has_subcommand(arguments: &[String], subcommands: &[&str]) -> bool {
    arguments
        .first()
        .is_some_and(|argument| subcommands.iter().any(|subcommand| argument == subcommand))
}

fn has_option_value(arguments: &[String], option: &str, value: &str) -> bool {
    let inline = format!("{option}={value}");
    arguments
        .windows(2)
        .any(|pair| pair[0] == option && pair[1] == value)
        || arguments.iter().any(|argument| argument == &inline)
}

pub(crate) const fn direct_chat_gateway_disabled(cli: &Cli) -> bool {
    match &cli.command {
        Command::OpenCode(arguments) | Command::OpenCode2(arguments) => arguments.no_chat_gateway,
        Command::Mimo(arguments)
        | Command::ZCode(arguments)
        | Command::Hermes(arguments)
        | Command::Pi(arguments)
        | Command::GentleShell(arguments)
        | Command::Omp(arguments)
        | Command::Prime(arguments)
        | Command::DeepSeek(arguments)
        | Command::OpenClaw(arguments)
        | Command::Cline(arguments)
        | Command::Qwen(arguments)
        | Command::Kimi(arguments)
        | Command::Vibe(arguments)
        | Command::Aider(arguments)
        | Command::Goose(arguments) => arguments.no_chat_gateway,
        Command::HermesDesktop(arguments) => arguments.no_chat_gateway,
        Command::Claude(_)
        | Command::ChatGptDesktop(_)
        | Command::ClaudeDesktop(_)
        | Command::PenDesktop(_)
        | Command::ZedDesktop(_)
        | Command::Codex(_)
        | Command::Fx(_)
        | Command::Doctor(_)
        | Command::Auth { .. }
        | Command::Config(_)
        | Command::Update
        | Command::Search { .. }
        | Command::Uninstall(_)
        | Command::Telemetry { .. }
        | Command::Language { .. }
        | Command::Completions { .. }
        | Command::Diagnostics { .. }
        | Command::Coordinator
        | Command::RecordInstallation(_) => false,
    }
}

/// Validates launch-only limits before discovery, onboarding, or configuration
/// mutation begins.
pub(crate) fn validate_limit_request(
    kind: HarnessKind,
    session_max_tokens: Option<u64>,
    context: Option<u64>,
    no_chat_gateway: bool,
) -> Result<(), CliError> {
    if kind == HarnessKind::ZCode && no_chat_gateway {
        return Err(CliError::InvalidPlan(PlanError::InvalidField {
            field: "transport",
            message: nan_harness_i18n::DiagnosticText::new(
                nan_harness_i18n::messages::detail_zcode_requires_chat_gateway,
            ),
        }));
    }
    if let Some(tokens) = session_max_tokens
        && tokens == 0
    {
        return Err(CliError::InvalidPlan(PlanError::InvalidField {
            field: "sessionMaxTokens",
            message: nan_harness_i18n::DiagnosticText::new(
                nan_harness_i18n::messages::detail_must_be_a_positive_token_count,
            ),
        }));
    }
    if session_max_tokens.is_some() && no_chat_gateway {
        return Err(CliError::InvalidPlan(PlanError::InvalidField {
            field: "sessionMaxTokens",
            message: nan_harness_i18n::DiagnosticText::new(
                nan_harness_i18n::messages::detail_context_requires_gateway,
            ),
        }));
    }
    if let Some(tokens) = context {
        if tokens == 0 {
            return Err(CliError::InvalidPlan(PlanError::InvalidField {
                field: "context",
                message: nan_harness_i18n::DiagnosticText::new(
                    nan_harness_i18n::messages::detail_must_be_a_positive_token_count,
                ),
            }));
        }
        if !matches!(
            kind,
            HarnessKind::ClaudeCode
                | HarnessKind::Codex
                | HarnessKind::OpenCode
                | HarnessKind::MimoCode
                | HarnessKind::Hermes
                | HarnessKind::Pi
                | HarnessKind::Omp
                | HarnessKind::PrimeAgent
                | HarnessKind::QwenCode
                | HarnessKind::KimiCode
                | HarnessKind::MistralVibe
                | HarnessKind::Aider
                | HarnessKind::Goose
        ) {
            return Err(CliError::InvalidPlan(PlanError::InvalidField {
                field: "context",
                message: nan_harness_i18n::DiagnosticText::new(|locale| {
                    nan_harness_i18n::messages::detail_context_unsupported(locale, &kind)
                }),
            }));
        }
    }
    Ok(())
}

/// Whether a launch may use `model_id`. A model that NaN serves only on
/// `/v1/responses` cannot run when the launch sends requests straight to NaN's
/// chat endpoint, where its tools fail.
pub(super) fn direct_chat_gateway_accepts_model(model_id: &str, no_chat_gateway: bool) -> bool {
    let requires_responses = coding_model_profile(model_id)
        .is_some_and(|profile| profile.inference_api == InferenceApi::Responses);
    !(no_chat_gateway && requires_responses)
}

pub(crate) fn validate_direct_chat_gateway_model(
    model_id: &str,
    no_chat_gateway: bool,
) -> Result<(), CliError> {
    if !direct_chat_gateway_accepts_model(model_id, no_chat_gateway) {
        return Err(CliError::InvalidPlan(PlanError::InvalidField {
            field: "transport",
            message: nan_harness_i18n::DiagnosticText::new(
                nan_harness_i18n::messages::detail_model_requires_chat_gateway,
            ),
        }));
    }
    Ok(())
}

pub(super) const fn direct_chat_gateway_notice(
    disabled: bool,
    dry_run: bool,
) -> Option<&'static str> {
    if !disabled {
        None
    } else if dry_run {
        Some(
            "note: Chat Completions gateway would be disabled for this launch. The harness would receive the provider credential directly; usage accounting and gateway-dependent features would be unavailable.",
        )
    } else {
        Some(
            "warning: Chat Completions gateway disabled for this launch. The harness will receive the provider credential directly; usage accounting and gateway-dependent features are unavailable.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::interactive_mode;
    use crate::app::Cli;
    use clap::Parser as _;

    #[test]
    fn detects_explicit_non_interactive_modes() {
        for (harness, arguments) in [
            ("claude", ["-p", "Hello"].as_slice()),
            ("pi", ["--print", "Hello"].as_slice()),
            ("omp", ["-p", "Hello"].as_slice()),
            ("prime-agent", ["--print", "Hello"].as_slice()),
            ("hermes", ["chat", "--query", "Hello"].as_slice()),
            ("dsh", ["--profile", "headless", "Hello"].as_slice()),
            ("openclaw", ["agent", "--message", "Hello"].as_slice()),
            ("cline", ["--json", "Hello"].as_slice()),
            ("qwen", ["--prompt=Hello"].as_slice()),
            ("kimi", ["--prompt", "Hello"].as_slice()),
            ("vibe", ["--trust", "-p", "Hello"].as_slice()),
            ("zcode", ["--prompt", "Hello"].as_slice()),
            ("zai", ["--target", "synthetic-target"].as_slice()),
            ("aider", ["--message", "Hello"].as_slice()),
            ("goose", ["run", "--text", "Hello"].as_slice()),
            ("codex", ["exec", "Hello"].as_slice()),
            ("codex", ["review", "HEAD~1"].as_slice()),
            ("opencode", ["run", "Hello"].as_slice()),
            ("mimo", ["run", "Hello"].as_slice()),
            ("fx", ["ask", "Hello"].as_slice()),
        ] {
            let mut argv = vec!["nanh", harness, "--"];
            argv.extend(arguments);
            let cli = Cli::try_parse_from(argv).expect("harness arguments should parse");
            assert!(
                !interactive_mode(&cli, true),
                "expected {harness} {arguments:?} to be non-interactive"
            );
        }
    }

    #[test]
    fn keeps_interactive_modes_interactive() {
        for argv in [
            vec!["nanh", "claude"],
            vec!["nanh", "pi"],
            vec!["nanh", "pi", "--", "Hello"],
            vec!["nanh", "omp"],
            vec!["nanh", "prime-agent"],
            vec!["nanh", "codex", "--", "Hello"],
            vec!["nanh", "opencode", "--", "Hello"],
            vec!["nanh", "hermes", "--", "chat"],
            vec!["nanh", "dsh", "--", "--profile", "default"],
            vec!["nanh", "openclaw", "--", "agent"],
            vec!["nanh", "cline", "--", "--timeout", "60"],
            vec!["nanh", "qwen", "--", "--safe-mode"],
            vec!["nanh", "fx", "--", "Hello"],
            vec!["nanh", "kimi", "--", "--model", "Hello"],
            vec!["nanh", "aider", "--", "--no-auto-commits"],
            vec!["nanh", "goose", "--", "session"],
        ] {
            let cli = Cli::try_parse_from(argv).expect("harness arguments should parse");
            assert!(interactive_mode(&cli, true));
        }
    }

    #[test]
    fn terminal_state_still_controls_interactivity() {
        let cli = Cli::try_parse_from(["nanh", "pi", "--", "-p", "Hello"])
            .expect("harness arguments should parse");

        assert!(!interactive_mode(&cli, false));
    }
}
