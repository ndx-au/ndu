//! Strict v1 profiles. Keep each JSON object's original keys until duplicates
//! are checked. A Value or ordinary map alone silently overwrites duplicates.
use serde::{
    Deserialize, Deserializer,
    de::{self, DeserializeOwned, MapAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
};
use unicode_width::UnicodeWidthChar;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    Cpu,
    Memory,
    Swap,
    Disk,
    IoPressure,
    MemoryPressure,
    Load,
    Uptime,
    NetworkRx,
    NetworkTx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Grid,
    Slideshow,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    Auto,
    Dark,
    Light,
    Mono,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Glyphs {
    Auto,
    Ascii,
    Unicode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CollectionProfileKind {
    #[default]
    Default,
    Constrained,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectionConfig {
    pub profile: CollectionProfileKind,
    pub retry_base_seconds: u64,
    pub retry_max_seconds: u64,
    pub retry_max_attempts: u32,
    pub ssh_reuse: bool,
    pub control_persist_seconds: u64,
    pub compact: bool,
    pub compression: bool,
}

impl Default for CollectionConfig {
    fn default() -> Self {
        Self {
            profile: CollectionProfileKind::Default,
            retry_base_seconds: 5,
            retry_max_seconds: 5,
            retry_max_attempts: 1,
            ssh_reuse: false,
            control_persist_seconds: 60,
            compact: false,
            compression: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Threshold {
    pub warn: f64,
    pub critical: f64,
}

#[derive(Debug, Clone)]
pub struct Host {
    pub id: String,
    pub label: String,
    /// None means local. The source is exclusive by construction.
    pub ssh: Option<String>,
    /// Discovered mesh peer — never collected over SSH and never written.
    pub mesh: bool,
    pub mount: String,
    pub interface: Option<String>,
    pub metrics: Vec<Metric>,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub title: Option<String>,
    pub hosts: Vec<Host>,
    /// Whether the interactive launcher should acquire an observer.
    pub mesh: bool,
    pub mesh_setting: Option<bool>,
    pub mode: Mode,
    pub columns: usize,
    pub slide_seconds: u64,
    pub refresh_seconds: u64,
    pub timeout_seconds: u64,
    pub stale_seconds: u64,
    pub parallelism: usize,
    pub theme: Theme,
    pub glyphs: Glyphs,
    pub bars: bool,
    pub footer: bool,
    pub borders: bool,
    pub collection: CollectionConfig,
    pub thresholds: BTreeMap<Metric, Threshold>,
}

#[derive(Default)]
struct Object {
    path: String,
    fields: BTreeMap<String, Box<RawValue>>,
}

impl<'de> Deserialize<'de> for Object {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Keys;
        impl<'de> Visitor<'de> for Keys {
            type Value = Object;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Object, A::Error> {
                let mut object = Object::default();
                while let Some((name, value)) = map.next_entry::<String, _>()? {
                    if object.fields.insert(name.clone(), value).is_some() {
                        return Err(de::Error::custom(format!("duplicate key {name:?}")));
                    }
                }
                Ok(object)
            }
        }
        deserializer.deserialize_map(Keys)
    }
}

impl Object {
    fn parse(path: String, text: &str) -> Result<Self> {
        let mut object: Self = serde_json::from_str(text).map_err(|e| format!("{path}: {e}"))?;
        object.path = path;
        Ok(object)
    }

    fn optional<T: DeserializeOwned>(&mut self, key: &str) -> Result<Option<T>> {
        self.fields
            .remove(key)
            .map(|raw| {
                serde_json::from_str(raw.get()).map_err(|e| format!("{}.{key}: {e}", self.path))
            })
            .transpose()
    }

    fn required<T: DeserializeOwned>(&mut self, key: &str) -> Result<T> {
        self.optional(key)?
            .ok_or_else(|| format!("{}.{key}: required", self.path))
    }

    fn finish(self) -> Result<()> {
        if let Some(key) = self.fields.keys().next() {
            return Err(format!("{}.{key}: unknown field", self.path));
        }
        Ok(())
    }

    fn bounded(&mut self, key: &str, min: u64, max: u64, default: u64) -> Result<u64> {
        let value = self.optional::<f64>(key)?.unwrap_or(default as f64);
        if value.fract() != 0.0 || !(min as f64..=max as f64).contains(&value) {
            return Err(format!(
                "{}.{key}: expected an integer in {min}..={max}",
                self.path
            ));
        }
        Ok(value as u64)
    }

    fn label(&mut self, key: &str) -> Result<Option<String>> {
        let label = self.optional::<String>(key)?;
        if let Some(s) = &label
            && (!s.chars().any(|c| {
                // Braille blank and Hangul fillers can occupy a cell without ink.
                !c.is_whitespace()
                    && !matches!(
                        c,
                        '\u{2800}' | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}'
                    )
                    && c.width().is_some_and(|width| width > 0)
            }) || s.chars().count() > 64
                || s.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                }))
        {
            return Err(format!(
                "{}.{key}: expected 1–64 printable characters",
                self.path
            ));
        }
        Ok(label)
    }

    fn metrics(&mut self, default: &[Metric]) -> Result<Vec<Metric>> {
        let Some(names) = self.optional::<Vec<String>>("metrics")? else {
            return Ok(default.to_vec());
        };
        let path = format!("{}.metrics", self.path);
        if names.is_empty() {
            return Err(format!("{path}: empty list"));
        }
        let mut metrics = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let metric = choice(&format!("{path}[{i}]"), name)?;
            if metrics.contains(&metric) {
                return Err(format!("{path}[{i}]: duplicate metric"));
            }
            metrics.push(metric);
        }
        Ok(metrics)
    }

    fn setting<T: DeserializeOwned>(&mut self, key: &str, default: T) -> Result<T> {
        match self.optional::<String>(key)? {
            Some(name) => choice(&format!("{}.{key}", self.path), &name),
            None => Ok(default),
        }
    }
}

fn choice<T: DeserializeOwned>(path: &str, name: &str) -> Result<T> {
    T::deserialize(de::value::StrDeserializer::<de::value::Error>::new(name))
        .map_err(|e| format!("{path}: {e}"))
}

fn id_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._-".contains(&b)
}

