//! Video AI (beta) on the application API: projects, picture assets and the frame-by-frame export session.
//! The MCP tools live in `tools.rs`; both work on the same [`VideoRuntime`].

mod assets;
mod bundle;
mod export;
mod frames;
mod projects;
mod revision;
mod runtime;
mod timeline_ops;
mod timeline_tools;
pub(crate) mod tools;

pub use bundle::BundleSummary;
pub use frames::{ClipFrames, VideoProbe};
pub use revision::{VideoSnapshot, revision_of};
pub use runtime::VideoRuntime;
