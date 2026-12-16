use super::*;
use crate::manifest::parse_semver;

const RELEASE_PIN: &str = "195c232463917e04ac2e517ab8f8a83b932d05e5a2dfa9148187530a3dbf5a8d";
const MANIFEST_ASSET: &str = "ndu-release-v1.json";

pub(super) struct Release {
    pub tag: String,
    pub files: ReleaseAssets,
    pub manifest: Option<SignedManifest>,
    pub pin: Option<String>,
    pub versions: BTreeMap<String, String>,
    pub public_channel: Option<&'static str>,
}

#[derive(Deserialize)]
struct Catalogue {
    tag: String,
}

fn public_tag(tag: &str, channel: &str) -> Result<(), String> {
    let raw = tag
        .strip_prefix('v')
        .ok_or_else(|| format!("Expected a v-prefixed release tag, got {tag}"))?;
    let (core, prerelease) = raw
        .split_once('-')
        .map_or((raw, None), |(v, p)| (v, Some(p)));
    let numeric = |value: &str| {
        !value.is_empty()
            && value.bytes().all(|b| b.is_ascii_digit())
            && (value.len() == 1 || !value.starts_with('0'))
    };
    let channel_matches = match channel {
        "stable" => prerelease.is_none(),
        _ => prerelease
            .and_then(|p| p.strip_prefix(channel))
            .and_then(|p| p.strip_prefix('.'))
            .is_some_and(numeric),
    };
    if core.split('.').count() != 3 || !core.split('.').all(numeric) || !channel_matches {
        return Err(format!("Invalid {channel} release tag: {tag}"));
    }
    parse_semver(tag)?;
    Ok(())
}