fn valid_id(id: &str) -> bool {
    id.len() <= 63
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id.bytes().all(id_char)
}

fn hosts(raw: Vec<Box<RawValue>>, defaults: &[Metric]) -> Result<Vec<Host>> {
    if !(1..=64).contains(&raw.len()) {
        return Err("$.hosts: expected 1–64 hosts".into());
    }
    let mut ids = HashSet::new();
    let mut result = Vec::new();
    for (i, item) in raw.iter().enumerate() {
        let path = format!("$.hosts[{i}]");
        let mut obj = Object::parse(path.clone(), item.get())?;
        let id = obj.required::<String>("id")?;
        if !valid_id(&id) || !ids.insert(id.clone()) {
            return Err(format!("{path}.id: invalid or duplicate ID"));
        }
        let label = obj.label("label")?.unwrap_or_else(|| id.clone());
        let ssh = obj.optional::<String>("ssh")?;
        let local = obj.optional::<bool>("local")?;
        if !matches!((local, &ssh), (Some(true), None) | (None, Some(_))) {
            return Err(format!("{path}: specify exactly one of local=true or ssh"));
        }
        let interface = obj.optional::<String>("interface")?;
        for (key, value) in [("ssh", &ssh), ("interface", &interface)] {
            if value.as_ref().is_some_and(|s| !valid_id(s)) {
                return Err(format!("{path}.{key}: invalid identifier"));
            }
        }
        let mount = obj
            .optional::<String>("mount")?
            .unwrap_or_else(|| "/".into());
        if !mount.starts_with('/')
            || !mount.bytes().all(|b| b == b'/' || id_char(b))
            || mount.split('/').any(|s| s == "..")
        {
            return Err(format!(
                "{path}.mount: expected an absolute mount without parent components"
            ));
        }
        let metrics = obj.metrics(defaults)?;
        obj.finish()?;
        result.push(Host {
            id,
            label,
            ssh,
            mesh: false,
            mount,
            interface,
            metrics,
        });
    }
    Ok(result)
}

fn thresholds(obj: Object) -> Result<BTreeMap<Metric, Threshold>> {
    let mut result = BTreeMap::new();
    for (name, raw) in obj.fields {
        let path = format!("$.thresholds.{name}");
        let metric = choice(&path, &name)?;
        if !matches!(
            metric,
            Metric::Cpu
                | Metric::Memory
                | Metric::Swap
                | Metric::Disk
                | Metric::IoPressure
                | Metric::MemoryPressure
        ) {
            return Err(format!("{path}: requires a percentage metric"));
        }
        let mut pair = Object::parse(path.clone(), raw.get())?;
        let warn = pair.required::<f64>("warn")?;
        let critical = pair.required::<f64>("critical")?;
        if !(0.0 <= warn && warn < critical && critical <= 100.0) {
            return Err(format!("{path}: expected 0 <= warn < critical <= 100"));
        }
        pair.finish()?;
        result.insert(metric, Threshold { warn, critical });
    }
    Ok(result)
}

