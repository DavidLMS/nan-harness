use crate::conformance::{RunKind, ScriptedToolCall, headless_arguments};
#[cfg(unix)]
use crate::conformance::{TEST_CREDENTIAL, conformance_command};
use nan_harness_core::HarnessKind;
use serde_json::json;
use std::ffi::OsString;
use std::path::Path;

fn exact_args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn tool_run_kind() -> RunKind {
    RunKind::Tool(ScriptedToolCall {
        name: "read_file".to_owned(),
        input: json!({"path": "fixture.txt"}),
        result_expected: true,
    })
}

fn external_run_kind() -> RunKind {
    RunKind::External {
        tool: "DesignSync".to_owned(),
        arguments: vec!["--fixture".to_owned(), "http://fixture".to_owned()],
        enabled_tools: vec!["DesignSync".to_owned(), "read_file".to_owned()],
    }
}

fn cline_expected_arguments(prompt: &str, workspace: &Path) -> Vec<OsString> {
    let mut arguments = exact_args(&["--act", "--auto-approve", "true", "--cwd"]);
    arguments.push(workspace.as_os_str().to_owned());
    arguments.extend(exact_args(&["--json", "--timeout", "60", prompt]));
    arguments
}

#[test]
fn cline_headless_arguments_are_exact_for_every_run_kind() {
    let workspace = tempfile::tempdir().expect("workspace should exist");
    let cases = [
        (RunKind::Inventory, "INVENTORY"),
        (tool_run_kind(), "TOOL"),
        (RunKind::Sentinel, "SENTINEL"),
        (external_run_kind(), "EXTERNAL"),
    ];

    for (run_kind, marker) in cases {
        let prompt = match &run_kind {
            RunKind::Inventory | RunKind::Sentinel => {
                format!("Reply exactly {marker} without using tools.")
            }
            RunKind::Tool(tool) => format!(
                "Use the {} tool exactly once, wait for its result, then reply exactly {marker}.",
                tool.name
            ),
            RunKind::External { tool, .. } => format!(
                "Run the deterministic {tool} authorization scenario, report its controlled prerequisite, then reply exactly {marker}."
            ),
        };

        assert_eq!(
            headless_arguments(
                HarnessKind::Cline,
                &run_kind,
                marker,
                workspace.path(),
                false
            ),
            cline_expected_arguments(&prompt, workspace.path())
        );
    }
}

#[test]
fn claude_headless_arguments_are_exact_for_every_run_kind() {
    let workspace = tempfile::tempdir().expect("workspace should exist");
    let cases = [
        (
            RunKind::Inventory,
            exact_args(&[
                "-p",
                "Reply exactly INVENTORY without using tools.",
                "--permission-mode",
                "bypassPermissions",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
                "--max-turns",
                "12",
            ]),
        ),
        (
            tool_run_kind(),
            exact_args(&[
                "-p",
                "Use the read_file tool exactly once, wait for its result, then reply exactly TOOL.",
                "--permission-mode",
                "bypassPermissions",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
                "--max-turns",
                "12",
                "--tools",
                "read_file",
                "--allowedTools",
                "read_file",
            ]),
        ),
        (
            RunKind::Sentinel,
            exact_args(&[
                "-p",
                "Reply exactly SENTINEL without using tools.",
                "--permission-mode",
                "bypassPermissions",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
                "--max-turns",
                "12",
            ]),
        ),
        (
            external_run_kind(),
            exact_args(&[
                "-p",
                "Run the deterministic DesignSync authorization scenario, report its controlled prerequisite, then reply exactly EXTERNAL.",
                "--permission-mode",
                "bypassPermissions",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
                "--max-turns",
                "12",
                "--tools",
                "DesignSync,read_file",
                "--allowedTools",
                "DesignSync,read_file",
                "--fixture",
                "http://fixture",
            ]),
        ),
    ];
    for (run_kind, expected) in cases {
        let marker = match &run_kind {
            RunKind::Inventory => "INVENTORY",
            RunKind::Tool(_) => "TOOL",
            RunKind::Sentinel => "SENTINEL",
            RunKind::External { .. } => "EXTERNAL",
        };
        assert_eq!(
            headless_arguments(
                HarnessKind::ClaudeCode,
                &run_kind,
                marker,
                workspace.path(),
                false
            ),
            expected
        );
    }
}

