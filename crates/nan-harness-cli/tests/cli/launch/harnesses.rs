use crate::support::{fake_harness, run, run_with_embedded_compatibility};
use nan_harness_core::launch_plan::{NAN_SEARCH_BLOCK_BEGIN, NAN_SEARCH_BLOCK_END};
use std::process::Command;

#[cfg(unix)]
#[test]
fn direct_harness_dry_runs_build_safe_native_overlays() {
    let cases = [
        ("opencode", "1.18.4", "NAN_API_KEY", "nan/qwen4-35b-a3b"),
        ("mimo", "0.1.14", "NAN_API_KEY", "MIMOCODE_CONFIG_CONTENT"),
        ("mimo-code", "0.1.14", "NAN_API_KEY", "nan/qwen4-35b-a3b"),
        ("hermes", "0.20.2", "NAN_API_KEY", "{artifact:hermes-home}"),
        (
            "pi",
            "0.84.2",
            "NAN_API_KEY",
            "{artifact:pi-provider-extension}",
        ),
        (
            "omp",
            "18.0.11",
            "NAN_API_KEY",
            "{artifact:omp-provider-extension}",
        ),
        (
            "prime-agent",
            "0.7.2",
            "NAN_API_KEY",
            "{artifact:pi-provider-extension}",
        ),
        (
            "dsh",
            "0.2.0-rc.2",
            "NAN_API_KEY",
            "{artifact:deepseek-harness-patch}",
        ),
        (
            "openclaw",
            "2026.7.1-2",
            "NAN_API_KEY",
            "{artifact:openclaw-config}",
        ),
        (
            "cline",
            "3.0.55",
            "OPENAI_API_KEY",
            "{artifact:cline-config}",
        ),
        ("qwen", "0.25.0", "OPENAI_API_KEY", "OPENAI_MODEL"),
        (
            "kimi",
            "0.36.1",
            "KIMI_MODEL_API_KEY",
            "KIMI_MODEL_DISPLAY_NAME",
        ),
        (
            "vibe",
            "vibe 3.1.4",
            "NAN_VIBE_API_KEY",
            "{artifact:vibe-home}",
        ),
        (
            "aider",
            "aider 0.86.2",
            "AIDER_OPENAI_API_KEY",
            "AIDER_OPENAI_API_BASE",
        ),
        ("goose", "goose 1.46.0", "OPENAI_API_KEY", "GOOSE_PROVIDER"),
    ];

    for (harness, version, credential_target, marker) in cases {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let executable = fake_harness(directory.path(), version);
        let empty_path = directory.path().join("empty-path");
        std::fs::create_dir(&empty_path).expect("empty PATH should exist");
        let mut command = Command::new(env!("CARGO_BIN_EXE_nan-harness"));
        command
            .args([
                harness,
                "--executable",
                executable.to_str().expect("path should be UTF-8"),
                "--dry-run",
            ])
            .env("NAN_HARNESS_CONFIG_DIR", directory.path().join("nan-state"))
            .env("NAN_NO_COMPATIBILITY_CHECK", "1")
            .env_remove("NAN_API_KEY")
            .env("HOME", directory.path().join("home"));
        if harness == "dsh" {
            command.env("PATH", empty_path);
        }
        let output = command.output().expect("nanh should start");
        let stdout = String::from_utf8(output.stdout).expect("output should be UTF-8");
        let stderr = String::from_utf8(output.stderr).expect("error should be UTF-8");

        assert!(output.status.success(), "{harness}: {stderr}");
        assert!(stdout.contains("\"kind\": \"direct-chat\""));
        assert!(stdout.contains("{runtime:provider_base_url}"));
        assert!(stdout.contains(credential_target));
        assert!(
            stdout.contains(marker),
            "{harness}: expected marker {marker}, got:\n{stdout}"
        );
        assert!(!stdout.contains("nan-secret-value"));
    }
}

#[cfg(unix)]
#[test]
fn vibe_dry_run_rejects_a_native_model_and_keeps_other_arguments() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let executable = fake_harness(directory.path(), "vibe 3.1.4");
    let executable = executable.to_str().expect("path should be UTF-8");

    let rejected = run_with_embedded_compatibility(&[
        "vibe",
        "--executable",
        executable,
        "--dry-run",
        "--",
        "--model",
        "other",
    ]);
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("conflicts with nan-harness routing")
    );

    let accepted = run_with_embedded_compatibility(&[
        "vibe",
        "--executable",
        executable,
        "--dry-run",
        "--",
        "--trust",
        "-p",
        "inspect",
        "--max-turns",
        "3",
    ]);
    let plan: serde_json::Value =
        serde_json::from_slice(&accepted.stdout).expect("dry run should print a JSON plan");
    assert!(accepted.status.success());
    assert_eq!(
        plan["process"]["arguments"],
        serde_json::json!(["--trust", "-p", "inspect", "--max-turns", "3"])
    );
    assert_eq!(
        plan["environment"]["public"]["VIBE_HOME"],
        "{artifact:vibe-home}"
    );
    assert!(
        plan["environment"]["remove"]
            .as_array()
            .expect("removed environment")
            .iter()
            .any(|name| name == "MISTRAL_API_KEY")
    );
}

