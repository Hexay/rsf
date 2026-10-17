//! Container framing for the oracle corpora: `.sav` (SaveRestore) and client `.dem` (Rust.Demo).

#![allow(dead_code)]

use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity;
use rsf_proto::{Limits, Reader};

pub struct Cursor<'a> {
    pub d: &'a [u8],
    pub i: usize,
}

impl<'a> Cursor<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .i
            .checked_add(n)
            .filter(|&e| e <= self.d.len())
            .ok_or_else(|| format!("short read of {n} at {}", self.i))?;
        let s = &self.d[self.i..end];
        self.i = end;
        Ok(s)
    }

    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| "u32")?,
        ))
    }

    pub fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| "i64")?,
        ))
    }

    /// BinaryWriter's 7-bit-length-prefixed string.
    pub fn dotnet_string(&mut self) -> Result<&'a [u8], String> {
        let (mut len, mut shift) = (0usize, 0);
        loop {
            let b = self.take(1)?[0];
            len |= usize::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return self.take(len);
            }
            shift += 7;
        }
    }

    pub fn peek(&self) -> Option<u8> {
        self.d.get(self.i).copied()
    }
}

/// `SaveRestore.Load`: "SAVR", optional 'J' + JSON extra data, optional 'D' + i32 epoch, u32 protocol,
/// then `[u32 len][ProtoBuf.Entity]` to the end.
pub fn sav_entities(d: &[u8]) -> Result<(u32, Vec<&[u8]>), String> {
    let mut c = Cursor { d, i: 0 };
    if c.take(4)? != b"SAVR" {
        return Err("not a SAVR file".into());
    }
    if c.peek() == Some(b'J') {
        c.take(1)?;
        c.dotnet_string()?;
    }
    if c.peek() == Some(b'D') {
        c.take(5)?;
    }
    let protocol = c.u32()?;
    let mut out = Vec::new();
    while c.i < d.len() {
        let n = c.u32()? as usize;
        out.push(c.take(n)?);
    }
    Ok((protocol, out))
}

/// Every Entities (140 + 5) payload in a demo, minus the packet id and the leading u32.
pub fn demo_entities(d: &[u8]) -> Result<Vec<&[u8]>, String> {
    let mut c = Cursor { d, i: 0 };
    if c.dotnet_string()? != b"RUST DEMO FORMAT" {
        return Err("bad demo ident".into());
    }
    let hdr = c.u32()? as usize;
    c.take(hdr + 1)?;
    let mut out = Vec::new();
    while c.d.len() - c.i >= 4 {
        let size = c.u32()? as i32;
        if size == -1 {
            break;
        }
        let size = usize::try_from(size).map_err(|_| format!("negative packet size at {}", c.i))?;
        c.i64()?;
        let payload = c.take(size)?;
        c.take(2)?;
        if payload.len() > 5 && payload[0] == 145 {
            out.push(&payload[5..]);
        }
    }
    Ok(out)
}

pub struct Decoded {
    pub entity: Entity,
    pub unknown_fields: u32,
}

/// Decode one entity the way its container is read: saves by exact length, packets as a stream tail.
pub fn decode(
    bytes: &[u8],
    exact: bool,
    limits: Limits,
) -> Result<Decoded, rsf_proto::DecodeError> {
    let mut r = Reader::new(bytes, limits);
    let mut entity = Entity::default();
    if exact {
        rsf_proto::merge_len(&mut entity, &mut r, bytes.len(), false)?;
    } else {
        rsf_proto::merge_stream(&mut entity, &mut r, false)?;
    }
    Ok(Decoded {
        entity,
        unknown_fields: r.unknown_fields,
    })
}

/// Top-level field numbers of a message, in wire order (stops at the first malformed key).
pub fn top_fields(bytes: &[u8]) -> Vec<u32> {
    let mut r = Reader::new(bytes, Limits::NONE);
    let mut out = Vec::new();
    while let Some(first) = r.read_byte() {
        match r.read_key(first) {
            Ok(k) if r.skip(k).is_ok() => out.push(k.field),
            _ => break,
        }
    }
    out
}

/// The top-level fields of `bytes` that fail to decode on their own, as (field number, error).
pub fn failing_fields(bytes: &[u8], exact: bool) -> Vec<(u32, rsf_proto::DecodeError)> {
    let mut r = Reader::new(bytes, Limits::NONE);
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(first) = r.read_byte() {
        let Ok(k) = r.read_key(first) else { break };
        if r.skip(k).is_err() {
            break;
        }
        if let Err(e) = decode(&bytes[start..r.position()], exact, Limits::NONE) {
            out.push((k.field, e));
        }
        start = r.position();
    }
    out
}

pub fn first_diff(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

pub fn hex_around(b: &[u8], at: usize) -> String {
    let lo = at.saturating_sub(12);
    let hi = (at + 12).min(b.len());
    b[lo..hi]
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn round_trip(e: &Entity) -> Result<Vec<u8>, rsf_proto::EncodeError> {
    e.to_bytes()
}