#[test]
fn qwen_headless_arguments_are_exact_for_every_run_kind() {
    let workspace = tempfile::tempdir().expect("workspace should exist");
    let cases = [
        (
            RunKind::Inventory,
            exact_args(&[
                "--safe-mode",
                "--prompt",
                "Reply exactly INVENTORY without using tools.",
                "--output-format",
                "json",
            ]),
        ),
        (
            tool_run_kind(),
            exact_args(&[
                "--safe-mode",
                "--prompt",
                "Use the read_file tool exactly once, wait for its result, then reply exactly TOOL.",
                "--output-format",
                "json",
                "--allowed-tools",
                "read_file",
            ]),
        ),
        (
            RunKind::Sentinel,
            exact_args(&[
                "--safe-mode",
                "--prompt",
                "Reply exactly SENTINEL without using tools.",
                "--output-format",
                "json",
            ]),
        ),
        (
            external_run_kind(),
            exact_args(&[
                "--safe-mode",
                "--prompt",
                "Run the deterministic DesignSync authorization scenario, report its controlled prerequisite, then reply exactly EXTERNAL.",
                "--output-format",
                "json",
            ]),
        ),
    ];
    for (run_kind, expected) in cases {
        let marker = match &run_kind {
            RunKind::Inventory => "INVENTORY",
            RunKind::Tool(_) => "TOOL",
            RunKind::Sentinel => "SENTINEL",
            RunKind::External { .. } => "EXTERNAL",
        };
        assert_eq!(
            headless_arguments(
                HarnessKind::QwenCode,
                &run_kind,
                marker,
                workspace.path(),
                false
            ),
            expected
        );
    }
}

#[test]
fn prime_headless_arguments_are_exact_for_every_run_kind() {
    let workspace = tempfile::tempdir().expect("workspace should exist");
    let socket = workspace.path().join("home/prime-agent.sock");
    let cases = [
        (
            RunKind::Inventory,
            exact_args(&[
                "--mode",
                "json",
                "--print",
                "--no-session",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-context-files",
                "Reply exactly INVENTORY without using tools.",
                "--daemon-socket",
            ]),
        ),
        (
            tool_run_kind(),
            exact_args(&[
                "--mode",
                "json",
                "--print",
                "--no-session",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-context-files",
                "Use the read_file tool exactly once, wait for its result, then reply exactly TOOL.",
                "--daemon-socket",
            ]),
        ),
        (
            RunKind::Sentinel,
            exact_args(&[
                "--mode",
                "json",
                "--print",
                "--no-session",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-context-files",
                "Reply exactly SENTINEL without using tools.",
                "--daemon-socket",
            ]),
        ),
        (
            external_run_kind(),
            exact_args(&[
                "--mode",
                "json",
                "--print",
                "--no-session",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-context-files",
                "Run the deterministic DesignSync authorization scenario, report its controlled prerequisite, then reply exactly EXTERNAL.",
                "--daemon-socket",
            ]),
        ),
    ];
    for (run_kind, mut expected) in cases {
        let marker = match &run_kind {
            RunKind::Inventory => "INVENTORY",
            RunKind::Tool(_) => "TOOL",
            RunKind::Sentinel => "SENTINEL",
            RunKind::External { .. } => "EXTERNAL",
        };
        expected.push(socket.clone().into_os_string());
        assert_eq!(
            headless_arguments(
                HarnessKind::PrimeAgent,
                &run_kind,
                marker,
                workspace.path(),
                false
            ),
            expected
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn conformance_command_replaces_a_parent_api_key() {
    use std::os::unix::fs::PermissionsExt;

    let workspace = tempfile::tempdir().expect("workspace should exist");
    let script = workspace.path().join("assert-environment.sh");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n[ \"$NAN_API_KEY\" = \"{TEST_CREDENTIAL}\" ]\n[ \"$NAN_NO_UPDATE_CHECK\" = 1 ]\n"
        ),
    )
    .expect("environment assertion script should be written");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))
        .expect("environment assertion script should be executable");
    let output = conformance_command(
        script,
        HarnessKind::Fx,
        workspace.path(),
        "http://127.0.0.1:1/v1",
    )
    .run()
    .await
    .expect("environment assertion command should run");
    assert!(output.status.success(), "{}", output.diagnostic());
}

#[cfg(unix)]
#[tokio::test]
async fn conformance_command_trusts_only_the_disposable_cline_workspace() {
    use std::os::unix::fs::PermissionsExt;

    let workspace = tempfile::tempdir().expect("workspace should exist");
    let script = workspace.path().join("assert-cline-environment.sh");
    std::fs::write(&script, "#!/bin/sh\n[ \"$CLINE_TRUST_WORKSPACE\" = 1 ]\n")
        .expect("environment assertion script should be written");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))
        .expect("environment assertion script should be executable");
    let output = conformance_command(
        script,
        HarnessKind::Cline,
        workspace.path(),
        "http://127.0.0.1:1/v1",
    )
    .run()
    .await
    .expect("environment assertion command should run");
    assert!(output.status.success(), "{}", output.diagnostic());
}