fn collection_config(
    raw: Option<Box<RawValue>>,
    refresh_default: &mut u64,
    timeout_default: &mut u64,
    stale_default: &mut u64,
) -> Result<(CollectionProfileKind, Option<Object>)> {
    let Some(raw) = raw else {
        return Ok((CollectionProfileKind::Default, None));
    };
    let mut col = Object::parse("$.collection".into(), raw.get())?;
    let kind = col.setting("profile", CollectionProfileKind::Default)?;
    if kind == CollectionProfileKind::Constrained {
        *refresh_default = 15;
        *timeout_default = 10;
        *stale_default = 60;
    }
    Ok((kind, Some(col)))
}

fn finish_collection(
    kind: CollectionProfileKind,
    col: Option<Object>,
    refresh_seconds: u64,
) -> Result<CollectionConfig> {
    let constrained = kind == CollectionProfileKind::Constrained;
    let default_retry_max = if constrained {
        refresh_seconds.max(120)
    } else {
        refresh_seconds
    };
    let Some(mut col) = col else {
        return Ok(CollectionConfig {
            profile: kind,
            retry_base_seconds: refresh_seconds,
            retry_max_seconds: default_retry_max,
            retry_max_attempts: if constrained { 5 } else { 1 },
            ssh_reuse: constrained,
            control_persist_seconds: 60,
            compact: constrained,
            compression: constrained,
        });
    };
    let retry_base_seconds = col.bounded("retryBaseSeconds", 1, 300, refresh_seconds)?;
    if retry_base_seconds < refresh_seconds {
        return Err("$.collection.retryBaseSeconds: must be >= refreshSeconds".into());
    }
    let retry_max_seconds = col.bounded("retryMaxSeconds", 1, 3600, default_retry_max)?;
    if retry_max_seconds < retry_base_seconds {
        return Err("$.collection.retryMaxSeconds: must be >= retryBaseSeconds".into());
    }
    let retry_max_attempts =
        col.bounded("retryMaxAttempts", 1, 16, if constrained { 5 } else { 1 })? as u32;
    let ssh_reuse = col.optional("sshReuse")?.unwrap_or(constrained);
    let control_persist_seconds = col.bounded("controlPersistSeconds", 5, 600, 60)?;
    let compact = col.optional("compact")?.unwrap_or(constrained);
    let compression = col.optional("compression")?.unwrap_or(constrained);
    col.finish()?;
    Ok(CollectionConfig {
        profile: kind,
        retry_base_seconds,
        retry_max_seconds,
        retry_max_attempts,
        ssh_reuse,
        control_persist_seconds,
        compact,
        compression,
    })
}

