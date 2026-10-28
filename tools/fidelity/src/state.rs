//! The graphics state dump schema shared by every producer (vanilla tracer, gputap, rsf-game) and
//! `fidelity statediff`: docs/client/STATE-DUMP.md. Values stay `serde_json::Value` so a producer's
//! encodings round-trip untouched; fields a producer can't fill are omitted.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SCHEMA: u32 = 1;

/// A typed value: `float|int|vector|matrix|texture` (any other string is compared as given).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Entry {
    #[serde(rename = "type")]
    pub ty: String,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Optional (rsf): `linear` when the producer converted a colour before upload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
}

impl Entry {
    fn new(ty: &str, value: Value) -> Self {
        Self {
            ty: ty.into(),
            value,
            by: None,
            space: None,
        }
    }

    pub fn float(v: f32) -> Self {
        Self::new("float", json!(v))
    }

    pub fn int(v: i64) -> Self {
        Self::new("int", json!(v))
    }

    pub fn vector(v: [f32; 4]) -> Self {
        Self::new("vector", json!(v))
    }

    /// A colour whose alpha we don't use: the diff then compares rgb only.
    pub fn rgb(v: [f32; 3]) -> Self {
        Self::new("vector", json!(v))
    }

    /// 16 numbers, column-major.
    pub fn matrix(cols: [[f32; 4]; 4]) -> Self {
        Self::new("matrix", json!(cols.concat()))
    }

    pub fn texture(t: Option<Texture>) -> Self {
        Self::new("texture", t.map_or(Value::Null, |t| json!(t)))
    }

    pub fn linear(mut self) -> Self {
        self.space = Some("linear".into());
        self
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Texture {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim: Option<String>,
}

pub type Props = BTreeMap<String, Entry>;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Material {
    pub name: String,
    pub shader: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<bool>,
    #[serde(default)]
    pub props: Props,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub renderer: String,
    pub material: String,
    #[serde(default)]
    pub props: Props,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Light {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    /// `color`, `intensity`, `rotation` and any producer extras.
    #[serde(flatten)]
    pub fields: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Draw {
    pub seq: u64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub shader: Option<String>,
    #[serde(default)]
    pub pass: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub dxbc_hash: Option<String>,
    #[serde(default)]
    pub cbuffers: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct StateFile {
    pub schema: u32,
    pub source: String,
    #[serde(default)]
    pub build: String,
    #[serde(default)]
    pub scene: String,
    #[serde(default)]
    pub t_ms: u64,
    #[serde(default)]
    pub globals: Props,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub materials: Vec<Material>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub compute: BTreeMap<String, Props>,
    #[serde(default)]
    pub lights: Vec<Light>,
    #[serde(default)]
    pub render_settings: BTreeMap<String, Value>,
    #[serde(default)]
    pub objects: BTreeMap<String, BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draws: Vec<Draw>,
}

impl StateFile {
    /// `<root>/<source>/<scene>.json`, root = `out/state/<build>/<label>`.
    pub fn path(root: &Path, source: &str, scene: &str) -> PathBuf {
        root.join(source).join(format!("{scene}.json"))
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let f: Self = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if f.schema != SCHEMA {
            return Err(format!("{}: schema {} (want {SCHEMA})", path.display(), f.schema));
        }
        Ok(f)
    }
}
