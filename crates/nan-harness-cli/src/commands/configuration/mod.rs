mod catalog;
mod command;
mod documents;
mod error;
mod lifecycle;
mod opencode_reload;
mod paths;
mod plans;
mod state;

use catalog::{catalog_integration, legacy_harness};
pub(crate) use command::run;
use documents::{
    dotenv_quote, inspect_document, prepare_documents, prepare_removals, sha256, yaml_quote,
};
pub(crate) use error::ConfigurationError;
pub(crate) use lifecycle::ConfigurationManager;
use paths::ConfigurationPaths;
use plans::{
    DocumentPlan, ExactFilePlan, JsonEntryMode, JsonPlan, KimiPlan, PlanRequest, TextBlockPlan,
    VibePlan, YamlEntryMode, YamlPlan, ensure_supported, for_harness_with_media, preferred_model,
};
use state::{
    ConfigurationChange, ConfigurationState, DocumentReceipt, ExactFileReceipt, HarnessReceipt,
    JsonEntryReceipt, JsonReceipt, ManagedSearchStatus, PreparedDocument, TextBlockReceipt,
    TomlReceipt, VibeEntryReceipt, VibeReceipt, YamlEntryReceipt, YamlReceipt,
    receipt_manages_content,
};

#[cfg(test)]
use documents::{apply_prepared, document_is_active};

#[cfg(test)]
use plans::{
    LegacyTextBlock, YamlEntryPlan, exclusive_json, hermes_search_provider, openclaw_search_plugin,
    override_json, pi_family_plans, search_mcp_plan,
};

use crate::commands::persistence::{
    ConfigurationHealth, IntegrationChange, PersistenceError, PersistenceManager,
    PersistentIntegration, RemovalOutcome, config_directory, read_managed_document,
};
use nan_harness_adapters::{
    OmpSearchMode, PiSearchMode, render_hermes_search_provider, render_omp_search_extension,
    render_openclaw_search_plugin, render_pi_search_extension,
};
#[cfg(test)]
use nan_harness_adapters::{render_hermes_image_plugin, render_openclaw_media_plugin};
use nan_harness_core::{
    CodingModelProfile, HarnessKind, MediaSelection, ReasoningEffort, ReasoningPolicy,
    WebSearchPolicy,
};
use nan_harness_runtime::{
    ResolvedConfig, SearchConfiguration, SearchPolicyError, inspect_search_configuration,
};
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, Permissions};
use std::path::{Path, PathBuf};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
use yaml_serde::Value as YamlValue;

const STATE_SCHEMA_VERSION: u8 = 1;
const STATE_FILE_NAME: &str = "configurations.json";
const DEFAULT_MODEL_ID: &str = nan_harness_core::DEFAULT_CODING_MODEL_ID;
const SEARCH_MCP_ID: &str = "nan-search";
const PI_SEARCH_EXTENSION_FILE: &str = "extensions/nan-search.js";
const OMP_SEARCH_EXTENSION_FILE: &str = "extensions/nan-search.mjs";
const SUPPORTED_HARNESSES: [HarnessKind; 15] = [
    HarnessKind::OpenCode,
    HarnessKind::MimoCode,
    HarnessKind::ZCode,
    HarnessKind::Hermes,
    HarnessKind::Pi,
    HarnessKind::Omp,
    HarnessKind::PrimeAgent,
    HarnessKind::DeepSeekHarness,
    HarnessKind::OpenClaw,
    HarnessKind::Cline,
    HarnessKind::QwenCode,
    HarnessKind::KimiCode,
    HarnessKind::MistralVibe,
    HarnessKind::Aider,
    HarnessKind::Goose,
];

#[cfg(test)]
mod tests;

#[cfg(test)]
use crate::commands::persistence::write_private_file;
