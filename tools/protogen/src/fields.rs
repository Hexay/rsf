//! Per-field Rust types and read/write expressions.

use crate::names::{Ctx, Kind, ident, snake};
use crate::schema::FieldDef;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cat {
    Scalar,
    Enum,
    Wrapper,
    Str,
    Bytes,
    Class,
    Value,
}

pub struct Field<'a> {
    pub def: &'a FieldDef,
    /// Rust field identifier.
    pub id: String,
    pub cat: Cat,
    /// Element type path (message, enum, wrapper) or scalar Rust type.
    pub elem: String,
}

impl<'a> Field<'a> {
    pub fn new(def: &'a FieldDef, ctx: &Ctx) -> Result<Self, String> {
        let clr_ref = def.reference.as_deref().or(def.wrapper.as_deref());
        let (cat, elem) = match (def.ty.as_str(), clr_ref) {
            ("message", Some(r)) => (
                if ctx.kind(r) == Kind::Class {
                    Cat::Class
                } else {
                    Cat::Value
                },
                ctx.path(r),
            ),
            ("enum", Some(r)) => (Cat::Enum, ctx.path(r)),
            ("uint64", Some(w)) => (Cat::Wrapper, ctx.path(w)),
            ("string", None) => (Cat::Str, "::std::string::String".into()),
            ("bytes" | "pooledBytes", None) => (Cat::Bytes, "::std::vec::Vec<u8>".into()),
            (t, None) => (
                Cat::Scalar,
                scalar(t)
                    .ok_or_else(|| format!("{}: unknown scalar {t}", def.name))?
                    .0
                    .into(),
            ),
            (t, Some(r)) => return Err(format!("{}: {t} with ref {r}", def.name)),
        };
        Ok(Self {
            def,
            id: ident(snake(&def.name)),
            cat,
            elem,
        })
    }

    pub fn rust_type(&self) -> String {
        if self.def.repeated {
            return format!("::std::vec::Vec<{}>", self.elem);
        }
        match self.cat {
            Cat::Str | Cat::Bytes => format!("::core::option::Option<{}>", self.elem),
            Cat::Class => format!("::core::option::Option<::std::boxed::Box<{}>>", self.elem),
            _ => self.elem.clone(),
        }
    }

    /// Expression reading one element (scalar kinds only).
    pub fn read_expr(&self) -> String {
        match self.cat {
            Cat::Scalar => scalar(&self.def.ty).map_or_else(String::new, |s| s.1.to_string()),
            Cat::Enum => format!("{}(r.read_u64()? as i32)", self.elem),
            Cat::Wrapper => format!("{}(r.read_u64()?)", self.elem),
            Cat::Str => "r.read_string()?".into(),
            Cat::Bytes => "r.read_bytes()?".into(),
            Cat::Class | Cat::Value => String::new(),
        }
    }

    /// Statement writing one element `v` (a value for Copy kinds, a reference for strings/bytes).
    pub fn write_stmt(&self, v: &str) -> String {
        match self.cat {
            Cat::Scalar => {
                scalar(&self.def.ty).map_or_else(String::new, |s| s.2.replace("{v}", v)) + ";"
            }
            Cat::Enum => format!("w.u64({v}.0 as u64);"),
            Cat::Wrapper => format!("w.u64({v}.0);"),
            Cat::Str => format!("w.string({v})?;"),
            Cat::Bytes => format!("w.bytes({v});"),
            Cat::Class | Cat::Value => String::new(),
        }
    }

    /// The value Serialize compares against and a non-delta decode resets to.
    pub fn default_expr(&self) -> String {
        let lit = self.def.default.as_deref().unwrap_or("0");
        if matches!(lit, "0" | "null" | "zero") {
            return "::core::default::Default::default()".into();
        }
        match (self.cat, self.def.ty.as_str()) {
            (Cat::Scalar, "bool") => "true".into(),
            (Cat::Scalar, t @ ("float" | "double")) => {
                let dot = if lit.contains(['.', 'E', 'e']) {
                    ""
                } else {
                    ".0"
                };
                format!("{lit}{dot}_{}", if t == "float" { "f32" } else { "f64" })
            }
            (Cat::Enum | Cat::Wrapper, _) => format!("{}({lit})", self.elem),
            _ => lit.to_string(),
        }
    }

    /// Condition under which Serialize's `nonDefault` guard writes a Copy-kind field.
    pub fn non_default(&self) -> String {
        let s = format!("self.{}", self.id);
        let custom = self
            .def
            .default
            .as_deref()
            .filter(|d| !matches!(*d, "0" | "zero" | "null"));
        match (self.cat, self.def.ty.as_str(), custom) {
            (Cat::Scalar, "bool", Some(_)) => format!("!{s}"),
            (Cat::Scalar, "bool", _) => s,
            (Cat::Value, _, _) => format!("!crate::ValueMessage::is_default(&{s})"),
            (Cat::Scalar, "float" | "double", None) => format!("{s} != 0.0"),
            (Cat::Scalar, _, None) => format!("{s} != 0"),
            (Cat::Enum | Cat::Wrapper, _, None) => format!("{s}.0 != 0"),
            _ => format!("{s} != {}", self.default_expr()),
        }
    }

    pub fn tag(&self) -> String {
        format!("&{:?}", self.def.tag())
    }

    pub fn reserve(&self) -> Result<usize, String> {
        self.def
            .reserve
            .ok_or_else(|| format!("{}: nested message without a reserve", self.def.name))
    }
}

/// (Rust type, read expression, write template) for each schema scalar.
fn scalar(t: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match t {
        // int32 is written as a sign-extended 64-bit varint and read back truncated.
        "int32" => ("i32", "r.read_u64()? as i32", "w.u64({v} as u64)"),
        "int64" => ("i64", "r.read_u64()? as i64", "w.u64({v} as u64)"),
        "uint32" => ("u32", "r.read_u32()?", "w.u32({v})"),
        "uint64" => ("u64", "r.read_u64()?", "w.u64({v})"),
        "sint32" => ("i32", "r.read_zigzag32()?", "w.zigzag32({v})"),
        "sint64" => ("i64", "r.read_zigzag64()?", "w.zigzag64({v})"),
        "sfixed32" => ("i32", "r.read_fixed32()?", "w.fixed32({v})"),
        "sfixed64" => ("i64", "r.read_fixed64()?", "w.fixed64({v})"),
        "float" => ("f32", "r.read_f32()?", "w.f32({v})"),
        "double" => ("f64", "r.read_f64()?", "w.f64({v})"),
        "bool" => ("bool", "r.read_bool()?", "w.bool({v})"),
        _ => return None,
    })
}
