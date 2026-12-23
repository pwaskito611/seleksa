use std::time::Duration;

use anyhow::{Context, Result};
use semver::Version;
use serde::Deserialize;

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/pwaskito611/seleksa/releases/latest";
pub const LATEST_RELEASE_PAGE: &str = "https://github.com/pwaskito611/seleksa/releases/latest";

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
}

#[derive(Debug)]
pub struct UpdateInfo {
    pub version: String,
}

pub fn check_for_update(current_version: &str) -> Result<Option<UpdateInfo>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("Seleksa/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("Gagal menyiapkan pemeriksaan pembaruan")?;

    let release: GitHubRelease = client
        .get(LATEST_RELEASE_API)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .context("Gagal menghubungi GitHub untuk memeriksa pembaruan")?
        .error_for_status()
        .context("GitHub mengembalikan kesalahan saat memeriksa pembaruan")?
        .json()
        .context("Respons rilis GitHub tidak dapat dibaca")?;

    if is_newer_version(current_version, &release.tag_name)? {
        Ok(Some(UpdateInfo {
            version: release.tag_name,
        }))
    } else {
        Ok(None)
    }
}

fn is_newer_version(current_version: &str, release_tag: &str) -> Result<bool> {
    let current = Version::parse(current_version)
        .with_context(|| format!("Versi aplikasi tidak valid: {current_version}"))?;
    let normalized_tag = release_tag
        .strip_prefix('v')
        .or_else(|| release_tag.strip_prefix('V'))
        .unwrap_or(release_tag);
    let latest = Version::parse(normalized_tag)
        .with_context(|| format!("Tag versi rilis GitHub tidak valid: {release_tag}"))?;

    Ok(latest > current)
}

#[cfg(test)]
mod tests {
    use super::is_newer_version;

    #[test]
    fn compares_release_tags_against_current_version() {
        assert!(is_newer_version("1.1.0", "v1.2.0").unwrap());
        assert!(!is_newer_version("1.1.0", "v1.1.0").unwrap());
        assert!(!is_newer_version("1.1.0", "v1.0.1").unwrap());
    }
}