pub(super) fn resolve(opts: &Options, host: &str, progress: &Progress) -> Result<Release, String> {
    let channel = crate::channel::install_channel(&opts.channel, &opts.visibility)?;
    if opts.visibility == "private" && opts.manifest.is_none() {
        let (tag, files, versions) = resolve_from_gh(host, progress)?;
        return Ok(Release {
            tag,
            files,
            manifest: None,
            pin: None,
            versions,
            public_channel: None,
        });
    }

    let explicit_source = opts.manifest.as_deref();
    // An explicit filesystem manifest is also the entry point for legacy fixtures.
    let local_fixture = opts.pinned_key.is_some()
        && explicit_source.is_some_and(|source| {
            !source.starts_with("https://") && !source.starts_with("http://")
        });
    let public = opts.visibility == "public" && !local_fixture;
    let release_base = env::var("NDU_RELEASE_BASE")
        .unwrap_or_else(|_| format!("https://github.com/{INSTALLER_PUBLISHER}/releases/download"));
    let release_base = release_base.trim_end_matches('/');

    let requested_tag = opts
        .version
        .clone()
        .or_else(|| env::var("NDU_RELEASE_TAG").ok());
    let discovered_tag = if explicit_source.is_none() {
        let tag = match requested_tag.clone() {
            Some(tag) => tag,
            None => {
                let raw_base = env::var("NDU_RAW_BASE").unwrap_or_else(|_| {
                    format!("https://raw.githubusercontent.com/{INSTALLER_PUBLISHER}")
                });
                let catalogue_url = env::var("NDU_CATALOGUE_URL").unwrap_or_else(|_| {
                    format!(
                        "{}/main/distribution/{channel}.json",
                        raw_base.trim_end_matches('/')
                    )
                });
                let raw = progress
                    .activity(format_args!("Fetching {channel} channel catalogue"), || {
                        http_get_bytes(&catalogue_url)
                    })
                    .map_err(|e| format!("Cannot discover the {channel} channel: {e}"))?;
                let catalogue: Catalogue = serde_json::from_slice(&raw)
                    .map_err(|e| format!("Invalid {channel} channel catalogue: {e}"))?;
                catalogue.tag
            }
        };
        public_tag(&tag, channel)?;
        Some(tag)
    } else {
        None
    };

    let manifest_url = discovered_tag
        .as_ref()
        .map(|tag| format!("{release_base}/{tag}/{MANIFEST_ASSET}"));
    let source = explicit_source
        .or(manifest_url.as_deref())
        .expect("manifest source");
    let manifest_label = discovered_tag.as_ref().map_or_else(
        || "Reading the specified release manifest".to_string(),
        |tag| format!("Fetching release manifest for {tag}"),
    );
    let raw = progress.activity(manifest_label, || {
        if source.starts_with("http://")
            || source.starts_with("https://")
            || source.starts_with("file://")
        {
            http_get_bytes(source)
        } else {
            fs::read(source).map_err(|e| format!("Cannot read manifest {source}: {e}"))
        }
    })?;
    let manifest: SignedManifest =
        serde_json::from_slice(&raw).map_err(|e| format!("Invalid manifest JSON: {e}"))?;
    let pin = if public {
        // Transport or fixture overrides do not change trust for release discovery.
        Some(RELEASE_PIN.to_string())
    } else {
        opts.pinned_key
            .clone()
            .or_else(|| (opts.visibility == "public").then(|| RELEASE_PIN.to_string()))
    };
    let validation = if pin.is_some() {
        "Verifying the Ed25519 release manifest"
    } else {
        "Validating the release manifest"
    };
    progress.activity(validation, || {
        validate_manifest_full(&manifest, pin.as_deref(), None)
    })?;

    let tag = manifest
        .tag
        .clone()
        .unwrap_or_else(|| format!("v{}", manifest.installer.version.trim_start_matches('v')));
    validate_asset_path(&tag)?;
    if public {
        public_tag(&tag, channel)?;
        if discovered_tag
            .as_ref()
            .or(requested_tag.as_ref())
            .is_some_and(|expected| expected != &tag)
        {
            return Err(format!(
                "Signed release tag {tag} does not match the selected release"
            ));
        }
        if manifest.schema != 3
            || manifest.synthetic == Some(true)
            || manifest.channel.as_deref() != Some(channel)
            || manifest.installer.publisher != INSTALLER_PUBLISHER
            || manifest.installer.ndu_command != Some(true)
            || manifest.tag.is_none()
            || manifest.installer.version.trim_start_matches('v') != tag.trim_start_matches('v')
        {
            return Err(format!(
                "Signed manifest does not describe the {channel} NDU release {tag}"
            ));
        }
    }

    let mut files = ReleaseAssets::new();
    let artifact_source = |artifact: &crate::manifest::TargetArtifact, expected_asset: &str| {
        if public {
            if artifact.asset != expected_asset {
                return Err(format!(
                    "Unexpected release asset {} for {host}",
                    artifact.asset
                ));
            }
            return Ok(format!("{release_base}/{tag}/{expected_asset}"));
        }
        Ok(artifact
            .url
            .clone()
            .unwrap_or_else(|| artifact.asset.clone()))
    };
    if let Some(targets) = &manifest.installer.targets {
        let artifact = targets
            .get(host)
            .ok_or_else(|| format!("No installer target for {host}"))?;
        files.insert(
            "ndx-dev-utils".into(),
            (
                artifact_source(artifact, &format!("ndx-dev-utils-{host}"))?,
                artifact.sha256.clone(),
            ),
        );
    } else if public {
        return Err("Signed release is missing installer targets".into());
    }
    if let Some(meshd) = &manifest.meshd {
        let artifact = meshd
            .targets
            .get(host)
            .ok_or_else(|| format!("No meshd target for {host}"))?;
        files.insert(
            "meshd".into(),
            (
                artifact_source(artifact, &format!("meshd-{host}"))?,
                artifact.sha256.clone(),
            ),
        );
    } else if public {
        return Err("Signed release is missing meshd targets".into());
    }
    for (repo, names) in NATIVE_TOOL_BINS {
        let assets = manifest.tools[repo]
            .targets
            .as_ref()
            .map(|targets| {
                targets
                    .get(host)
                    .ok_or_else(|| format!("No {repo} target for {host}"))
            })
            .transpose()?;
        if let Some(assets) = assets {
            if public
                && (assets.len() != names.len()
                    || !names.iter().all(|name| assets.contains_key(*name)))
            {
                return Err(format!(
                    "Signed release is missing the native {repo} asset set for {host}"
                ));
            }
            for (name, digest) in assets {
                let url = if public {
                    format!("{release_base}/{tag}/{name}-{host}")
                } else {
                    name.clone()
                };
                if files.insert(name.clone(), (url, digest.clone())).is_some() {
                    return Err(format!("Duplicate release asset: {name}"));
                }
            }
        } else if public {
            return Err(format!("Signed release is missing {repo} targets"));
        }
    }
    if !files.contains_key("sleepi") {
        return Err(format!(
            "Signed manifest needs a native Sleepi target for {host}"
        ));
    }
    Ok(Release {
        tag,
        files,
        manifest: Some(manifest),
        pin,
        versions: BTreeMap::new(),
        public_channel: public.then_some(channel),
    })
}
