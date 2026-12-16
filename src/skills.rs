//! Manage the opt-in skills independently of the suite's binaries.
use crate::updater::{FileLock, create_unique_dir, home_dir};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

type SkillAssets = &'static [(&'static str, &'static [u8])];

include!(concat!(env!("OUT_DIR"), "/shipped_skills.rs"));

const TARGETS: &[(&str, &str)] = &[
    ("agents", ".agents/skills"),
    ("codex", ".codex/skills"),
    ("claude", ".claude/skills"),
    ("opencode", ".config/opencode/skills"),
    ("agy", ".gemini/antigravity-cli/skills"),
];

type Hashes = BTreeMap<String, String>;
const STATE_PATH: &str = ".local/share/ndx-dev-utils-skills";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Update,
    Remove,
    List,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    targets: BTreeMap<String, BTreeMap<String, Hashes>>,
}

fn checksum(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn load(root: &Path) -> Result<State, String> {
    let manifest = root.join("manifest.json");
    match fs::symlink_metadata(&manifest) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(State::default()),
        Ok(meta) if meta.is_file() => {
            serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Cannot read skill ownership manifest: {e}"))
        }
        Ok(_) => Err(format!(
            "Cannot use nonregular manifest {}",
            manifest.display()
        )),
        Err(e) => Err(e.to_string()),
    }
}

fn save(root: &Path, state: &State) -> Result<(), String> {
    let stage = create_unique_dir(root, ".manifest-")?;
    let pending = stage.join("manifest.json");
    let result = fs::write(&pending, serde_json::to_vec_pretty(state).unwrap())
        .and_then(|()| fs::rename(&pending, root.join("manifest.json")))
        .map_err(|e| format!("Cannot write skill ownership manifest: {e}"));
    let _ = fs::remove_dir_all(stage);
    result
}

fn target_root(home: &Path, name: &str, create: bool) -> Result<Option<PathBuf>, String> {
    let relative = TARGETS
        .iter()
        .find_map(|(id, path)| (*id == name).then_some(*path))
        .ok_or_else(|| format!("Unknown skill harness {name}"))?;
    let path = home.join(relative);
    match fs::symlink_metadata(&path) {
        Ok(_) => {
            let resolved = path
                .canonicalize()
                .map_err(|e| format!("Cannot resolve {}: {e}", path.display()))?;
            // Only recognized harness directories may be shared. Do not follow an
            // alias into a project, profile, or directory outside this home.
            if resolved.is_dir() && TARGETS.iter().any(|(_, path)| home.join(path) == resolved) {
                Ok(Some(resolved))
            } else {
                Err(format!(
                    "Preserved unsupported skill directory {}",
                    path.display()
                ))
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
            create_beneath(home, Path::new(relative))?;
            Ok(Some(path))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Cannot inspect {}: {e}", path.display())),
    }
}

fn create_beneath(home: &Path, relative: &Path) -> Result<PathBuf, String> {
    let mut path = home.to_path_buf();
    for part in relative.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(format!("Preserved unmanaged path {}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&path)
                    .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
            }
            Err(e) => return Err(format!("Cannot inspect {}: {e}", path.display())),
        }
    }
    Ok(path)
}

fn matches(path: &Path, hashes: &Hashes) -> bool {
    fn read(root: &Path, dir: &Path, hashes: &Hashes, files: &mut Hashes) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap();
            if kind.is_dir() {
                if !hashes
                    .keys()
                    .any(|file| Path::new(file).starts_with(relative))
                {
                    return Err(io::Error::other("unmanaged skill directory"));
                }
                read(root, &path, hashes, files)?;
            } else if kind.is_file() {
                files.insert(
                    relative.to_string_lossy().into_owned(),
                    checksum(&fs::read(path)?),
                );
            } else {
                return Err(io::Error::other("unmanaged skill entry"));
            }
        }
        Ok(())
    }

    let mut current = Hashes::new();
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
        && read(path, path, hashes, &mut current).is_ok()
        && &current == hashes
}

