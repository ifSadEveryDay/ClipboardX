use std::time::Duration;

use clipboardx_model::{UpdateChannel, UpdateClient, UpdateReleaseInfo, UpdaterError};
use serde::Deserialize;

use crate::http::{format_reqwest_error, send_get_with_fallback};
use crate::manifest::{current_platform_key, is_newer_semver};

// Keep these in sync with `manifest::RELEASE_REPO_SLUG`.
const DEFAULT_GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/ifSadEveryDay/ClipboardX/releases";
const DEFAULT_GITHUB_LATEST_WEB_URL: &str =
    "https://github.com/ifSadEveryDay/ClipboardX/releases/latest";
const DEFAULT_GITHUB_RELEASE_TAG_BASE_URL: &str =
    "https://github.com/ifSadEveryDay/ClipboardX/releases/tag";
const DEFAULT_GITHUB_DOWNLOAD_BASE_URL: &str =
    "https://github.com/ifSadEveryDay/ClipboardX/releases/download";

#[derive(Debug, Deserialize)]
struct GitHubReleaseDto {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAssetDto>,
}

#[derive(Debug, Deserialize)]
struct GitHubAssetDto {
    name: String,
    browser_download_url: String,
    /// `sha256:<hex>` digest GitHub computes for every uploaded asset (may be absent).
    #[serde(default)]
    digest: Option<String>,
}

/// Release asset the in-app updater downloads for a platform key.
pub fn update_asset_name(platform_key: &str) -> Option<&'static str> {
    match platform_key {
        "windows-x86_64" => Some("clipboardx-windows-x86_64-portable.zip"),
        "macos-aarch64" => Some("clipboardx-macos-aarch64.zip"),
        _ => None,
    }
}

/// Zero-telemetry updater: asks GitHub for this repository's newest release, compares its tag
/// with the running version, and points straight at the platform's release asset. No manifest
/// and no signatures; downloads are only accepted from this repository's release URLs.
#[derive(Debug, Clone)]
pub struct GitHubUpdateClient {
    current_version: String,
    platform_key: String,
    releases_api_url: String,
}

impl GitHubUpdateClient {
    pub fn new(current_version: impl Into<String>) -> Self {
        Self {
            current_version: current_version.into(),
            platform_key: current_platform_key().to_owned(),
            releases_api_url: DEFAULT_GITHUB_RELEASES_URL.to_owned(),
        }
    }

    pub fn with_releases_api_url(mut self, url: impl Into<String>) -> Self {
        self.releases_api_url = url.into();
        self
    }

    pub fn with_platform_key(mut self, platform_key: impl Into<String>) -> Self {
        self.platform_key = platform_key.into();
        self
    }

    pub fn platform_key(&self) -> &str {
        &self.platform_key
    }

    /// Turns one GitHub release into update info when it is newer than the running build and
    /// carries this platform's asset.
    fn release_to_info(&self, rel: GitHubReleaseDto) -> Option<UpdateReleaseInfo> {
        if rel.draft || !is_newer_semver(&self.current_version, &rel.tag_name) {
            return None;
        }
        let wanted = update_asset_name(&self.platform_key)?;
        let asset = rel.assets.iter().find(|a| a.name == wanted)?;
        if !asset.browser_download_url.starts_with("https://") {
            return None;
        }
        let sha256_hex = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .unwrap_or_default()
            .to_owned();
        let version = rel.tag_name.trim_start_matches(['v', 'V']).to_owned();
        let release_url = if rel.html_url.starts_with("https://") {
            rel.html_url.clone()
        } else {
            format!("{DEFAULT_GITHUB_RELEASE_TAG_BASE_URL}/{}", rel.tag_name)
        };
        Some(UpdateReleaseInfo {
            version,
            published_at: rel.published_at.unwrap_or_default(),
            release_url,
            notes: extract_notes_from_release_body(&rel.body).unwrap_or_default(),
            download_url: asset.browser_download_url.clone(),
            sha256_hex,
            signature_hex: String::new(),
        })
    }

    /// One API request: `/releases/latest` on the stable channel (GitHub already skips drafts and
    /// prereleases there), or the newest few releases on the beta channel.
    fn check_latest_via_api(
        &self,
        channel: UpdateChannel,
        user_agent: &str,
    ) -> Result<Option<UpdateReleaseInfo>, UpdaterError> {
        let timeout = Duration::from_secs(10);
        let is_default = self.releases_api_url == DEFAULT_GITHUB_RELEASES_URL;
        let accept = Some("application/vnd.github+json");

        if channel == UpdateChannel::Stable && is_default {
            let url = format!("{DEFAULT_GITHUB_RELEASES_URL}/latest");
            let rel: GitHubReleaseDto =
                match send_get_with_fallback(timeout, user_agent, &url, accept) {
                    Ok(resp) => resp
                        .json()
                        .map_err(|err| UpdaterError::Network(format_reqwest_error(&err)))?,
                    Err(UpdaterError::Network(msg)) if msg == "HTTP 404" => return Ok(None),
                    Err(err) => return Err(err),
                };
            return Ok(self.release_to_info(rel));
        }

        let url = if is_default {
            format!("{DEFAULT_GITHUB_RELEASES_URL}?per_page=10")
        } else {
            self.releases_api_url.clone()
        };
        let releases: Vec<GitHubReleaseDto> =
            send_get_with_fallback(timeout, user_agent, &url, accept)?
                .json()
                .map_err(|err| UpdaterError::Network(format_reqwest_error(&err)))?;
        Ok(releases
            .into_iter()
            .filter(|r| channel == UpdateChannel::Beta || !r.prerelease)
            .find_map(|r| self.release_to_info(r)))
    }

