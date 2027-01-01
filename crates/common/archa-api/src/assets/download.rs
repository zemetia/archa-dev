//! Downloads into the library, through the same SSRF-hardened fetcher as `import_capture`.

use std::time::Duration;

use archa_assets::{AssetEntry, Origin};

use crate::{Api, ApiError, Result};

pub(super) const MAX_ASSET_BYTES: u64 = 50 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(60);
const HOPS: usize = 3;

/// A file name from the last URL path segment (query and fragment dropped), or `download`.
fn name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    if last.is_empty() || last.contains(':') {
        "download".to_owned()
    } else {
        last.to_owned()
    }
}

impl Api {
    /// Fetches `url` (public http/https only) into `downloads/` (or `folder`) with origin `downloaded`.
    pub fn asset_download(
        &self,
        url: &str,
        folder: Option<&str>,
        name: Option<&str>,
    ) -> Result<AssetEntry> {
        let bytes = crate::safe_fetch::fetch_safe_remote_bytes(url, MAX_ASSET_BYTES, TIMEOUT, HOPS)
            .map_err(ApiError::Unsupported)?;
        let file_name = name.map_or_else(|| name_from_url(url), str::to_owned);
        Ok(self.assets.store.import_bytes(
            &bytes,
            &file_name,
            Some(folder.unwrap_or("downloads")),
            Origin::Downloaded,
            Some(url.to_owned()),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::name_from_url;

    #[test]
    fn names_come_from_the_url_path() {
        assert_eq!(
            name_from_url("https://x.test/a/b/model.glb?v=2#top"),
            "model.glb"
        );
        assert_eq!(name_from_url("https://x.test/"), "download");
    }
}