fn replace(
    target: &Path,
    name: &str,
    assets: &[(&str, &[u8])],
    old: Option<&Hashes>,
) -> Result<bool, String> {
    let path = target.join(name);
    if fs::symlink_metadata(&path).is_ok() && !old.is_some_and(|owned| matches(&path, owned)) {
        eprintln!("Preserved modified or unmanaged skill {}", path.display());
        return Ok(false);
    }
    let stage = create_unique_dir(target, ".ndu-skill-")?;
    let result = (|| -> io::Result<bool> {
        let pending = stage.join("new");
        for (name, data) in assets {
            let destination = pending.join(name);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::write(destination, data)?;
        }
        let backup = stage.join("previous");
        let had_previous = if fs::symlink_metadata(&path).is_ok() {
            if !old.is_some_and(|owned| matches(&path, owned)) {
                eprintln!("Preserved modified or unmanaged skill {}", path.display());
                return Ok(false);
            }
            fs::rename(&path, &backup)?;
            true
        } else {
            false
        };
        if let Err(error) = fs::rename(&pending, &path) {
            if had_previous && let Err(restore) = fs::rename(&backup, &path) {
                return Err(io::Error::other(format!(
                    "{error}; original remains at {} ({restore})",
                    backup.display()
                )));
            }
            return Err(error);
        }
        Ok(true)
    })();
    if result.is_ok() || !stage.join("previous").exists() {
        let _ = fs::remove_dir_all(stage);
    }
    result.map_err(|e| format!("Cannot install skill {}: {e}", path.display()))
}

fn detect(home: &Path) -> Vec<String> {
    TARGETS
        .iter()
        .filter(|(_, relative)| home.join(relative).parent().is_some_and(Path::is_dir))
        .map(|(name, _)| (*name).to_string())
        .collect()
}

fn target_id(home: &Path, target: &Path) -> &'static str {
    TARGETS
        .iter()
        .find(|(_, path)| home.join(path) == target)
        .expect("validated harness destination")
        .0
}

fn require_managed(home: &Path, state: &State, requested: &[String]) -> Result<(), String> {
    for name in requested {
        let target = target_root(home, name, false);
        if let Ok(Some(path)) = &target
            && state.targets.contains_key(target_id(home, path))
        {
            continue;
        }
        let hint = if state.targets.is_empty() {
            "No harnesses are opted in. Run --list-skills or --install-skills.".to_string()
        } else {
            let scopes = state
                .targets
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Opted-in targets: {scopes}. Select one with --skill-harness or run --list-skills."
            )
        };
        return Err(match target {
            Ok(_) => format!("Skill harness {name} is missing or unmanaged. {hint}"),
            Err(error) => format!("{error}. {hint}"),
        });
    }
    Ok(())
}

fn apply(
    home: &Path,
    root: &Path,
    mut state: State,
    action: Action,
    requested: &[String],
    quiet: bool,
) -> Result<(), String> {
    if action != Action::Install {
        require_managed(home, &state, requested)?;
    }
    let requested = if requested.is_empty() {
        if action == Action::Install {
            detect(home)
        } else {
            state.targets.keys().cloned().collect()
        }
    } else {
        requested.to_vec()
    };
    if requested.is_empty() && action == Action::Install {
        return Err("No supported harness detected. Pass --skill-harness NAME.".into());
    }
    let mut handled = BTreeSet::new();
    for name in requested {
        let Some(target) = target_root(home, &name, action == Action::Install)? else {
            // Unqualified removal clears opt-ins for deleted directories.
            if action == Action::Remove {
                state.targets.remove(&name);
                save(root, &state)?;
            }
            continue;
        };
        let canonical = target_id(home, &target);
        if !handled.insert(canonical) {
            continue;
        }
        if action != Action::Install && !state.targets.contains_key(canonical) {
            continue;
        }
        state.targets.entry(canonical.into()).or_default();
        for (skill, assets) in SHIPPED_SKILLS {
            let state_entry = state.targets.get_mut(canonical).unwrap();
            let old = state_entry.get(*skill);
            let path = target.join(skill);
            if action == Action::Remove {
                if let Some(owned) = old {
                    if matches(&path, owned) {
                        fs::remove_dir_all(&path)
                            .map_err(|e| format!("Cannot remove {}: {e}", path.display()))?;
                        if !quiet {
                            println!("Removed {}", path.display());
                        }
                    } else if fs::symlink_metadata(&path).is_ok() {
                        eprintln!("Preserved modified skill {}", path.display());
                    }
                    state_entry.remove(*skill);
                    save(root, &state)?;
                }
                continue;
            }
            let current: Hashes = assets
                .iter()
                .map(|(relative, data)| ((*relative).to_string(), checksum(data)))
                .collect();
            if let Some(owned) = old
                && matches(&path, &current)
            {
                // The previous write may have activated the skill before
                // persisting the updated manifest. Recover known ownership.
                if owned != &current {
                    state_entry.insert((*skill).into(), current);
                    save(root, &state)?;
                }
                continue;
            }
            if replace(&target, skill, assets, old)? {
                state_entry.insert((*skill).into(), current);
                save(root, &state)?;
                if !quiet {
                    println!("Installed {}", path.display());
                }
            }
        }
        if action == Action::Remove {
            state.targets.remove(canonical);
        }
        save(root, &state)?;
    }
    Ok(())
}