#[cfg(unix)]
#[test]
fn vibe_context_sets_a_native_threshold_and_rejects_invalid_values() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let executable = fake_harness(directory.path(), "vibe 3.1.4");
    let executable = executable.to_str().expect("path should be UTF-8");

    let accepted = run_with_embedded_compatibility(&[
        "vibe",
        "--executable",
        executable,
        "--dry-run",
        "--context",
        "50000",
    ]);
    let stdout = String::from_utf8(accepted.stdout).expect("output should be UTF-8");
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    assert!(
        stdout.contains("auto_compact_threshold = 50000"),
        "{stdout}"
    );

    for value in ["0", "99999999"] {
        let rejected = run_with_embedded_compatibility(&[
            "vibe",
            "--executable",
            executable,
            "--dry-run",
            "--context",
            value,
        ]);
        assert!(!rejected.status.success(), "{value}");
    }
}

#[cfg(unix)]
#[test]
fn vibe_dry_run_lists_persistent_state_without_creating_it() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let executable = fake_harness(directory.path(), "vibe 3.1.4");
    let vibe_home = directory.path().join("never-created");
    let output = Command::new(env!("CARGO_BIN_EXE_nanh"))
        .args([
            "vibe",
            "--executable",
            executable.to_str().expect("path should be UTF-8"),
            "--dry-run",
        ])
        .env("VIBE_HOME", &vibe_home)
        .env("NAN_NO_COMPATIBILITY_CHECK", "1")
        .env("NAN_HARNESS_CONFIG_DIR", directory.path().join("state"))
        .env_remove("NAN_API_KEY")
        .output()
        .expect("nanh should start");
    let plan: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("dry run should print a JSON plan");

    assert!(output.status.success());
    let state = plan["configurationOverlays"][0]["persistentState"]
        .as_array()
        .expect("persistent state should be declared");
    assert!(
        state
            .iter()
            .any(|entry| entry["path"] == "logs" && entry["kind"] == "directory")
    );
    assert!(
        state
            .iter()
            .any(|entry| entry["path"] == "trusted_folders.toml" && entry["kind"] == "file")
    );
    assert!(
        !vibe_home.exists(),
        "a dry run must not create the Vibe home"
    );
}

#[cfg(unix)]
#[test]
fn gateway_escape_hatch_dry_run_explains_its_effect() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let executable = fake_harness(directory.path(), "0.84.2");
    let output = run_with_embedded_compatibility(&[
        "pi",
        "--executable",
        executable.to_str().expect("path should be UTF-8"),
        "--no-chat-gateway",
        "--dry-run",
    ]);
    let stdout = String::from_utf8(output.stdout).expect("output should be UTF-8");
    let stderr = String::from_utf8(output.stderr).expect("error should be UTF-8");

    assert!(output.status.success(), "{stderr}");
    assert!(stdout.contains("\"kind\": \"direct-chat\""));
    assert!(stderr.contains("gateway would be disabled for this launch"));
    assert!(stderr.contains("provider credential directly"));
    assert!(stderr.contains("usage accounting and gateway-dependent features"));
}

#[cfg(unix)]
#[test]
fn harness_aliases_remain_executable() {
    let cases = [
        ("claude-code", "2.1.233 (Claude Code)", "claude-code"),
        ("oh-my-pi", "18.0.11", "omp"),
        ("prime", "0.7.2", "prime-agent"),
        ("deepseek", "0.2.0-rc.2", "deepseek-harness"),
        ("deepseek-harness", "0.2.0-rc.2", "deepseek-harness"),
        ("qwen-code", "0.25.0", "qwen-code"),
        ("kimi-code", "0.36.1", "kimi-code"),
        ("vibe", "vibe 3.1.4", "mistral-vibe"),
        ("mistral-vibe", "vibe 3.1.4", "mistral-vibe"),
    ];

    for (command, version, harness_kind) in cases {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let executable = fake_harness(directory.path(), version);
        let output = run(&[
            command,
            "--executable",
            executable.to_str().expect("path should be UTF-8"),
            "--dry-run",
        ]);
        let stdout = String::from_utf8(output.stdout).expect("output should be UTF-8");
        let stderr = String::from_utf8(output.stderr).expect("error should be UTF-8");

        assert!(output.status.success(), "{command}: {stderr}");
        let plan: serde_json::Value = serde_json::from_str(&stdout)
            .unwrap_or_else(|error| panic!("{command} should print a JSON plan: {error}"));

        assert_eq!(plan["harness"]["kind"], harness_kind, "{command}");
    }
}

