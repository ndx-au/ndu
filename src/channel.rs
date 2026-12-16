use std::env;
use std::path::Path;

use crate::manifest::INSTALLER_PUBLISHER;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Channel {
    Dev,
    Release,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visibility {
    Private,
    Public,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelResolution {
    pub channel: Channel,
    pub visibility: Visibility,
    pub transport: &'static str,
    pub requires_gh: bool,
    pub publisher: String,
    pub url: String,
}

pub fn which_in_path(bin: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(bin);
        candidate.is_file() && is_executable(&candidate)
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|m| (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub fn resolve_channel(
    channel: &str,
    visibility: &str,
    repo: &str,
    tag: &str,
    asset: &str,
    raw_base: Option<&str>,
    release_base: Option<&str>,
) -> Result<ChannelResolution, String> {
    let vis = match visibility {
        "private" => Visibility::Private,
        "public" => Visibility::Public,
        other => return Err(format!("Unsupported repository visibility: {other}")),
    };
    match channel {
        "dev" => match vis {
            Visibility::Private => {
                if !which_in_path("gh") {
                    return Err("Install GitHub CLI (gh), then run gh auth login.".to_string());
                }
                Ok(ChannelResolution {
                    channel: Channel::Dev,
                    visibility: vis,
                    transport: "gh-api",
                    requires_gh: true,
                    publisher: repo.to_string(),
                    url: format!("repos/{repo}/releases/tags/{tag}"),
                })
            }
            Visibility::Public => {
                let env_raw = env::var("NDU_RAW_BASE").ok();
                let base = raw_base
                    .or(env_raw.as_deref())
                    .map(|s| s.trim_end_matches('/').to_string())
                    .unwrap_or_else(|| format!("https://raw.githubusercontent.com/{repo}"));
                Ok(ChannelResolution {
                    channel: Channel::Dev,
                    visibility: vis,
                    transport: "anonymous-https",
                    requires_gh: false,
                    publisher: repo.to_string(),
                    url: format!("{base}/{tag}/{asset}"),
                })
            }
        },
        "release" => {
            let env_rel = env::var("NDU_RELEASE_BASE").ok();
            let base = release_base
                .or(env_rel.as_deref())
                .map(|s| s.trim_end_matches('/').to_string())
                .unwrap_or_else(|| format!("https://github.com/{repo}/releases/download"));
            Ok(ChannelResolution {
                channel: Channel::Release,
                visibility: vis,
                transport: "pinned-manifest",
                requires_gh: false,
                publisher: repo.to_string(),
                url: format!("{base}/{tag}/{asset}"),
            })
        }
        other => Err(format!("Unsupported channel: {other}")),
    }
}

pub fn default_channel_resolution(
    channel: &str,
    visibility: &str,
    tag: &str,
) -> Result<ChannelResolution, String> {
    resolve_channel(
        channel,
        visibility,
        INSTALLER_PUBLISHER,
        tag,
        "ndx-dev-utils",
        None,
        None,
    )
}

pub(crate) fn install_channel(channel: &str, visibility: &str) -> Result<&'static str, String> {
    let saved;
    let channel = match (channel, visibility) {
        ("", "private") => "dev",
        ("", "public") => {
            saved = crate::updater::home_dir().ok().and_then(|home| {
                std::fs::read_to_string(home.join(".local/share/ndx-dev-utils/current/channel"))
                    .ok()
            });
            match saved.as_deref() {
                Some("beta") => "beta",
                Some("stable") => "stable",
                _ => "alpha",
            }
        }
        _ => channel,
    };
    match (channel, visibility) {
        ("dev", "private") => Ok("dev"),
        ("alpha" | "release", "public") => Ok("alpha"),
        ("beta", "public") => Ok("beta"),
        ("stable", "public") => Ok("stable"),
        (_, "public" | "private") => Err(format!(
            "Unsupported {visibility} install channel: {channel}"
        )),
        _ => Err(format!("Unsupported repository visibility: {visibility}")),
    }
}

#[cfg(test)]
mod install_channel_tests {
    use super::install_channel;

    #[test]
    fn explicit_private_visibility_defaults_to_dev() {
        assert_eq!(install_channel("", "private").unwrap(), "dev");
        assert!(install_channel("alpha", "private").is_err());
    }
}