fn skill_status(path: &Path, hashes: Option<&Hashes>) -> Option<&'static str> {
    match hashes {
        Some(hashes) if matches(path, hashes) => Some("managed"),
        Some(_) => Some("modified or missing"),
        None if fs::symlink_metadata(path).is_ok() => Some("unmanaged"),
        None => None,
    }
}

#[derive(Serialize)]
struct HarnessStatus {
    name: &'static str,
    path: PathBuf,
    status: &'static str,
    error: Option<String>,
    skills: BTreeMap<&'static str, &'static str>,
}

#[derive(Serialize)]
struct SkillList {
    harnesses: Vec<HarnessStatus>,
    available: Vec<&'static str>,
}

fn skill_list(home: &Path, state: &State, requested: &[String]) -> SkillList {
    let harnesses = TARGETS
        .iter()
        .filter(|(name, _)| requested.is_empty() || requested.iter().any(|item| item == name))
        .map(|&(name, relative)| {
            let mut harness = HarnessStatus {
                name,
                path: home.join(relative),
                status: "not installed",
                error: None,
                skills: BTreeMap::new(),
            };
            match target_root(home, name, false) {
                Ok(Some(path)) => {
                    let selected = state.targets.get(target_id(home, &path));
                    harness.status = if selected.is_some() {
                        "opted in"
                    } else {
                        "unmanaged"
                    };
                    harness.skills = SHIPPED_SKILLS
                        .iter()
                        .filter_map(|(skill, _)| {
                            let hashes = selected.and_then(|owned| owned.get(*skill));
                            skill_status(&path.join(skill), hashes).map(|status| (*skill, status))
                        })
                        .collect();
                    harness.path = path;
                }
                Ok(None) => {}
                Err(error) => {
                    harness.status = "unavailable";
                    harness.error = Some(error);
                }
            }
            harness
        })
        .collect();
    SkillList {
        harnesses,
        available: SHIPPED_SKILLS.iter().map(|(name, _)| *name).collect(),
    }
}

