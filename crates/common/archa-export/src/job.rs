use archa_core::{CancelToken, JobId};

use crate::{ExportError, Result};

/// Identity and cancel flag of one export run. The caller keeps a clone of `cancel`; renderers poll [`ExportJob::check`]
/// between pages and images.
#[derive(Clone, Debug)]
pub struct ExportJob {
    pub id: JobId,
    pub cancel: CancelToken,
}

impl ExportJob {
    #[must_use]
    pub fn new(id: JobId, cancel: CancelToken) -> Self {
        Self { id, cancel }
    }

    /// A job nobody can cancel, for CLI runs and tests.
    #[must_use]
    pub fn detached() -> Self {
        Self::new(JobId::new(), CancelToken::new())
    }

    /// `Err(Cancelled)` once the owner asked to stop.
    pub fn check(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            Err(ExportError::Cancelled)
        } else {
            Ok(())
        }
    }
}
