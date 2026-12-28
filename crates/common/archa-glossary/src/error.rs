use thiserror::Error;

#[derive(Debug, Error)]
pub enum GlossaryError {
    #[error("failed to parse glossary file `{file}`: {source}")]
    Parse {
        file: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("glossary validation failed:\n{}", .0.join("\n"))]
    Validation(Vec<String>),
}

pub type Result<T, E = GlossaryError> = std::result::Result<T, E>;
