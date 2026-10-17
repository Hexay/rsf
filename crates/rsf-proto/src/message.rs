//! The message trait the generated code implements, and the decode loops shared by every message.

use crate::{DecodeError, EncodeError, Limits, Reader, Writer};

pub trait Message: Default {
    /// The `ValidateFieldOrder` / budget context string, e.g. `ProtoBuf.Entity`.
    const NAME: &'static str;

    /// `if (!isDelta) { … }` preamble: reset the fields the game resets (proto2 defaults, external value types).
    fn begin_merge(&mut self, _delta: bool) {}

    /// One loop iteration of the generated `Deserialize`, after the first key byte was read and costed.
    fn merge_field(
        &mut self,
        r: &mut Reader<'_>,
        first: u8,
        last: &mut u32,
        delta: bool,
    ) -> Result<(), DecodeError>;

    /// `Serialize`.
    fn encode(&self, w: &mut Writer) -> Result<(), EncodeError>;

    /// `SerializeDelta(this, previous)`.
    fn encode_delta(&self, w: &mut Writer, prev: &Self) -> Result<(), EncodeError>;

    /// `Deserialize(stream)` over a whole packet tail: stops at the end or at a 0x00 key byte.
    fn decode(bytes: &[u8], limits: Limits) -> Result<Self, DecodeError> {
        let mut v = Self::default();
        merge_stream(&mut v, &mut Reader::new(bytes, limits), false)?;
        Ok(v)
    }

    /// `DeserializeLength(stream, bytes.len())`, as save files read entities: no 0x00 terminator.
    fn decode_exact(bytes: &[u8], limits: Limits) -> Result<Self, DecodeError> {
        let mut v = Self::default();
        merge_len(&mut v, &mut Reader::new(bytes, limits), bytes.len(), false)?;
        Ok(v)
    }

    /// `NetRead.ProtoDelta`: merge a delta-encoded packet tail into this (already-copied) baseline.
    fn merge_delta(&mut self, bytes: &[u8], limits: Limits) -> Result<(), DecodeError> {
        merge_stream(self, &mut Reader::new(bytes, limits), true)
    }

    fn to_bytes(&self) -> Result<Vec<u8>, EncodeError> {
        let mut w = Writer::new();
        self.encode(&mut w)?;
        Ok(w.into_bytes())
    }

    fn to_bytes_delta(&self, prev: &Self) -> Result<Vec<u8>, EncodeError> {
        let mut w = Writer::new();
        self.encode_delta(&mut w, prev)?;
        Ok(w.into_bytes())
    }
}

/// Presence and change tests for value-type messages (Unity vectors, Half3, Uuid …), which are
/// fields, not `Option`s. Unity's `==` is approximate; see [`unity_eq`].
pub trait ValueMessage: Message {
    /// `x != default(T)` is false: Serialize skips the field.
    fn is_default(&self) -> bool;
    /// `x != previous.x`: SerializeDelta writes the field.
    fn differs(&self, prev: &Self) -> bool;
}

/// UnityEngine `Vector2/3/4 ==` and `Color ==`: squared distance below kEpsilon² (1e-5²), in f32.
pub fn unity_eq(diffs: &[f32]) -> bool {
    const EPS_SQ: f32 = 9.999_999_4e-11;
    diffs.iter().fold(0.0f32, |acc, d| acc + d * d) < EPS_SQ
}

pub fn merge_stream<T: Message>(
    m: &mut T,
    r: &mut Reader<'_>,
    delta: bool,
) -> Result<(), DecodeError> {
    m.begin_merge(delta);
    let mut last = 0;
    while let Some(first) = r.read_byte() {
        if first == 0 {
            break;
        }
        r.consume_field_op(T::NAME)?;
        m.merge_field(r, first, &mut last, delta)?;
    }
    Ok(())
}

/// `DeserializeLength`; nested messages use the same loop behind a u32 length (`DeserializeLengthDelimited`).
pub fn merge_len<T: Message>(
    m: &mut T,
    r: &mut Reader<'_>,
    len: usize,
    delta: bool,
) -> Result<(), DecodeError> {
    m.begin_merge(delta);
    // The length is not checked against the buffer up front; overrunning it fails at the next read.
    let end = r.position() + len;
    let mut last = 0;
    loop {
        if r.position() >= end {
            return if r.position() == end {
                Ok(())
            } else {
                Err(DecodeError::ReadPastLimit)
            };
        }
        let first = r.read_byte().ok_or(DecodeError::EndOfStream)?;
        r.consume_field_op(T::NAME)?;
        m.merge_field(r, first, &mut last, delta)?;
    }
}

pub fn merge_delimited<T: Message>(
    m: &mut T,
    r: &mut Reader<'_>,
    delta: bool,
) -> Result<(), DecodeError> {
    let len = r.read_u32()? as usize;
    merge_len(m, r, len, delta)
}

pub fn read_delimited<T: Message>(r: &mut Reader<'_>, delta: bool) -> Result<T, DecodeError> {
    let mut v = T::default();
    merge_delimited(&mut v, r, delta)?;
    Ok(v)
}

/// A class-typed sub-message: a null slot gets a fresh non-delta decode, a set one is merged into.
pub fn merge_boxed<T: Message>(
    slot: &mut Option<Box<T>>,
    r: &mut Reader<'_>,
    delta: bool,
) -> Result<(), DecodeError> {
    match slot {
        Some(v) => merge_delimited(&mut **v, r, delta),
        None => {
            *slot = Some(Box::new(read_delimited(r, false)?));
            Ok(())
        }
    }
}

/// Write a nested message's tag, reserved prefix and body.
pub fn encode_nested<T: Message>(
    w: &mut Writer,
    tag: &[u8],
    width: usize,
    v: &T,
    field: &'static str,
) -> Result<(), EncodeError> {
    w.tag(tag);
    let r = w.begin(width);
    v.encode(w)?;
    w.end(r, field)
}

pub fn encode_nested_delta<T: Message>(
    w: &mut Writer,
    tag: &[u8],
    width: usize,
    v: &T,
    prev: &T,
    field: &'static str,
) -> Result<(), EncodeError> {
    w.tag(tag);
    let r = w.begin(width);
    v.encode_delta(w, prev)?;
    w.end(r, field)
}
