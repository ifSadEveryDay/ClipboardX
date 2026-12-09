#![forbid(unsafe_code)]

//! ClipboardX updater: asks GitHub for the newest release of this repository, downloads the
//! platform asset straight from its Releases, and swaps the executable atomically with rollback.

pub mod github;
mod http;
pub mod installer;
pub mod manifest;

pub use github::{GitHubUpdateClient, update_asset_name};
pub use installer::{
    apply_atomic_binary_replacement, can_self_update_directory, cleanup_stale_backup,
    download_release, verify_staged_file,
};
pub use manifest::{
    DEFAULT_RELEASE_PUBLIC_KEY_HEX, ManifestAsset, RELEASE_DOWNLOAD_PREFIX,
    RELEASE_MANIFEST_ASSET_NAME, RELEASE_REPO_SLUG, SignedUpdateManifest,
    canonical_asset_signing_bytes, current_platform_key, is_newer_semver, is_trusted_release_url,
    verify_ed25519_hex, verify_release_asset,
};
