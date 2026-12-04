mod documents;
mod error;
mod launch;
mod paths;
mod persistent;
mod process;
mod session;

pub(crate) use documents::PenDocumentKind;
pub(crate) use error::PenDesktopError;

use crate::app::PenDesktopArgs;
use crate::error::CliError;
use nan_harness_core::{
    CodingModelProfile, DesktopHarnessKind, DesktopLaunchPlan, DesktopTransport, HarnessKind,
    WebSearchPolicy,
};
use nan_harness_runtime::{
    BridgeDiagnostic, DesktopCompatibilityStatus, ResolvedConfig, classify_desktop_version,
    desktop_compatibility,
};
use semver::Version;

use launch::{
    acquire_session_lock, ensure_ready_to_launch, launch_managed_session, prepare_launch,
    restore_only,
};
use paths::PenPaths;
use process::SystemPenProcess;

#[cfg(test)]
use crate::commands::desktop::{create_private_directory, write_private_atomic};
#[cfg(test)]
use documents::{
    hash_value, patched_auth_document, patched_models_document, provider_entry, read_json_object,
    serialize_document, write_json_private,
};
#[cfg(test)]
use nan_harness_core::ReasoningPolicy;
#[cfg(test)]
use paths::{PERSISTENT_SCHEMA_VERSION, PersistentReceipt};
#[cfg(test)]
use persistent::{
    backup_persistent_entry, persistent_configuration_active_at, persistent_model_count_at,
    remove_persistent_configuration_at, restore_persistent_entry,
};
#[cfg(test)]
use serde_json::{Map, Value, json};
#[cfg(test)]
use session::{begin_session, restore_session};
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::{Path, PathBuf};

const DEFAULT_MODEL_ID: &str = nan_harness_core::DEFAULT_CODING_MODEL_ID;

pub(crate) async fn run(
    arguments: &PenDesktopArgs,
    interactive: bool,
    bridge_diagnostics: &mut Vec<BridgeDiagnostic>,
) -> Result<i32, CliError> {
    crate::runner::validate_limit_request(
        HarnessKind::Fx,
        arguments.session_max_tokens,
        arguments.context,
        false,
    )?;
    if arguments.dry_run {
        return print_dry_run(arguments);
    }
    let paths = PenPaths::from_environment()?;
    let process = SystemPenProcess::new(arguments.executable.clone())?;
    if arguments.restore {
        let _lock = acquire_session_lock(&paths)?;
        return restore_only(&paths, &process);
    }

    process.ensure_available()?;
    validate_compatibility(
        process.installed_version().as_ref(),
        arguments.allow_unsupported,
        arguments.allow_untested,
    )?;
    // The lock covers the whole managed session, so it stays owned here.
    let _lock = acquire_session_lock(&paths)?;
    ensure_ready_to_launch(&paths, &process)?;
    let prepared = prepare_launch(arguments, interactive).await?;
    launch_managed_session(&prepared, &paths, &process, bridge_diagnostics).await
}

fn print_dry_run(arguments: &PenDesktopArgs) -> Result<i32, CliError> {
    let mut plan = DesktopLaunchPlan::new(
        DesktopHarnessKind::Pen,
        DesktopTransport::ChatCompletionsGateway,
    );
    plan.executable.clone_from(&arguments.executable);
    plan.selected_model.clone_from(&arguments.model);
    plan.session_max_tokens = arguments.session_max_tokens;
    plan.web_search_policy = WebSearchPolicy::Disabled;
    plan.restore_only = arguments.restore;
    println!(
        "{}",
        serde_json::to_string_pretty(&plan).map_err(PenDesktopError::Serialize)?
    );
    Ok(0)
}

fn validate_compatibility(
    installed: Option<&Version>,
    allow_unsupported: bool,
    allow_untested: bool,
) -> Result<(), PenDesktopError> {
    let entry = desktop_compatibility(DesktopHarnessKind::Pen)?;
    validate_version(&entry, installed, allow_unsupported, allow_untested)
}