impl Profile {
    pub fn parse(text: &str) -> Result<Self> {
        let mut obj = Object::parse("$".into(), text)?;
        obj.optional::<String>("$schema")?;
        if obj.required::<f64>("version")? != 1.0 {
            return Err("$.version: expected 1".into());
        }
        let mut refresh_default = 5;
        let mut timeout_default = 3;
        let mut stale_default = 20;
        let (kind, col_obj) = collection_config(
            obj.fields.remove("collection"),
            &mut refresh_default,
            &mut timeout_default,
            &mut stale_default,
        )?;
        let refresh_seconds = obj.bounded("refreshSeconds", 1, 300, refresh_default)?;
        let timeout_seconds = obj.bounded("timeoutSeconds", 1, 30, timeout_default)?;
        let stale_seconds = obj.bounded("staleSeconds", 2, 3600, stale_default)?;
        if stale_seconds <= refresh_seconds.max(timeout_seconds) {
            return Err(
                "$.staleSeconds: must exceed both refreshSeconds and timeoutSeconds".into(),
            );
        }
        let collection = finish_collection(kind, col_obj, refresh_seconds)?;
        use Metric::*;
        let metrics = obj.metrics(&[Cpu, Memory, Swap, Disk, IoPressure, Load])?;
        let mesh_setting = obj.optional("mesh")?;
        let profile = Self {
            title: obj.label("title")?,
            hosts: hosts(obj.required("hosts")?, &metrics)?,
            mesh: mesh_setting.unwrap_or(false),
            mesh_setting,
            mode: obj.setting("mode", Mode::Grid)?,
            columns: obj.bounded("columns", 0, 8, 0)? as usize,
            slide_seconds: obj.bounded("slideSeconds", 2, 3600, 10)?,
            refresh_seconds,
            timeout_seconds,
            stale_seconds,
            parallelism: obj.bounded("parallelism", 1, 16, 4)? as usize,
            theme: obj.setting("theme", Theme::Auto)?,
            glyphs: obj.setting("glyphs", Glyphs::Auto)?,
            bars: obj.optional("bars")?.unwrap_or(true),
            footer: obj.optional("footer")?.unwrap_or(true),
            borders: obj.optional("borders")?.unwrap_or(true),
            collection,
            thresholds: thresholds(obj.optional("thresholds")?.unwrap_or_default())?,
        };
        obj.finish()?;
        Ok(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_ordered_replacements() {
        use Metric::*;
        let p = Profile::parse(super::super::LOCAL).unwrap();
        assert_eq!(
            (p.mode, p.theme, p.glyphs),
            (Mode::Grid, Theme::Auto, Glyphs::Auto)
        );
        assert_eq!((p.columns, p.parallelism), (0, 4));
        assert_eq!(
            (
                p.slide_seconds,
                p.refresh_seconds,
                p.timeout_seconds,
                p.stale_seconds
            ),
            (10, 5, 3, 20)
        );
        assert!(p.bars && p.footer && p.borders && p.thresholds.is_empty());
        assert_eq!(p.hosts.len(), 1);
        let local = &p.hosts[0];
        assert_eq!(local.label, "local");
        assert!(local.ssh.is_none() && local.interface.is_none());
        assert_eq!(local.mount, "/");
        assert_eq!(local.metrics, [Cpu, Memory, Swap, Disk, IoPressure, Load]);
        let p = Profile::parse(include_str!("../examples/herdr.json")).unwrap();
        assert_eq!(
            p.hosts.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(),
            ["desk", "build-a", "build-b", "tests"]
        );
        assert_eq!(p.hosts[0].metrics, [Cpu, Memory, Disk, IoPressure]);
        assert_eq!(p.hosts[3].metrics, [Cpu, Memory, Swap, MemoryPressure]);
        assert_eq!(p.hosts[1].ssh.as_deref(), Some("builder-a"));
        assert_eq!(p.hosts[1].mount, "/work");
        assert_eq!(p.thresholds[&Disk].warn, 85.0);
        assert_eq!(p.thresholds[&Disk].critical, 95.0);
        assert_eq!(p.collection, CollectionConfig::default());
        assert!(!p.mesh);
    }

    #[test]
    fn constrained_profile_defaults_and_bounds() {
        let constrained = Profile::parse(
            r#"{"version":1,"collection":{"profile":"constrained"},"hosts":[{"id":"edge","ssh":"edge-box"}]}"#,
        )
        .unwrap();
        assert_eq!(constrained.refresh_seconds, 15);
        assert_eq!(constrained.timeout_seconds, 10);
        assert_eq!(constrained.stale_seconds, 60);
        assert!(!constrained.mesh);
        assert_eq!(
            constrained.collection,
            CollectionConfig {
                profile: CollectionProfileKind::Constrained,
                retry_base_seconds: 15,
                retry_max_seconds: 120,
                retry_max_attempts: 5,
                ssh_reuse: true,
                control_persist_seconds: 60,
                compact: true,
                compression: true,
            }
        );

        for (bad_fragment, expected_field) in [
            (
                r#""collection":{"profile":"invalid"}"#,
                "collection.profile",
            ),
            (r#""collection":{"retryBaseSeconds":2}"#, "retryBaseSeconds"),
            (
                r#""collection":{"retryBaseSeconds":30,"retryMaxSeconds":20}"#,
                "retryMaxSeconds",
            ),
            (r#""collection":{"retryMaxAttempts":0}"#, "retryMaxAttempts"),
            (
                r#""collection":{"controlPersistSeconds":4}"#,
                "controlPersistSeconds",
            ),
            (r#""collection":{"unknownField":true}"#, "unknownField"),
        ] {
            let doc = format!(
                r#"{{"version":1,{bad_fragment},"hosts":[{{"id":"edge","ssh":"edge-box"}}]}}"#
            );
            let err = Profile::parse(&doc).unwrap_err();
            assert!(
                err.contains(expected_field),
                "expected {expected_field} in {err}"
            );
        }
    }
}
