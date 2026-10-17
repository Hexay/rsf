//! `merge_field`, `encode` and `encode_delta` bodies: one arm or block per field, in field order.

use std::fmt::Write as _;

use crate::fields::{Cat, Field};

/// The body of `merge_field`, and whether it reads `delta`.
pub fn merge_field(fields: &[Field<'_>]) -> (String, bool) {
    let mut uses_delta = false;
    let mut first = String::new();
    let mut keyed = String::new();
    let (mut skip_single, mut skip_repeated) = (Vec::new(), Vec::new());
    for f in fields {
        let (body, d) = read_body(f);
        uses_delta |= d;
        let (no, rep) = (f.def.no, f.def.repeated);
        if no < 16 {
            let _ = writeln!(
                first,
                "{} => {{ r.order(last, {no}, {rep}, Self::NAME)?; {body} }}",
                f.def.tag()[0]
            );
            if rep {
                skip_repeated.push(no)
            } else {
                skip_single.push(no)
            }
        } else {
            let _ = writeln!(
                keyed,
                "{no} => {{ r.order(last, {no}, {rep}, Self::NAME)?; if key.wire == {} {{ {body} }} else {{ r.wire_mismatch(); }} }}",
                f.def.wire
            );
        }
    }
    for (nos, rep) in [(skip_single, false), (skip_repeated, true)] {
        if !nos.is_empty() {
            let pat = ranges(&nos);
            let _ = writeln!(
                keyed,
                "{pat} => r.skip_known(last, key, {rep}, Self::NAME)?,"
            );
        }
    }
    let key_match = if keyed.is_empty() {
        "let key = r.read_key(first)?; r.skip_unknown(last, key, Self::NAME)?;".to_string()
    } else {
        format!(
            "let key = r.read_key(first)?; match key.field {{ {keyed} _ => r.skip_unknown(last, key, Self::NAME)?, }}"
        )
    };
    let body = if first.is_empty() {
        key_match
    } else {
        format!("match first {{ {first} _ => {{ {key_match} }} }}")
    };
    (body + "\nOk(())", uses_delta)
}

/// `1 | 2 | 3 | 5` → `1..=3 | 5` (ascending input).
fn ranges(nos: &[u32]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < nos.len() {
        let mut j = i;
        while j + 1 < nos.len() && nos[j + 1] == nos[j] + 1 {
            j += 1;
        }
        parts.push(if j > i {
            format!("{}..={}", nos[i], nos[j])
        } else {
            nos[i].to_string()
        });
        i = j + 1;
    }
    parts.join(" | ")
}

fn read_body(f: &Field<'_>) -> (String, bool) {
    let id = &f.id;
    match (f.cat, f.def.repeated) {
        (Cat::Class, false) => (
            format!("crate::merge_boxed(&mut self.{id}, r, delta)?;"),
            true,
        ),
        (Cat::Value, false) => (
            format!("crate::merge_delimited(&mut self.{id}, r, delta)?;"),
            true,
        ),
        (Cat::Class, true) => (
            format!("r.consume_repeated()?; self.{id}.push(crate::read_delimited(r, false)?);"),
            false,
        ),
        (Cat::Value, true) => (
            format!("r.consume_repeated()?; self.{id}.push(crate::read_delimited(r, delta)?);"),
            true,
        ),
        (Cat::Str | Cat::Bytes, false) => (format!("self.{id} = Some({});", f.read_expr()), false),
        (_, false) => (format!("self.{id} = {};", f.read_expr()), false),
        (_, true) => (
            format!("r.consume_repeated()?; self.{id}.push({});", f.read_expr()),
            false,
        ),
    }
}

/// The body of `encode` (`delta == false`) or `encode_delta`, and whether it reads `prev`.
pub fn encode(fields: &[Field<'_>], delta: bool) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut uses_prev = false;
    // Gotcha: a few C# serializers write in declaration order, not by field number (`emit`).
    let mut ordered: Vec<&Field<'_>> = fields.iter().collect();
    ordered.sort_by_key(|f| f.def.emit.unwrap_or(f.def.no));
    for f in ordered {
        let mode = if delta {
            f.def.delta.as_str()
        } else {
            f.def.ser.as_str()
        };
        let (block, p) =
            encode_field(f, mode, delta).map_err(|e| format!("{}: {e}", f.def.name))?;
        uses_prev |= p;
        out.push_str(&block);
        out.push('\n');
    }
    out.push_str("Ok(())");
    Ok((out, uses_prev))
}

fn encode_field(f: &Field<'_>, mode: &str, delta: bool) -> Result<(String, bool), String> {
    let (id, tag, name) = (&f.id, f.tag(), &f.def.name);
    let nested = matches!(f.cat, Cat::Class | Cat::Value);
    let null = if f.def.required {
        "RequiredMissing"
    } else {
        "NullField"
    };
    let missing_prev =
        format!("prev.{id}.as_deref().ok_or(crate::EncodeError::DeltaPreviousMissing({name:?}))?");
    let put = |v: &str, p: Option<&str>| -> Result<String, String> {
        Ok(match (nested, p) {
            (false, _) => format!("w.tag({tag}); {}", f.write_stmt(v)),
            (true, None) => format!(
                "crate::encode_nested(w, {tag}, {}, {v}, {name:?})?;",
                f.reserve()?
            ),
            (true, Some(p)) => format!(
                "crate::encode_nested_delta(w, {tag}, {}, {v}, {p}, {name:?})?;",
                f.reserve()?
            ),
        })
    };
    if f.def.repeated {
        if mode != "each" {
            return Err(format!("repeated field with mode {mode}"));
        }
        let prev = match (nested && delta, f.def.delta_prev.as_deref()) {
            (false, _) => None,
            (true, Some("self")) => Some("v"),
            (true, other) => return Err(format!("repeated delta against {other:?}")),
        };
        let elem = if matches!(f.cat, Cat::Str | Cat::Bytes) || nested {
            "v"
        } else {
            "&v"
        };
        return Ok((
            format!("for {elem} in &self.{id} {{ {} }}", put("v", prev)?),
            false,
        ));
    }
    let prev_field = delta && nested && f.def.delta_prev.as_deref() == Some("field");
    if delta && nested && !prev_field {
        return Err(format!("nested delta against {:?}", f.def.delta_prev));
    }
    Ok(match (f.cat, mode) {
        (Cat::Str | Cat::Bytes, "always") => (
            format!(
                "let v = self.{id}.as_ref().ok_or(crate::EncodeError::{null}({name:?}))?; {}",
                put("v", None)?
            ),
            false,
        ),
        (Cat::Str | Cat::Bytes, "nonDefault") => (
            format!("if let Some(v) = &self.{id} {{ {} }}", put("v", None)?),
            false,
        ),
        (Cat::Str | Cat::Bytes, "changed") if delta => (
            format!(
                "if let Some(v) = &self.{id} && prev.{id}.as_ref() != Some(v) {{ {} }}",
                put("v", None)?
            ),
            true,
        ),
        (Cat::Class, "always") => {
            let get = format!(
                "let v = self.{id}.as_deref().ok_or(crate::EncodeError::{null}({name:?}))?;"
            );
            match delta {
                false => (format!("{get} {}", put("v", None)?), false),
                true => (
                    format!("{get} let p = {missing_prev}; {}", put("v", Some("p"))?),
                    true,
                ),
            }
        }
        (Cat::Class, "nonDefault") => match delta {
            false => (
                format!(
                    "if let Some(v) = self.{id}.as_deref() {{ {} }}",
                    put("v", None)?
                ),
                false,
            ),
            true => (
                format!(
                    "if let Some(v) = self.{id}.as_deref() {{ let p = {missing_prev}; {} }}",
                    put("v", Some("p"))?
                ),
                true,
            ),
        },
        (Cat::Value, m @ ("always" | "nonDefault" | "changed")) => {
            let v = format!("&self.{id}");
            let p = format!("&prev.{id}");
            let body = put(&v, delta.then_some(p.as_str()))?;
            let cond = match m {
                "always" => None,
                "nonDefault" => Some(f.non_default()),
                _ if delta => Some(format!(
                    "crate::ValueMessage::differs(&self.{id}, &prev.{id})"
                )),
                _ => return Err("changed outside a delta".into()),
            };
            (
                cond.map_or(body.clone(), |c| format!("if {c} {{ {body} }}")),
                delta,
            )
        }
        (Cat::Scalar | Cat::Enum | Cat::Wrapper, "always") => {
            (put(&format!("self.{id}"), None)?, false)
        }
        (Cat::Scalar | Cat::Enum | Cat::Wrapper, "nonDefault") => (
            format!(
                "if {} {{ {} }}",
                f.non_default(),
                put(&format!("self.{id}"), None)?
            ),
            false,
        ),
        (Cat::Scalar | Cat::Enum | Cat::Wrapper, "changed") if delta => (
            format!(
                "if self.{id} != prev.{id} {{ {} }}",
                put(&format!("self.{id}"), None)?
            ),
            true,
        ),
        (_, m) => return Err(format!("no encoding for mode {m}")),
    })
}

/// `begin_merge`'s reset list: fields a non-delta decode resets before reading.
pub fn resets(fields: &[Field<'_>]) -> String {
    fields
        .iter()
        .filter(|f| f.def.default.is_some())
        .map(|f| format!("self.{} = {};", f.id, f.default_expr()))
        .collect::<Vec<_>>()
        .join(" ")
}
