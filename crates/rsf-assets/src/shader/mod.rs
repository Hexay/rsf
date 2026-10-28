//! Shader (class 48) metadata through the generic reader: name, property schema with defaults
//! and attributes, keywords, and per-pass render state and tags. The GPU programs (D3D11 only)
//! are pruned unread; see research/12-client-assets.md section 5.

pub mod blob_params;
pub mod params;
pub mod program;
mod state;
pub mod usage;
pub mod variant;

pub use state::{Driven, RenderState, blend, cull, queue_number};

use crate::object::{self, Value};
use crate::section::Section;
use crate::serialized::Object;
use std::collections::BTreeMap;
use std::io;

pub const CLASS_SHADER: i32 = 48;

/// Fields stepped over unread: compiled programs, their parameter tables and the blob.
const PRUNE: &[&str] = &[
    "progVertex",
    "progFragment",
    "progGeometry",
    "progHull",
    "progDomain",
    "progRayTracing",
    "offsets",
    "compressedLengths",
    "decompressedLengths",
    "compressedBlob",
    "stageCounts",
];

/// Unity `SerializedPropertyType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PropKind {
    Color,
    Vector,
    Float,
    Range,
    Texture,
    Int,
    Other(i32),
}

impl PropKind {
    fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Color,
            1 => Self::Vector,
            2 => Self::Float,
            3 => Self::Range,
            4 => Self::Texture,
            5 => Self::Int,
            n => Self::Other(n),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub description: String,
    /// Inspector attributes without brackets: `Normal`, `HDR`, `Toggle(_FOO_ON)`, ...
    pub attributes: Vec<String>,
    pub kind: PropKind,
    pub flags: u32,
    /// Colour/vector components; a float or range keeps its default in `[0]` and its range in
    /// `[1..3]`.
    pub default: [f32; 4],
    /// `white`, `black`, `bump`, `gray`, ... for textures.
    pub default_texture: String,
}

impl Property {
    pub fn has_attribute(&self, name: &str) -> bool {
        self.attributes
            .iter()
            .any(|a| a.split('(').next() == Some(name))
    }

    /// `[HDR]`, as an attribute or as the serialized flag (ShaderPropertyFlags.HDR = 16, how
    /// compiled shaders carry it).
    pub fn is_hdr(&self) -> bool {
        self.flags & 16 != 0 || self.has_attribute("HDR")
    }

