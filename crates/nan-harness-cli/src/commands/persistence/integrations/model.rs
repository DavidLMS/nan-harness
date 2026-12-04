use nan_harness_core::{CodingModelProfile, DEFAULT_CODING_MODEL_ID};

pub(super) fn preferred_persistent_model(models: &[CodingModelProfile]) -> &str {
    models
        .iter()
        .find(|model| model.id == DEFAULT_CODING_MODEL_ID)
        .or_else(|| models.first())
        .map_or(DEFAULT_CODING_MODEL_ID, |model| model.id.as_str())
}