fn validate_version(
    entry: &nan_harness_runtime::DesktopCompatibilityEntry,
    installed: Option<&Version>,
    allow_unsupported: bool,
    _allow_untested: bool,
) -> Result<(), PenDesktopError> {
    match classify_desktop_version(entry, installed) {
        DesktopCompatibilityStatus::Tested => Ok(()),
        DesktopCompatibilityStatus::ContractOnly => {
            eprintln!(
                "{}", nan_harness_i18n::messages::pen_desktop_warning_pen_desktop_compatibility_on_this_platform_is_contract_tested_not_l(nan_harness_i18n::locale()));
            Ok(())
        }
        DesktopCompatibilityStatus::NewerUntested => {
            eprintln!(
                "{}",
                crate::commands::desktop::newer_version_warning(
                    "Pen Desktop",
                    &installed.map_or_else(|| "unknown".to_owned(), ToString::to_string),
                    &entry
                        .last_compatible_app_version
                        .as_ref()
                        .map_or_else(|| "unknown".to_owned(), ToString::to_string),
                )
            );
            Ok(())
        }
        DesktopCompatibilityStatus::OlderUnsupported if allow_unsupported => {
            eprintln!("{}", nan_harness_i18n::messages::pen_desktop_warning_this_pen_desktop_version_is_older_than_the_supported_version(nan_harness_i18n::locale()));
            Ok(())
        }
        DesktopCompatibilityStatus::OlderUnsupported => Err(PenDesktopError::OlderUnsupported),
        DesktopCompatibilityStatus::Unavailable => Err(PenDesktopError::UnsupportedPlatform),
    }
}

fn select_model<'a>(
    models: &'a [CodingModelProfile],
    requested: Option<&str>,
) -> Result<&'a str, PenDesktopError> {
    let selected = requested.unwrap_or(DEFAULT_MODEL_ID);
    if let Some(model) = models.iter().find(|model| model.id == selected) {
        return Ok(&model.id);
    }
    if requested.is_some() {
        return Err(PenDesktopError::ModelUnavailable {
            model: selected.to_owned(),
            available: models.iter().map(|model| model.id.clone()).collect(),
        });
    }
    models
        .first()
        .map(|model| model.id.as_str())
        .ok_or(PenDesktopError::EmptyModelCatalog)
}

fn extract_semver(output: &str) -> Option<Version> {
    output.split_whitespace().find_map(|candidate| {
        let candidate = candidate.trim_matches(|character: char| {
            !character.is_ascii_digit() && character != '.' && character != '-' && character != '+'
        });
        Version::parse(candidate).ok()
    })
}

pub(crate) fn persistent_configuration_exists() -> Result<bool, PenDesktopError> {
    persistent::persistent_configuration_exists()
}

pub(crate) fn inspect_persistent_configuration()
-> Result<Option<crate::commands::persistence::ConfigurationHealth>, PenDesktopError> {
    persistent::inspect_persistent_configuration()
}

pub(crate) fn persistent_configuration_active() -> Result<bool, PenDesktopError> {
    persistent::persistent_configuration_active()
}

pub(crate) fn persistent_credential_is_current(
    saved_fingerprint: Option<&str>,
) -> Result<Option<bool>, PenDesktopError> {
    persistent::persistent_credential_is_current(saved_fingerprint)
}

pub(crate) async fn configure_persistent(
    refresh: bool,
    confirmed: bool,
    interactive: bool,
) -> Result<usize, PenDesktopError> {
    persistent::configure_persistent(refresh, confirmed, interactive).await
}

pub(crate) fn refresh_persistent_with_config(
    config: &ResolvedConfig,
    models: &[CodingModelProfile],
) -> Result<bool, PenDesktopError> {
    persistent::refresh_persistent_with_config(config, models)
}

pub(crate) fn remove_persistent_configuration() -> Result<bool, PenDesktopError> {
    persistent::remove_persistent_configuration()
}