    /// Keywords this property switches: `Toggle(KW)` gives `KW` (bare `Toggle` gives
    /// `<NAME>_ON`), `KeywordEnum(A, B)` gives `<NAME>_A`, `<NAME>_B`.
    pub fn keywords(&self) -> Vec<String> {
        let upper = self.name.to_ascii_uppercase();
        let mut out = Vec::new();
        for a in &self.attributes {
            let (head, args) = match a.split_once('(') {
                Some((h, rest)) => (h.trim(), rest.trim_end_matches(')').trim()),
                None => (a.trim(), ""),
            };
            match head {
                "Toggle" | "MaterialToggle" | "ToggleOff" if args.is_empty() => {
                    let suffix = if head == "ToggleOff" { "_OFF" } else { "_ON" };
                    out.push(format!("{upper}{suffix}"));
                }
                "Toggle" | "MaterialToggle" | "ToggleOff" => out.push(args.to_string()),
                "KeywordEnum" => out.extend(args.split(',').map(|k| {
                    let k = k.trim().replace(' ', "_").to_ascii_uppercase();
                    format!("{upper}_{k}")
                })),
                _ => {}
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pass {
    pub name: String,
    /// Unity `PassType`: 0 normal, 1 `UsePass`, 2 `GrabPass`.
    pub kind: i32,
    pub tags: BTreeMap<String, String>,
    pub state: RenderState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubShader {
    pub tags: BTreeMap<String, String>,
    pub lod: i32,
    pub passes: Vec<Pass>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shader {
    /// The ShaderLab name, e.g. `Rust/Standard`.
    pub name: String,
    pub props: Vec<Property>,
    pub keywords: Vec<String>,
    pub sub_shaders: Vec<SubShader>,
    pub fallback: String,
}

impl Shader {
    pub fn prop(&self, name: &str) -> Option<&Property> {
        self.props.iter().find(|p| p.name == name)
    }

    /// The first sub-shader's `Queue` tag as a number (2000 without one).
    pub fn queue(&self) -> i32 {
        self.tag("Queue").map_or(2000, queue_number)
    }

    /// A tag of the first sub-shader, else of its first pass; keys compare case-insensitively.
    pub fn tag(&self, key: &str) -> Option<&str> {
        let sub = self.sub_shaders.first()?;
        find_tag(&sub.tags, key).or_else(|| sub.passes.first().and_then(|p| find_tag(&p.tags, key)))
    }

    /// The forward-base pass of the first sub-shader that has one, else the first pass. Tag keys
    /// and values are stored upper-case (`LIGHTMODE=FORWARDBASE`).
    pub fn main_pass(&self) -> Option<&Pass> {
        let forward = |p: &&Pass| {
            p.tags.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("LightMode") && v.eq_ignore_ascii_case("ForwardBase")
            })
        };
        self.sub_shaders
            .iter()
            .find_map(|s| s.passes.iter().find(forward))
            .or_else(|| self.sub_shaders.iter().find_map(|s| s.passes.first()))
    }
}

fn find_tag<'t>(tags: &'t BTreeMap<String, String>, key: &str) -> Option<&'t str> {
    tags.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

/// Reads a Shader object's metadata, pruning its programs.
pub fn read(section: &Section<'_>, o: &Object) -> io::Result<Shader> {
    if o.class_id != CLASS_SHADER {
        return Err(io::Error::other(format!(
            "class {} is not Shader",
            o.class_id
        )));
    }
    let v = object::read_pruned(&section.data, &section.sf, o, PRUNE)?;
    Ok(parse(&v))
}

fn string(v: Option<&Value<'_>>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn array<'v, 'a>(v: Option<&'v Value<'a>>) -> &'v [Value<'a>] {
    v.and_then(Value::as_array).unwrap_or_default()
}

fn tags(v: Option<&Value<'_>>) -> BTreeMap<String, String> {
    match v.and_then(|v| v.get("tags")) {
        Some(Value::Map(m)) => m
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect(),
        _ => BTreeMap::new(),
    }
}

fn property(p: &Value<'_>) -> Property {
    let f = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    Property {
        name: string(p.get("m_Name")),
        description: string(p.get("m_Description")),
        attributes: array(p.get("m_Attributes"))
            .iter()
            .filter_map(|a| a.as_str().map(str::to_string))
            .collect(),
        kind: PropKind::from_i32(p.get("m_Type").and_then(Value::as_i64).unwrap_or(-1) as i32),
        flags: p.get("m_Flags").and_then(Value::as_i64).unwrap_or(0) as u32,
        default: [
            f("m_DefValue[0]"),
            f("m_DefValue[1]"),
            f("m_DefValue[2]"),
            f("m_DefValue[3]"),
        ],
        default_texture: string(p.path("m_DefTexture.m_DefaultName")),
    }
}

fn pass(p: &Value<'_>) -> Pass {
    let state = p.get("m_State");
    let name = string(p.get("m_Name"));
    Pass {
        name: if name.is_empty() {
            string(state.and_then(|s| s.get("m_Name")))
        } else {
            name
        },
        kind: p.get("m_Type").and_then(Value::as_i64).unwrap_or(0) as i32,
        tags: {
            let mut t = tags(state.and_then(|s| s.get("m_Tags")));
            t.extend(tags(p.get("m_Tags")));
            t
        },
        state: state.map(RenderState::parse).unwrap_or_default(),
    }
}

pub fn parse(v: &Value<'_>) -> Shader {
    let form = v.get("m_ParsedForm");
    let at = |k: &str| form.and_then(|f| f.get(k));
    let name = string(at("m_Name"));
    Shader {
        name: if name.is_empty() {
            string(v.get("m_Name"))
        } else {
            name
        },
        props: array(form.and_then(|f| f.path("m_PropInfo.m_Props")))
            .iter()
            .map(property)
            .collect(),
        keywords: array(at("m_KeywordNames"))
            .iter()
            .filter_map(|k| k.as_str().map(str::to_string))
            .collect(),
        sub_shaders: array(at("m_SubShaders"))
            .iter()
            .map(|s| SubShader {
                tags: tags(s.get("m_Tags")),
                lod: s.get("m_LOD").and_then(Value::as_i64).unwrap_or(0) as i32,
                passes: array(s.get("m_Passes")).iter().map(pass).collect(),
            })
            .collect(),
        fallback: string(at("m_FallbackName")),
    }
}

#[cfg(test)]
mod tests;