#[cfg(unix)]
#[test]
fn codex_dry_run_builds_a_safe_responses_bridge_plan() {
    let directory = tempfile::tempdir().expect("temporary directory should be created");
    let executable = fake_harness(directory.path(), "codex-cli 0.146.0");
    let output = Command::new(env!("CARGO_BIN_EXE_nanh"))
        .args([
            "codex",
            "--executable",
            executable.to_str().expect("path should be UTF-8"),
            "--dry-run",
        ])
        .env_remove("NAN_API_KEY")
        .output()
        .expect("nanh should start");
    let stdout = String::from_utf8(output.stdout).expect("output should be UTF-8");
    let stderr = String::from_utf8(output.stderr).expect("error should be UTF-8");

    assert!(output.status.success(), "{stderr}");
    assert!(stdout.contains("\"kind\": \"responses-bridge\""));
    assert!(stdout.contains("{runtime:bridge_base_url}/v1"));
    assert!(stdout.contains("NAN_HARNESS_SESSION_TOKEN"));
    assert!(stdout.contains("supports_standalone_web_search=true"));
    assert!(!stdout.contains("nan-secret-value"));
}

#[test]
fn image_model_alone_activates_native_images_in_dry_run() {
    for (harness, version, path, pointer, expected) in [
        (
            "hermes",
            "0.21.0",
            "config.yaml",
            "/image_gen/model",
            "qwen-image-2.1",
        ),
        (
            "openclaw",
            "2026.7.1-2",
            "nan-harness.json",
            "/agents/defaults/mediaModels/image/primary",
            "nan-harness/qwen-image-2.1",
        ),
    ] {
        let directory = tempfile::tempdir().expect("home");
        let executable = fake_harness(directory.path(), version);
        let result = Command::new(env!("CARGO_BIN_EXE_nanh"))
            .args([
                harness,
                "--dry-run",
                "--no-search",
                "--image-model",
                "qwen-image-2.1",
                "--executable",
            ])
            .arg(executable)
            .env("HOME", directory.path())
            .env_remove("HERMES_HOME")
            .env("NAN_HARNESS_CONFIG_DIR", directory.path().join("state"))
            .output()
            .expect("dry run");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let plan: serde_json::Value = serde_json::from_slice(&result.stdout).expect("plan");
        let file = plan["configurationOverlays"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|overlay| overlay["files"].as_array().unwrap())
            .find(|file| file["path"] == path)
            .expect("native config");
        let mut template = file["contentTemplate"].as_str().unwrap().to_owned();
        while let Some(begin) = template.find(NAN_SEARCH_BLOCK_BEGIN) {
            let end = template[begin..]
                .find(NAN_SEARCH_BLOCK_END)
                .expect("search block end")
                + begin;
            template.replace_range(begin..end + NAN_SEARCH_BLOCK_END.len(), "");
        }
        let config: serde_json::Value =
            serde_json::from_str(&template).expect("native JSON template");
        assert_eq!(config.pointer(pointer).unwrap(), expected);
    }
}

#[test]
fn zcode_refuses_bypassing_the_gateway_before_discovery_or_onboarding() {
    let output = run_with_embedded_compatibility(&["zcode", "--dry-run", "--no-chat-gateway"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Remove --no-chat-gateway"));
}

#[cfg(unix)]
#[test]
fn zcode_aliases_share_the_private_provider_dry_run_contract() {
    let directory = tempfile::tempdir().unwrap();
    let executable = fake_harness(directory.path(), "0.16.9");
    for alias in ["zcode", "zai", "zai-code"] {
        let output = run_with_embedded_compatibility(&[
            alias,
            "--executable",
            executable.to_str().unwrap(),
            "--dry-run",
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("ZCODE_NAN_API_KEY"));
        assert!(stdout.contains("{artifact:zcode-provider}"));
        assert!(!stdout.contains("nan-secret-value"));
    }
}
