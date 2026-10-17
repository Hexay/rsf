//! CLR names → Rust modules, files and identifiers. Collisions fail generation rather than rename silently.

use std::collections::{BTreeMap, HashMap};

use crate::schema::Schema;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An IProto class: `Option<Box<T>>` when singular.
    Class,
    /// An IProto struct or an external value type (Unity vectors, Uuid): a plain field.
    Value,
    Enum,
    Wrapper,
}

pub struct TypeName {
    /// Namespace module, e.g. `protobuf` for `ProtoBuf.Item/InstanceData`.
    pub module: String,
    /// File (and private module) of the top-level type, e.g. `item`.
    pub file: String,
    /// Nested path flattened, e.g. `ItemInstanceData`.
    pub ident: String,
}

pub struct Ctx {
    pub types: HashMap<String, (TypeName, Kind)>,
}

impl Ctx {
    pub fn new(schema: &Schema) -> Result<Self, String> {
        let mut types = HashMap::new();
        let all = schema
            .messages
            .iter()
            .map(|m| {
                (
                    m.name.as_str(),
                    if m.kind == "class" {
                        Kind::Class
                    } else {
                        Kind::Value
                    },
                )
            })
            .chain(schema.enums.iter().map(|e| (e.name.as_str(), Kind::Enum)))
            .chain(
                schema
                    .wrappers
                    .iter()
                    .map(|w| (w.name.as_str(), Kind::Wrapper)),
            );
        let mut seen: BTreeMap<(String, String), &str> = BTreeMap::new();
        let mut files: BTreeMap<(String, String), &str> = BTreeMap::new();
        for (clr, kind) in all {
            let name = type_name(clr);
            if let Some(other) = seen.insert((name.module.clone(), name.ident.clone()), clr) {
                return Err(format!(
                    "{clr} and {other} both map to {}::{}",
                    name.module, name.ident
                ));
            }
            let top = clr.split('/').next().unwrap_or(clr);
            if let Some(other) = files.insert((name.module.clone(), name.file.clone()), top)
                && other != top
            {
                return Err(format!(
                    "{top} and {other} both map to file {}/{}.rs",
                    name.module, name.file
                ));
            }
            types.insert(clr.to_string(), (name, kind));
        }
        Ok(Self { types })
    }

    pub fn kind(&self, clr: &str) -> Kind {
        self.types.get(clr).map_or(Kind::Class, |t| t.1)
    }

    /// Absolute path of a generated type.
    pub fn path(&self, clr: &str) -> String {
        match self.types.get(clr) {
            Some((n, _)) => format!("crate::generated::{}::{}", n.module, n.ident),
            None => format!("UNKNOWN_TYPE_{clr}"),
        }
    }
}

pub fn type_name(clr: &str) -> TypeName {
    let (outer, nested) = clr.split_once('/').unwrap_or((clr, ""));
    let (ns, top) = outer.rsplit_once('.').unwrap_or(("", outer));
    let parts: Vec<&str> = std::iter::once(top)
        .chain(nested.split('/').filter(|s| !s.is_empty()))
        .collect();
    let module = if ns.is_empty() {
        "global".to_string()
    } else {
        ns.split('.')
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join("_")
    };
    let ident: String = parts
        .iter()
        .flat_map(|p| p.split(|c: char| !c.is_ascii_alphanumeric()))
        .map(capitalize)
        .collect();
    TypeName {
        module,
        file: module_ident(&snake(parts[0])),
        ident,
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_ascii_uppercase().to_string() + c.as_str()
    })
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// `baseNetworkable` → `base_networkable`, `prefabID` → `prefab_id`, `UID` → `uid`.
pub fn snake(s: &str) -> String {
    let chars: Vec<char> = sanitize(s).chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let prev = i.checked_sub(1).map(|j| chars[j]);
            let next = chars.get(i + 1).copied();
            let boundary = prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
                || prev.is_some_and(|p| p.is_ascii_uppercase())
                    && next.is_some_and(|n| n.is_ascii_lowercase());
            if boundary && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "static", "struct", "trait", "true", "type", "unsafe", "use", "where",
    "while", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "try",
    "typeof", "unsized", "virtual", "yield",
];

/// A snake_case identifier, raw if it is a keyword; `self`/`super`/`crate` cannot be raw and get a `_`.
pub fn ident(snake: String) -> String {
    match snake.as_str() {
        "self" | "super" | "crate" | "Self" => snake + "_",
        s if KEYWORDS.contains(&s) => format!("r#{s}"),
        _ => snake,
    }
}

pub fn module_ident(snake: &str) -> String {
    ident(snake.to_string())
}

/// An enum constant: kept as in C# (hence `non_upper_case_globals`), raw when a keyword.
pub fn const_ident(name: &str) -> String {
    ident(sanitize(name))
}
