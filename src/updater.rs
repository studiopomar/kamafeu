//! GitHub release checks. Download/install is deliberately user-confirmed.

use serde::Deserialize;
use std::cmp::Ordering;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

pub const GITHUB_REPOSITORY: &str = "studiopomar/kamafeu";
#[cfg(not(target_arch = "wasm32"))]
const UPDATE_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(not(target_arch = "wasm32"))]
const UPDATE_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub html_url: String,
    pub body: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Available {
        version: String,
        url: String,
        notes: String,
    },
    UpToDate,
}

pub fn select_latest_stable_release(releases: Vec<GitHubRelease>) -> Option<GitHubRelease> {
    releases
        .into_iter()
        .find(|release| !release.draft && !release.prerelease)
}

pub fn check_latest_release() -> Result<GitHubRelease, String> {
    #[cfg(target_arch = "wasm32")]
    return Err("verificação de atualização indisponível no navegador".to_string());

    #[cfg(not(target_arch = "wasm32"))]
    {
        let url = format!("https://api.github.com/repos/{GITHUB_REPOSITORY}/releases?per_page=20");
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(UPDATE_CONNECT_TIMEOUT)
            .timeout(UPDATE_REQUEST_TIMEOUT)
            .build();
        let releases = agent
            .get(&url)
            .set("Accept", "application/vnd.github+json")
            .set("User-Agent", "Kamafeu-Studio-Update-Checker")
            .call()
            .map_err(|error| format!("não foi possível consultar o GitHub: {error}"))?
            .into_json::<Vec<GitHubRelease>>()
            .map_err(|error| format!("resposta de atualização inválida: {error}"))?;
        select_latest_stable_release(releases)
            .ok_or_else(|| "nenhuma release estável publicada encontrada".to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreReleaseId {
    Numeric(u64),
    AlphaNumeric(String),
}

impl Ord for PreReleaseId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(left), Self::Numeric(right)) => left.cmp(right),
            (Self::Numeric(_), Self::AlphaNumeric(_)) => Ordering::Less,
            (Self::AlphaNumeric(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNumeric(left), Self::AlphaNumeric(right)) => left.cmp(right),
        }
    }
}

impl PartialOrd for PreReleaseId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<PreReleaseId>,
}

impl SemVer {
    fn parse(value: &str) -> Option<Self> {
        let trimmed = value.trim().trim_start_matches(['v', 'V']);
        if trimmed.is_empty() {
            return None;
        }
        // Per SemVer 2.0.0 §10, build metadata (+...) is ignored in precedence.
        let without_build = trimmed
            .split_once('+')
            .map_or(trimmed, |(before, _)| before);
        let (core, pre_str) = match without_build.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (without_build, None),
        };

        let mut core_parts = core.split('.');
        let major = core_parts.next()?.parse::<u64>().ok()?;
        let minor = match core_parts.next() {
            Some(part) => part.parse::<u64>().ok()?,
            None => 0,
        };
        let patch = match core_parts.next() {
            Some(part) => part.parse::<u64>().ok()?,
            None => 0,
        };
        if core_parts.next().is_some() {
            return None;
        }

        let pre = match pre_str {
            Some(raw) => {
                if raw.is_empty() {
                    return None;
                }
                let mut ids = Vec::new();
                for part in raw.split('.') {
                    if part.is_empty() {
                        return None;
                    }
                    if part.bytes().all(|byte| byte.is_ascii_digit()) {
                        ids.push(PreReleaseId::Numeric(part.parse::<u64>().ok()?));
                    } else {
                        ids.push(PreReleaseId::AlphaNumeric(part.to_string()));
                    }
                }
                ids
            }
            None => Vec::new(),
        };

        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A normal release has higher precedence than a prerelease.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (SemVer::parse(latest), SemVer::parse(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

pub fn classify_release(release: GitHubRelease, current: &str) -> UpdateStatus {
    if !release.draft && !release.prerelease && is_newer(&release.tag_name, current) {
        UpdateStatus::Available {
            version: release.tag_name,
            url: release.html_url,
            notes: release.body.unwrap_or_default(),
        }
    } else {
        UpdateStatus::UpToDate
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify_release, is_newer, select_latest_stable_release, GitHubRelease, UpdateStatus,
    };

    fn sample_release(tag: &str, draft: bool, prerelease: bool) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.to_string(),
            name: Some(tag.to_string()),
            html_url: format!("https://github.com/studiopomar/kamafeu/releases/tag/{tag}"),
            body: Some("notes".to_string()),
            prerelease,
            draft,
        }
    }

    #[test]
    fn compares_release_versions_without_the_v_prefix() {
        assert!(is_newer("v1.2.0", "1.1.9"));
        assert!(!is_newer("v1.1.9", "1.2.0"));
        assert!(!is_newer("v1.2.0-rc.1", "1.2.0"));
    }

    #[test]
    fn compares_semver_prereleases_and_build_metadata_accurately() {
        assert!(is_newer("1.2.0", "1.2.0-rc.1"));
        assert!(!is_newer("1.2.0-rc.1", "1.2.0"));
        assert!(is_newer("1.2.0-rc.2", "1.2.0-rc.1"));
        assert!(is_newer("1.2.0-rc.10", "1.2.0-rc.2"));
        assert!(is_newer("1.2.0-beta.1", "1.2.0-alpha.9"));
        assert!(is_newer("1.2.0-alpha.1", "1.2.0-alpha"));
        assert!(is_newer("1.2.0-alpha", "1.2.0-1"));
        assert!(!is_newer("1.2.0+build.2", "1.2.0+build.1"));
        assert!(!is_newer("not-a-version", "1.2.0"));
        assert!(!is_newer("1.2.0", "not-a-version"));
    }

    #[test]
    fn filters_out_draft_and_prerelease_releases() {
        let releases = vec![
            sample_release("v2.0.0-rc.1", false, true),
            sample_release("v2.0.0", true, false),
            sample_release("v1.9.0", false, false),
        ];
        let selected = select_latest_stable_release(releases).expect("stable release");
        assert_eq!(selected.tag_name, "v1.9.0");

        let only_pre = vec![sample_release("v2.0.0-beta.1", false, true)];
        assert!(select_latest_stable_release(only_pre).is_none());

        assert_eq!(
            classify_release(sample_release("v2.0.0-rc.1", false, true), "1.0.0"),
            UpdateStatus::UpToDate
        );
        assert!(matches!(
            classify_release(sample_release("v2.0.0", false, false), "1.0.0"),
            UpdateStatus::Available { .. }
        ));
    }
}
