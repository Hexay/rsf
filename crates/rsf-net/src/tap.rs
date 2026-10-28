//! The tap's JSONL record (tools/tap/src/TapWriter.cs), one line per packet:
//! `{"t":<unix s>,"conn":<guid>,"dir":"out"|"in","type":"Entities","len":N,"to":<recipients>,"fake":true?,"conns":[<guid>,…]?,"raw":"<hex>"}`
//! (`conns`: every recipient of a multi-recipient packet, in captures since the botfarm), and
//! `rsf.mark` marker lines (`parse_mark`).
//! Vanilla's tap and rsf-server's `--capture` both write it; capcheck and capdiff read it.
//! Values are strings without escapes, numbers or booleans; that is all the format holds.

use std::fmt::Write as _;

use crate::{MessageType, WIRE_OFFSET};

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub t: f64,
    pub conn: u64,
    /// `"out"` (server → client) or `"in"`.
    pub dir: String,
    pub ty: String,
    pub to: u32,
    /// Addressed to the RustRelay fake spectator.
    pub fake: bool,
    pub raw: Vec<u8>,
    /// Every recipient's guid of a multi-recipient packet (`"conns":[…]`), when the tap wrote
    /// them; empty otherwise (the line is under its first recipient only).
    pub conns: Vec<u64>,
}

/// A `rsf.mark <label>` record (docs/design/BOTFARM.md § Markers).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub t: f64,
    pub label: String,
}

/// A marker line — the tap's `{"t":…,"kind":"mark","label":"<label>"}` (also `{"t":…,"mark":…}`
/// or `type`/`dir` `mark`) — else `None` (packet lines included).
pub fn parse_mark(line: &str) -> Option<Mark> {
    let fields = fields(line).ok()?;
    let get = |k: &str| fields.iter().find(|f| f.0 == k).map(|f| f.1);
    let typed = [get("kind"), get("type"), get("dir")].iter().any(|v| v.is_some_and(|v| v.eq_ignore_ascii_case("mark")));
    let label = get("mark").or_else(|| get("label").filter(|_| typed))?;
    Some(Mark { t: get("t")?.parse().ok()?, label: label.to_owned() })
}

/// The tap's type name: `Message.Type` with `PackedSyncVar` (alias `Last`) named, `id<byte>`
/// past the known range.
pub fn type_name(raw: &[u8]) -> String {
    match raw.first() {
        Some(&b) => match MessageType::from_wire(b) {
            Some(t) => t.name().to_owned(),
            None => format!("id{b}"),
        },
        None => "empty".into(),
    }
}

/// One line without the trailing newline; `None` for transport-level ids (< 140), which the tap
/// skips.
pub fn format_line(t: f64, conn: u64, dir: &str, to: u32, raw: &[u8]) -> Option<String> {
    if raw.first().is_none_or(|&b| b < WIRE_OFFSET) {
        return None;
    }
    let mut s = String::with_capacity(96 + raw.len() * 2);
    _ = write!(
        s,
        "{{\"t\":{t:.6},\"conn\":{conn},\"dir\":\"{dir}\",\"type\":\"{}\",\"len\":{},\"to\":{to},\"raw\":\"",
        type_name(raw),
        raw.len()
    );
    for b in raw {
        _ = write!(s, "{b:02x}");
    }
    s.push_str("\"}");
    Some(s)
}

/// The object's `(key, value)` pairs; a string value without its quotes, an array (`[…]`, no
/// nesting) with its brackets.
fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or("not an object")?;
    let mut out = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        let (key, after) = quoted(rest)?;
        let after = after.strip_prefix(':').ok_or("missing ':'")?;
        let (value, after) = if after.starts_with('"') {
            quoted(after)?
        } else {
            let stop = if after.starts_with('[') { after.find(']').map(|i| i + 1) } else { after.find(',') };
            let end = stop.unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        out.push((key, value));
        rest = after.strip_prefix(',').unwrap_or(after);
    }
    Ok(out)
}

pub fn parse(line: &str) -> Result<Record, String> {
    let mut r = Record {
        t: 0.0,
        conn: 0,
        dir: String::new(),
        ty: String::new(),
        to: 0,
        fake: false,
        raw: Vec::new(),
        conns: Vec::new(),
    };
    let (mut conn, mut raw) = (false, false);
    for (key, value) in fields(line)? {
        let num = |e: std::num::ParseIntError| format!("{key}: {e}");
        match key {
            "t" => r.t = value.parse().map_err(|e| format!("t: {e}"))?,
            "conn" => {
                r.conn = value.parse().map_err(num)?;
                conn = true;
            }
            "dir" => r.dir = value.to_owned(),
            "type" => r.ty = value.to_owned(),
            "to" => r.to = value.parse().map_err(num)?,
            "fake" => r.fake = value == "true",
            "raw" => {
                r.raw = unhex(value)?;
                raw = true;
            }
            "conns" => {
                let list = value.trim_start_matches('[').trim_end_matches(']');
                r.conns = list
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.parse().map_err(num))
                    .collect::<Result<_, _>>()?;
            }
            _ => {}
        }
    }
    if !conn || !raw || r.dir.is_empty() || r.ty.is_empty() {
        return Err("missing conn, dir, type or raw".into());
    }
    Ok(r)
}

fn quoted(s: &str) -> Result<(&str, &str), String> {
    let s = s.strip_prefix('"').ok_or("expected '\"'")?;
    let end = s.find('"').ok_or("unterminated string")?;
    Ok((&s[..end], &s[end + 1..]))
}

fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("odd hex length".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| format!("hex: {e}")))
        .collect()
}
