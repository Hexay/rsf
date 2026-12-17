//! The tap's JSONL record (tools/tap/src/TapWriter.cs), one line per packet:
//! `{"t":<unix s>,"conn":<guid>,"dir":"out"|"in","type":"Entities","len":N,"to":<recipients>,"fake":true?,"conns":[<guid>,…]?,"raw":"<hex>"}`
//! (`conns`: every recipient of a multi-recipient packet, in captures since the botfarm; a client
//! packet's `"f":<Time.frameCount>,"tt":<Time.time bits>` since fix-frames, see [`Frame`]; a server
//! send's `"sf","stt"`, the same of the frame that queued it, since fix-tapframes: [`SendFrame`]).
//! Vanilla's tap and rsf-server's `--capture` both write it; capcheck and capdiff read it.
//! Values are strings without escapes, numbers, booleans or flat number arrays; that is all the
//! format holds.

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
    /// Every recipient's guid of a multi-recipient packet, when the tap wrote them; empty
    /// otherwise (the line is under its first recipient only).
    pub conns: Vec<u64>,
    /// A client packet's vanilla server frame (`f`, in captures since fix-frames).
    pub frame: Option<Frame>,
    /// A server send's vanilla frame (`sf`/`stt`, in captures since fix-tapframes).
    pub send: Option<SendFrame>,
}

/// The server frame whose `NetWrite.Send`/`SendImmediate` queued a send, on the main thread. The
/// line's `t` is later: the write thread's `ProcessWrite`, up to a frame or more after.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SendFrame {
    /// `Time.frameCount`.
    pub count: u32,
    /// That frame's `Time.time`.
    pub time: f32,
}

/// The server frame whose `Net.sv.Cycle` handled a client packet. Vanilla drains every queued
/// message at the start of a frame and handles them all at that frame's `Time.time`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// `Time.frameCount`.
    pub count: u32,
    /// The first client packet's `t` of the frame (`group_frames`); the packet's own `t` as
    /// parsed.
    pub start: f64,
    /// The frame's `Time.time` (`tt`).
    pub time: f32,
}

impl Frame {
    /// Inferred from clock records (tools/replay `frames.rs`, which counts it by its `Time.time`
    /// bits), not stamped by the tap: a frame count never reaches a `Time.time`'s bits.
    pub fn derived(&self) -> bool {
        self.count == self.time.to_bits()
    }
}

/// Sets each client packet's `Frame::start` to its frame's first client packet's `t`: a frame's
/// packets are consecutive among the client packets (a frame count repeating later, after a
/// restart, is another frame). A monotonic rewrite of `t` keeps it if applied to `start` too.
pub fn group_frames(recs: &mut [Record]) {
    let mut cur: Option<Frame> = None;
    for r in recs.iter_mut().filter(|r| r.dir == "in") {
        let Some(f) = &mut r.frame else {
            cur = None;
            continue;
        };
        match cur {
            Some(c) if c.count == f.count => f.start = c.start,
            _ => {
                f.start = r.t;
                cur = Some(*f);
            }
        }
    }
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
    let mut s = String::new();
    write_line(&mut s, t, conn, dir, to, raw).then_some(s)
}

/// [`format_line`] into `s` (cleared first, its capacity reused); `false` where that gives `None`.
pub fn write_line(s: &mut String, t: f64, conn: u64, dir: &str, to: u32, raw: &[u8]) -> bool {
    s.clear();
    let Some(&first) = raw.first().filter(|&&b| b >= WIRE_OFFSET) else {
        return false;
    };
    s.reserve(96 + raw.len() * 2);
    _ = write!(s, "{{\"t\":{t:.6},\"conn\":{conn},\"dir\":\"{dir}\",\"type\":\"");
    match MessageType::from_wire(first) {
        Some(ty) => s.push_str(ty.name()),
        None => _ = write!(s, "id{first}"),
    }
    _ = write!(s, "\",\"len\":{},\"to\":{to},\"raw\":\"", raw.len());
    push_hex(s, raw);
    s.push_str("\"}");
    true
}

fn push_hex(s: &mut String, raw: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut buf = [[0u8; 2]; 256];
    for chunk in raw.chunks(buf.len()) {
        for (pair, &b) in buf.iter_mut().zip(chunk) {
            *pair = [HEX[usize::from(b >> 4)], HEX[usize::from(b & 15)]];
        }
        s.push_str(std::str::from_utf8(buf[..chunk.len()].as_flattened()).unwrap_or_default());
    }
}