    /// Fallback for API rate limits (HTTP 403/429) or a blocked `api.github.com`: follows the
    /// `releases/latest` redirect to learn the newest tag and builds the asset URL from it.
    fn check_latest_via_web_redirect(
        &self,
        user_agent: &str,
    ) -> Result<Option<UpdateReleaseInfo>, UpdaterError> {
        let resp = send_get_with_fallback(
            Duration::from_secs(10),
            user_agent,
            DEFAULT_GITHUB_LATEST_WEB_URL,
            Some("text/html"),
        )?;
        let final_url = resp.url().as_str().to_owned();
        let Some(tag_name) = extract_release_tag_from_url(&final_url) else {
            return Ok(None);
        };
        if !is_newer_semver(&self.current_version, &tag_name) {
            return Ok(None);
        }
        let Some(asset) = update_asset_name(&self.platform_key) else {
            return Ok(None);
        };
        Ok(Some(UpdateReleaseInfo {
            version: tag_name.trim_start_matches(['v', 'V']).to_owned(),
            published_at: String::new(),
            release_url: format!("{DEFAULT_GITHUB_RELEASE_TAG_BASE_URL}/{tag_name}"),
            notes: String::new(),
            download_url: format!("{DEFAULT_GITHUB_DOWNLOAD_BASE_URL}/{tag_name}/{asset}"),
            sha256_hex: String::new(),
            signature_hex: String::new(),
        }))
    }
}

fn extract_notes_from_release_body(body: &str) -> Option<String> {
    let mut lines = Vec::new();
    for raw in body.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("**Full Changelog**")
            || trimmed.starts_with("Full Changelog:")
        {
            continue;
        }
        let cleaned = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
            .unwrap_or(trimmed)
            .replace("**", "");
        let cleaned = cleaned.trim();
        if !cleaned.is_empty() {
            lines.push(format!("• {cleaned}"));
        }
        if lines.len() >= 8 {
            break;
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

fn extract_release_tag_from_url(url: &str) -> Option<String> {
    let (_, tag) = url.trim().rsplit_once("/releases/tag/")?;
    let clean = tag.split(['?', '#']).next()?.trim().trim_end_matches('/');
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_owned())
    }
}

impl UpdateClient for GitHubUpdateClient {
    fn check_latest(
        &self,
        channel: UpdateChannel,
    ) -> Result<Option<UpdateReleaseInfo>, UpdaterError> {
        if !self.releases_api_url.starts_with("https://") {
            return Err(UpdaterError::Network(
                "update endpoint must use HTTPS".to_owned(),
            ));
        }

        let user_agent = format!("ClipboardX/{}", self.current_version);
        match self.check_latest_via_api(channel, &user_agent) {
            Ok(res) => Ok(res),
            Err(api_err) if self.releases_api_url == DEFAULT_GITHUB_RELEASES_URL => {
                tracing::warn!(error = %api_err, "GitHub API update check failed; trying web redirect fallback");
                match self.check_latest_via_web_redirect(&user_agent) {
                    Ok(res) => Ok(res),
                    Err(web_err) => {
                        tracing::warn!(error = %web_err, "GitHub web update fallback failed");
                        Err(api_err)
                    }
                }
            }
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool) -> GitHubReleaseDto {
        GitHubReleaseDto {
            tag_name: tag.to_owned(),
            draft: false,
            prerelease,
            html_url: format!("https://github.com/ifSadEveryDay/ClipboardX/releases/tag/{tag}"),
            body: "### ✨ 新增\n- **左右键**切换标签\n".to_owned(),
            published_at: Some("2026-12-09T07:00:00Z".to_owned()),
            assets: vec![GitHubAssetDto {
                name: "clipboardx-windows-x86_64-portable.zip".to_owned(),
                browser_download_url: format!(
                    "https://github.com/ifSadEveryDay/ClipboardX/releases/download/{tag}/clipboardx-windows-x86_64-portable.zip"
                ),
                digest: Some(format!("sha256:{}", "ab".repeat(32))),
            }],
        }
    }

    #[test]
    fn newer_release_maps_to_platform_asset_with_github_digest() {
        let client = GitHubUpdateClient::new("0.3.4-custom.7").with_platform_key("windows-x86_64");
        let info = client.release_to_info(release("v0.3.4-custom.8", false));
        let info = info.as_ref();
        assert_eq!(info.map(|i| i.version.as_str()), Some("0.3.4-custom.8"));
        assert_eq!(info.map(|i| i.sha256_hex.len()), Some(64));
        assert_eq!(info.map(|i| i.notes.as_str()), Some("• 左右键切换标签"));
        assert!(info.is_some_and(|i| i.download_url.ends_with("portable.zip")));
    }

    #[test]
    fn same_or_older_release_and_unknown_platform_are_ignored() {
        let client = GitHubUpdateClient::new("0.3.4-custom.8").with_platform_key("windows-x86_64");
        assert!(
            client
                .release_to_info(release("v0.3.4-custom.8", false))
                .is_none()
        );
        assert!(
            client
                .release_to_info(release("v0.3.4-custom.7", false))
                .is_none()
        );
        let linux = GitHubUpdateClient::new("0.1.0").with_platform_key("linux-x86_64");
        assert!(
            linux
                .release_to_info(release("v0.3.4-custom.8", false))
                .is_none()
        );
    }

    #[test]
    fn extracts_release_tag_from_redirect_url() {
        assert_eq!(
            extract_release_tag_from_url(
                "https://github.com/ifSadEveryDay/ClipboardX/releases/tag/v0.2.0/?foo=1"
            ),
            Some("v0.2.0".to_owned())
        );
        assert_eq!(
            extract_release_tag_from_url("https://github.com/ifSadEveryDay/ClipboardX/releases"),
            None
        );
    }
}
