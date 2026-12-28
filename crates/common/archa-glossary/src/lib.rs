//! Embedded design, SVG, and database glossary with validation and ranked search.

mod error;
mod store;
mod types;

pub use error::{GlossaryError, Result};
pub use store::Glossary;
pub use types::{
    GlossaryCategoryCount, GlossaryDomain, GlossaryEntry, GlossaryListResult, GlossarySummary,
};