/// One line of the tap stream. Packet lines have no `kind`; other records do:
/// `{"t":<unix s>,"kind":"mark","label":"<text>","uid":<n>}` from the vanilla mod's `rsf.mark`
/// (docs/design/BOTFARM.md; `uid` = `Net.sv.GetLastUIDGiven()`, absent in older captures).
/// `{"t","kind":"spawn","id","prefab","load"[,"pop"]}` per BaseNetworkable.Spawn (tools/tap SpawnTap.cs;
/// `load` = a save record; `pop` = Spawnable.Population's FilenameStringId, captures after 2026-11-24).
/// Readers skip kinds they don't know (`Other`).
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Packet(Record),
    Mark { t: f64, label: String, uid: Option<u64> },
    Spawn { t: f64, uid: u64, prefab: u32, load: bool, pop: Option<u32> },
    Other,
}

pub fn parse_line(line: &str) -> Result<Line, String> {
    let fields = fields(line)?;
    let get = |k: &str| fields.iter().find(|f| f.0 == k).map(|f| f.1);
    match get("kind") {
        None => record(&fields).map(Line::Packet),
        Some("mark") => Ok(Line::Mark {
            t: get("t")
                .ok_or("mark without t")?
                .parse()
                .map_err(|e| format!("t: {e}"))?,
            label: get("label").unwrap_or_default().to_owned(),
            uid: get("uid").and_then(|u| u.parse().ok()),
        }),
        Some("spawn") => Ok(Line::Spawn {
            t: get("t").ok_or("spawn without t")?.parse().map_err(|e| format!("t: {e}"))?,
            uid: get("id").ok_or("spawn without id")?.parse().map_err(|e| format!("id: {e}"))?,
            prefab: get("prefab").and_then(|p| p.parse().ok()).unwrap_or(0),
            load: get("load") == Some("1"),
            pop: get("pop").and_then(|p| p.parse().ok()),
        }),
        Some(_) => Ok(Line::Other),
    }
}

/// A packet line; any other record is an error (see `parse_line`).
pub fn parse(line: &str) -> Result<Record, String> {
    record(&fields(line)?)
}

/// The object's `key: value` pairs, values unquoted; an array (`[…]`, no nesting) keeps its
/// brackets.
fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or("not an object")?;
    let mut out = Vec::with_capacity(8);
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

fn record(fields: &[(&str, &str)]) -> Result<Record, String> {
    let mut r = Record {
        t: 0.0,
        conn: 0,
        dir: String::new(),
        ty: String::new(),
        to: 0,
        fake: false,
        raw: Vec::new(),
        conns: Vec::new(),
        frame: None,
        send: None,
    };
    let (mut conn, mut raw, mut tt, mut stt) = (false, false, None, None);
    for &(key, value) in fields {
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
                r.conns = value
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.parse().map_err(num))
                    .collect::<Result<_, _>>()?;
            }
            "f" => r.frame = Some(Frame { count: value.parse().map_err(num)?, start: 0.0, time: 0.0 }),
            "tt" => tt = Some(f32::from_bits(value.parse().map_err(num)?)),
            "sf" => r.send = Some(SendFrame { count: value.parse().map_err(num)?, time: 0.0 }),
            "stt" => stt = Some(f32::from_bits(value.parse().map_err(num)?)),
            _ => {}
        }
    }
    if let Some(s) = &mut r.send {
        s.time = stt.unwrap_or_default();
    }
    if let Some(f) = &mut r.frame {
        f.start = r.t;
        f.time = tt.unwrap_or_default();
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_frames_client_packets_share_its_first_packets_time() {
        let line = |t: f64, dir: &str, f: Option<u32>| {
            let f = f.map_or(String::new(), |f| format!(",\"f\":{f},\"tt\":1"));
            parse(&format!("{{\"t\":{t},\"conn\":1,\"dir\":\"{dir}\",\"type\":\"Tick\",\"len\":1{f},\"raw\":\"8c\"}}")).unwrap()
        };
        let mut recs = vec![
            line(1.0, "in", Some(7)),
            line(1.5, "out", None),
            line(2.0, "in", Some(7)),
            line(3.0, "in", Some(8)),
            line(4.0, "in", None),
            line(5.0, "in", Some(7)),
        ];
        group_frames(&mut recs);
        let starts: Vec<Option<f64>> = recs.iter().map(|r| r.frame.map(|f| f.start)).collect();
        assert_eq!(starts, [Some(1.0), None, Some(1.0), Some(3.0), None, Some(5.0)]);
    }

    #[test]
    fn a_server_sends_frame_is_its_own_not_a_client_frame() {
        let r = parse(r#"{"t":2,"conn":1,"dir":"out","type":"Entities","len":1,"to":1,"sf":42,"stt":1065353216,"raw":"8c"}"#).unwrap();
        assert_eq!((r.frame, r.send), (None, Some(SendFrame { count: 42, time: 1.0 })));
        let old = parse(r#"{"t":2,"conn":1,"dir":"out","type":"Entities","len":1,"to":1,"raw":"8c"}"#).unwrap();
        assert_eq!(old.send, None);
    }
}