fn home_and_state(harnesses: &[String]) -> Result<(PathBuf, PathBuf), String> {
    for name in harnesses {
        if !TARGETS.iter().any(|(id, _)| name == id) {
            return Err(format!("Unknown skill harness {name}; see --help"));
        }
    }
    let home = home_dir()?.canonicalize().map_err(|e| e.to_string())?;
    let root = home.join(STATE_PATH);
    match fs::symlink_metadata(&root) {
        Ok(meta) => {
            if !meta.is_dir() || root.canonicalize().map_err(|e| e.to_string())? != root {
                return Err(format!("Preserved unmanaged path {}", root.display()));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Cannot inspect {}: {e}", root.display())),
    }
    Ok((home, root))
}

pub fn list_json(harnesses: &[String]) -> Result<(), String> {
    let (home, root) = home_and_state(harnesses)?;
    let report = skill_list(&home, &load(&root)?, harnesses);
    println!(
        "{}",
        serde_json::to_string(&report).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn run(action: Action, harnesses: &[String], quiet: bool) -> Result<(), String> {
    let (home, root) = home_and_state(harnesses)?;
    if action == Action::List {
        let report = skill_list(&home, &load(&root)?, harnesses);
        for harness in report.harnesses {
            if let Some(error) = harness.error {
                println!("{}: {error}", harness.name);
                continue;
            }
            println!(
                "{}: {} ({})",
                harness.name,
                harness.path.display(),
                harness.status
            );
            // Keep the existing shipped skill ordering in human output.
            for (skill, _) in SHIPPED_SKILLS {
                if let Some(status) = harness.skills.get(skill) {
                    println!("  {skill}: {status}");
                }
            }
        }
        println!("Available skills: {}", report.available.join(", "));
        return Ok(());
    }
    if action != Action::Install && !root.exists() {
        return require_managed(&home, &State::default(), harnesses);
    }
    create_beneath(&home, Path::new(STATE_PATH))?;
    let _lock = FileLock::acquire(&root.join(".lock"))?;
    apply(&home, &root, load(&root)?, action, harnesses, quiet)
}

pub fn offer_install(confirm: impl FnOnce(&str) -> Result<bool, String>) -> Result<(), String> {
    let (home, root) = home_and_state(&[])?;
    let state = load(&root)?;
    if !state.targets.is_empty() {
        let targets = state
            .targets
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "NDU skill opt-in already exists for {targets}. Run ndu skills list to see ownership and federated destinations."
        );
        return Ok(());
    }
    let harnesses: Vec<_> = detect(&home)
        .into_iter()
        .filter(|name| target_root(&home, name, false).is_ok())
        .collect();
    if harnesses.is_empty() {
        println!(
            "No supported agent skill destination detected. Run ndu skills list to inspect harnesses."
        );
        return Ok(());
    }

    let question = format!(
        "Install optional NDU agent skills for {} and keep them updated?",
        harnesses.join(", ")
    );
    if !confirm(&question)? {
        println!("Skipped optional agent skills. Run ndu skills install to opt in later.");
        return Ok(());
    }

    let mut command =
        std::process::Command::new(home.join(".local/share/ndx-dev-utils/current/ndx-dev-utils"));
    command.arg("--install-skills");
    for harness in harnesses {
        command.args(["--skill-harness", &harness]);
    }
    let status = command
        .status()
        .map_err(|e| format!("Cannot install optional agent skills: {e}"))?;
    if !status.success() {
        return Err("Suite binaries are active. Optional skill installation failed. Run ndu skills install to retry.".into());
    }
    Ok(())
}

/// Refresh using the activated binary's asset set, including on a version upgrade.
pub(crate) fn refresh_installed(home: &Path, current: &Path, quiet: bool) -> Result<(), String> {
    let ownership = home.join(STATE_PATH);
    if !fs::symlink_metadata(ownership.join("manifest.json")).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let mut command = std::process::Command::new(current.join("ndx-dev-utils"));
    command.arg("--update-skills");
    if quiet {
        command.arg("--quiet");
    }
    let status = command
        .status()
        .map_err(|e| format!("Cannot refresh opted-in skills: {e}"))?;
    if !status.success() {
        return Err(
            "Binaries are active but skill refresh failed. Rerun ndx-dev-utils --update-skills."
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            Self(create_unique_dir(&std::env::temp_dir(), "ndu-skills-test-").unwrap())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn opt_in_updates_pristine_files_and_keeps_operator_content() {
        let scratch = Scratch::new();
        let home = scratch.0.canonicalize().unwrap();
        let root = create_beneath(&home, Path::new("state")).unwrap();
        let target = create_beneath(&home, Path::new(".claude/skills")).unwrap();
        let requested = vec!["claude".to_string()];
        let occupied = target.join("ndu-sleepi");
        fs::create_dir(&occupied).unwrap();
        fs::write(occupied.join("SKILL.md"), "operator content").unwrap();
        assert!(
            apply(
                &home,
                &root,
                State::default(),
                Action::Install,
                &requested,
                true
            )
            .is_ok()
        );

        let editable = target.join("ndu-rcop/SKILL.md");
        fs::write(&editable, "operator edit").unwrap();
        let pristine = target.join("ndu/SKILL.md");
        let mut state = load(&root).unwrap();
        fs::write(&pristine, "previous distributed version").unwrap();
        state
            .targets
            .get_mut("claude")
            .unwrap()
            .get_mut("ndu")
            .unwrap()
            .insert("SKILL.md".into(), checksum(b"previous distributed version"));
        save(&root, &state).unwrap();
        apply(&home, &root, state, Action::Update, &[], true).unwrap();
        assert_ne!(
            fs::read(&pristine).unwrap(),
            b"previous distributed version"
        );
        assert_eq!(fs::read(&editable).unwrap(), b"operator edit");
        assert_eq!(
            fs::read(occupied.join("SKILL.md")).unwrap(),
            b"operator content"
        );

        let mut installed = load(&root).unwrap();
        assert_eq!(
            skill_status(&occupied, installed.targets["claude"].get("ndu-sleepi")),
            Some("unmanaged")
        );

        // Simulate activation succeeding while updating ownership failed.
        installed
            .targets
            .get_mut("claude")
            .unwrap()
            .get_mut("ndu")
            .unwrap()
            .insert("SKILL.md".into(), checksum(b"older ownership hash"));
        save(&root, &installed).unwrap();
        apply(&home, &root, installed, Action::Update, &[], true).unwrap();
        let repaired = load(&root).unwrap();
        assert_eq!(
            skill_status(&target.join("ndu"), repaired.targets["claude"].get("ndu")),
            Some("managed")
        );
        assert!(!repaired.targets["claude"].contains_key("ndu-sleepi"));

        let extra = target.join("ndu-install/operator-extra-dir");
        fs::create_dir(&extra).unwrap();
        apply(
            &home,
            &root,
            load(&root).unwrap(),
            Action::Remove,
            &[],
            true,
        )
        .unwrap();
        assert!(!pristine.exists());
        assert!(extra.is_dir());
        assert!(editable.is_file());
        assert!(occupied.is_dir());
        assert!(load(&root).unwrap().targets.is_empty());
    }

    #[test]
    fn recognized_aliases_share_ownership_and_foreign_aliases_are_rejected() {
        let scratch = Scratch::new();
        let home = scratch.0.canonicalize().unwrap();
        let root = create_beneath(&home, Path::new("state")).unwrap();
        let target = create_beneath(&home, Path::new(".agents/skills")).unwrap();
        fs::create_dir(home.join(".codex")).unwrap();
        symlink(&target, home.join(".codex/skills")).unwrap();
        let requested = vec!["agents".to_string(), "codex".to_string()];
        apply(
            &home,
            &root,
            State::default(),
            Action::Install,
            &requested,
            true,
        )
        .unwrap();
        assert_eq!(load(&root).unwrap().targets.len(), 1);
        assert_eq!(fs::read_dir(&target).unwrap().count(), SHIPPED_SKILLS.len());
        fs::create_dir(home.join(".claude")).unwrap();
        symlink(&root, home.join(".claude/skills")).unwrap();
        assert!(target_root(&home, "claude", true).is_err());

        fs::remove_file(home.join(".codex/skills")).unwrap();
        let error = apply(
            &home,
            &root,
            load(&root).unwrap(),
            Action::Remove,
            &["codex".into()],
            true,
        )
        .unwrap_err();
        assert!(error.contains("codex is missing or unmanaged"));
        assert!(error.contains("Opted-in targets: agents"));
        assert_eq!(fs::read_dir(&target).unwrap().count(), SHIPPED_SKILLS.len());
        assert!(load(&root).unwrap().targets.contains_key("agents"));
        apply(
            &home,
            &root,
            load(&root).unwrap(),
            Action::Remove,
            &["agents".into()],
            true,
        )
        .unwrap();
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    }
}