pub(crate) fn persistent_model_count() -> Result<Option<usize>, PenDesktopError> {
    persistent::persistent_model_count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nan_harness_core::CodingModelProfile;

    fn model(id: &str, image_input: bool) -> CodingModelProfile {
        let mut profile = CodingModelProfile::generic(id);
        profile.image_input = image_input;
        profile.reasoning = ReasoningPolicy::AlwaysOn;
        profile
    }

    fn paths() -> (tempfile::TempDir, PenPaths) {
        let root = tempfile::tempdir().expect("temp root");
        let paths = PenPaths::new(&root.path().join("home"), &root.path().join("state"))
            .expect("test paths");
        (root, paths)
    }

    #[test]
    fn paths_are_home_relative_and_do_not_embed_a_username() {
        let paths = PenPaths::new(
            Path::new("/home/alice"),
            Path::new("/var/lib/alice/nan-harness/pen-desktop"),
        )
        .expect("paths");
        assert_eq!(
            paths.models,
            PathBuf::from("/home/alice/.pencil/models.json")
        );
        assert_eq!(paths.auth, PathBuf::from("/home/alice/.pencil/agent-auth"));
        assert!(!paths.models.to_string_lossy().contains("david"));
    }

    #[test]
    fn provider_contains_every_text_model_and_pen_metadata() {
        let models = vec![model("qwen3.6", true), model("glm5.3-flash", false)];
        let document = patched_models_document(Map::new(), "http://127.0.0.1:3210/v1", &models)
            .expect("models document");
        let value: Value = serde_json::from_slice(&document).expect("json");
        let provider = &value["providers"]["nan"];
        assert_eq!(provider["api"], "openai-completions");
        assert_eq!(provider["models"].as_array().expect("models").len(), 2);
        assert_eq!(provider["models"][0]["input"], json!(["text", "image"]));
    }

    #[test]
    fn session_restore_is_exact_when_pen_does_not_modify_files() {
        let (_root, paths) = paths();
        fs::create_dir_all(paths.models.parent().expect("pencil directory"))
            .expect("pencil directory");
        let original_models = b"{\"providers\":{\"other\":{\"name\":\"Other\"}}}\n";
        let original_auth = b"{\"other\":{\"type\":\"api_key\",\"key\":\"private\"}}\n";
        fs::write(&paths.models, original_models).expect("models");
        fs::write(&paths.auth, original_auth).expect("auth");
        let models = patched_models_document(
            read_json_object(&paths.models).expect("read models"),
            "http://127.0.0.1:1234/v1",
            &[model("qwen3.6", true)],
        )
        .expect("patched models");
        let auth = patched_auth_document(
            read_json_object(&paths.auth).expect("read auth"),
            "session-only",
        )
        .expect("patched auth");
        begin_session(&paths, &models, &auth).expect("begin session");
        let receipt = fs::read_to_string(&paths.session_receipt).expect("receipt");
        assert!(!receipt.contains("session-only"));
        assert!(!receipt.contains("private"));
        assert!(restore_session(&paths).expect("restore"));
        assert_eq!(fs::read(&paths.models).expect("models"), original_models);
        assert_eq!(fs::read(&paths.auth).expect("auth"), original_auth);
    }

    #[test]
    fn restore_preserves_unrelated_changes_made_while_pen_was_open() {
        let (_root, paths) = paths();
        let models = patched_models_document(
            Map::new(),
            "http://127.0.0.1:1234/v1",
            &[model("qwen3.6", true)],
        )
        .expect("models");
        let auth = patched_auth_document(Map::new(), "session-only").expect("auth");
        begin_session(&paths, &models, &auth).expect("begin session");
        let mut changed = read_json_object(&paths.models).expect("read changed");
        changed.insert("unrelated".to_owned(), json!({"preserved": true}));
        fs::write(
            &paths.models,
            serialize_document(&changed).expect("serialize"),
        )
        .expect("write changed");
        restore_session(&paths).expect("restore");
        let restored = read_json_object(&paths.models).expect("restored models");
        assert_eq!(restored["unrelated"]["preserved"], true);
        assert!(restored["providers"].get("nan").is_none());
    }

    #[test]
    fn persistent_configuration_is_owned_checked_and_removable() {
        let (_root, paths) = paths();
        let models = patched_models_document(
            Map::new(),
            "https://api.nan.build/v1",
            &[model("qwen3.6", true), model("glm5.3-flash", false)],
        )
        .expect("models");
        let auth = patched_auth_document(Map::new(), "copied-provider-secret").expect("auth");
        let models_entry = provider_entry(&models, PenDocumentKind::Models).expect("models entry");
        let auth_entry = provider_entry(&auth, PenDocumentKind::Auth).expect("auth entry");
        create_private_directory(&paths.persistent_backup_directory)
            .expect("persistent backup directory");
        let receipt = PersistentReceipt {
            schema_version: PERSISTENT_SCHEMA_VERSION,
            models_file_existed: false,
            auth_file_existed: false,
            models_backup: backup_persistent_entry(&paths, "models-provider.json", None)
                .expect("models backup"),
            auth_backup: backup_persistent_entry(&paths, "auth-entry.json", None)
                .expect("auth backup"),
            credential_fingerprint: "fingerprint".to_owned(),
            applied_models_sha256: hash_value(&models_entry).expect("models hash"),
            applied_auth_sha256: hash_value(&auth_entry).expect("auth hash"),
            model_ids: vec!["qwen3.6".to_owned(), "glm5.3-flash".to_owned()],
        };
        write_json_private(&paths.persistent_receipt, &receipt).expect("receipt");
        write_private_atomic(&paths.models, &models).expect("models document");
        write_private_atomic(&paths.auth, &auth).expect("auth document");

        assert!(persistent_configuration_active_at(&paths).expect("active"));
        assert_eq!(persistent_model_count_at(&paths).expect("count"), Some(2));
        let receipt_text = fs::read_to_string(&paths.persistent_receipt).expect("receipt text");
        assert!(!receipt_text.contains("copied-provider-secret"));
        restore_persistent_entry(&paths.models, PenDocumentKind::Models, None, false)
            .expect("simulate partially completed removal");
        assert!(remove_persistent_configuration_at(&paths).expect("remove"));
        assert!(!paths.models.exists());
        assert!(!paths.auth.exists());
        assert!(!paths.persistent_receipt.exists());
    }

    #[cfg(unix)]
    #[test]
    fn previous_pen_credentials_live_only_in_owner_private_backups() {
        use std::os::unix::fs::PermissionsExt as _;

        let (_root, paths) = paths();
        create_private_directory(&paths.persistent_backup_directory)
            .expect("persistent backup directory");
        let previous = json!({
            "type": "api_key",
            "key": "previous-provider-secret"
        });
        let backup = backup_persistent_entry(&paths, "auth-entry.json", Some(&previous))
            .expect("credential backup");
        let metadata = serde_json::to_string(&backup).expect("backup metadata");
        assert!(!metadata.contains("previous-provider-secret"));
        let path = paths.persistent_backup_directory.join("auth-entry.json");
        assert!(
            fs::read_to_string(&path)
                .expect("backup contents")
                .contains("previous-provider-secret")
        );
        assert_eq!(
            fs::metadata(path)
                .expect("backup metadata")
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn explicit_unknown_model_fails_but_default_falls_back_to_first() {
        let models = vec![model("glm5.3-flash", false)];
        assert!(matches!(
            select_model(&models, Some("missing")),
            Err(PenDesktopError::ModelUnavailable { .. })
        ));
        assert_eq!(
            select_model(&models, None).expect("fallback"),
            "glm5.3-flash"
        );
    }
}

#[cfg(test)]
mod version_warning_tests {
    use super::*;
    use nan_harness_runtime::{
        DesktopCompatibilityEntry, DesktopCompatibilityEvidence, DesktopEvidenceSource,
    };
    #[test]
    fn newer_versions_continue_but_older_versions_require_override() {
        let mut entry = DesktopCompatibilityEntry {
            checks: Vec::new(),
            id: DesktopHarnessKind::Pen,
            platform: "macos".to_owned(),
            transport: DesktopTransport::ChatCompletionsGateway,
            evidence: DesktopCompatibilityEvidence::LiveVerified,
            minimum_app_version: Some(Version::new(1, 0, 0)),
            last_compatible_app_version: Some(Version::new(1, 0, 0)),
            minimum_runtime_version: None,
            last_compatible_runtime_version: None,
            compatible_at: "2026-09-08".to_owned(),
            source: DesktopEvidenceSource::EmbeddedRegistry,
        };
        for allow_untested in [false, true] {
            validate_version(&entry, Some(&Version::new(2, 0, 0)), false, allow_untested)
                .expect("newer version must continue");
            validate_version(&entry, Some(&Version::new(1, 0, 0)), false, allow_untested)
                .expect("tested version must continue");
            assert!(
                validate_version(&entry, Some(&Version::new(0, 0, 0)), false, allow_untested)
                    .is_err()
            );
            validate_version(&entry, Some(&Version::new(0, 0, 0)), true, allow_untested)
                .expect("minimum override must still work");
        }
        entry.evidence = DesktopCompatibilityEvidence::ContractOnly;
        validate_version(&entry, Some(&Version::new(2, 0, 0)), false, false)
            .expect("contract evidence must continue");
        entry.evidence = DesktopCompatibilityEvidence::Unavailable;
        assert!(validate_version(&entry, Some(&Version::new(2, 0, 0)), false, false).is_err());
    }
}
