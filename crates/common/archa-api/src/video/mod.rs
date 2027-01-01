//! Video AI (beta) on the application API: projects, picture assets and the frame-by-frame export session.
//! The MCP tools live in `tools.rs`; both work on the same [`VideoRuntime`].

mod assets;
mod export;
mod frames;
mod projects;
mod runtime;
mod timeline_ops;
mod timeline_tools;
pub(crate) mod tools;

pub use frames::{ClipFrames, VideoProbe};
pub use runtime::VideoRuntime;
