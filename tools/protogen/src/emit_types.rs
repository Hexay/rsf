//! Type definitions: message structs with their `Message` impls, enums and id wrappers.

use std::fmt::Write as _;

use crate::emit_codec;
use crate::fields::Field;
use crate::names::{Ctx, Kind, const_ident};
use crate::schema::{EnumDef, MessageDef, WrapperDef};

const UNITY_APPROX: &[&str] = &[
    "UnityEngine.Vector2",
    "UnityEngine.Vector3",
    "UnityEngine.Vector4",
    "UnityEngine.Color",
];

pub fn message(m: &MessageDef, ctx: &Ctx) -> Result<String, String> {
    let fields = m
        .fields
        .iter()
        .map(|f| Field::new(f, ctx))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{}.{e}", m.name))?;
    let mut ids: Vec<&str> = fields.iter().map(|f| f.id.as_str()).collect();
    ids.sort_unstable();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("{}: two fields map to {}", m.name, w[0]));
    }
    let ident = &ctx.types[&m.name].0.ident;
    let mut out = format!(
        "/// `{}`\n#[derive(Debug, Clone, Default, PartialEq)]\npub struct {ident} {{\n",
        m.name
    );
    for f in &fields {
        let _ = writeln!(out, "pub {}: {},", f.id, f.rust_type());
    }
    out.push_str("}\n\n");

    let (merge, uses_delta) = emit_codec::merge_field(&fields);
    let (enc, _) = emit_codec::encode(&fields, false).map_err(|e| format!("{}.{e}", m.name))?;
    let (enc_delta, uses_prev) =
        emit_codec::encode(&fields, true).map_err(|e| format!("{}.{e}", m.name))?;
    let w = if fields.is_empty() { "_w" } else { "w" };
    let delta = if uses_delta { "delta" } else { "_delta" };
    let prev = if uses_prev { "prev" } else { "_prev" };
    let resets = emit_codec::resets(&fields);
    let begin = if resets.is_empty() {
        String::new()
    } else {
        format!("fn begin_merge(&mut self, delta: bool) {{ if !delta {{ {resets} }} }}\n")
    };
    let _ = write!(
        out,
        "impl crate::Message for {ident} {{
const NAME: &'static str = {name:?};
{begin}
fn merge_field(&mut self, r: &mut crate::Reader<'_>, first: u8, last: &mut u32, {delta}: bool) -> ::core::result::Result<(), crate::DecodeError> {{
{merge}
}}

fn encode(&self, {w}: &mut crate::Writer) -> ::core::result::Result<(), crate::EncodeError> {{
{enc}
}}

fn encode_delta(&self, {w}: &mut crate::Writer, {prev}: &Self) -> ::core::result::Result<(), crate::EncodeError> {{
{enc_delta}
}}
}}
",
        name = context_name(&m.name),
    );
    if ctx.kind(&m.name) == Kind::Value {
        out.push_str(&value_impl(m, &fields, ident)?);
    }
    Ok(out)
}

/// The context string the game passes to ValidateFieldOrder: `global::` for the root namespace, `.` for nesting.
fn context_name(clr: &str) -> String {
    let dotted = clr.replace('/', ".");
    if clr.split('/').next().is_some_and(|top| !top.contains('.')) {
        format!("global::{dotted}")
    } else {
        dotted
    }
}

fn value_impl(m: &MessageDef, fields: &[Field<'_>], ident: &str) -> Result<String, String> {
    let (is_default, differs) = if UNITY_APPROX.contains(&m.name.as_str()) {
        let ids: Vec<&str> = fields.iter().map(|f| f.id.as_str()).collect();
        let own = ids
            .iter()
            .map(|i| format!("self.{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let diff = ids
            .iter()
            .map(|i| format!("self.{i} - prev.{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        (
            format!("crate::unity_eq(&[{own}])"),
            format!("!crate::unity_eq(&[{diff}])"),
        )
    } else if m.name == "UnityEngine.Ray" {
        if fields
            .iter()
            .map(|f| f.id.as_str())
            .ne(["origin", "direction"])
        {
            return Err("UnityEngine.Ray: expected fields origin, direction".into());
        }
        // Serialize writes a Ray only when both halves are non-default; it has no == of its own.
        let d = "crate::ValueMessage::is_default(&self.origin) || crate::ValueMessage::is_default(&self.direction)";
        (d.to_string(), "self != prev".to_string())
    } else {
        (
            "*self == Self::default()".to_string(),
            "self != prev".to_string(),
        )
    };
    Ok(format!(
        "impl crate::ValueMessage for {ident} {{
fn is_default(&self) -> bool {{ {is_default} }}
fn differs(&self, prev: &Self) -> bool {{ {differs} }}
}}
"
    ))
}

pub fn enumeration(e: &EnumDef, ctx: &Ctx) -> Result<String, String> {
    if e.underlying != "int32" {
        return Err(format!(
            "{}: enum underlying {} (only int32 is mapped)",
            e.name, e.underlying
        ));
    }
    let ident = &ctx.types[&e.name].0.ident;
    let mut consts = String::new();
    for v in &e.values {
        let value = i32::try_from(v.value)
            .map_err(|_| format!("{}.{} out of i32 range", e.name, v.name))?;
        let _ = writeln!(
            consts,
            "pub const {}: Self = Self({value});",
            const_ident(&v.name)
        );
    }
    Ok(format!(
        "/// `{}`: stored raw, since the game accepts any int32 on the wire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub struct {ident}(pub i32);

#[allow(non_upper_case_globals)]
impl {ident} {{
{consts}}}
",
        e.name
    ))
}

pub fn wrapper(w: &WrapperDef, ctx: &Ctx) -> String {
    let ident = &ctx.types[&w.name].0.ident;
    format!(
        "/// `{}`: a uint64 id written as a plain varint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub struct {ident}(pub u64);
",
        w.name
    )
}
