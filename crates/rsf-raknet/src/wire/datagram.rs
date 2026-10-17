//! Datagram headers, frames and ACK/NACK range lists; layout switches in [`Format`].

use bytes::{BufMut, Bytes, BytesMut};

use super::{Format, Reader, Result, U24_MASK, WireError, WriteExt};

pub const FLAG_VALID: u8 = 0x80;
pub const FLAG_ACK: u8 = 0x40;
pub const FLAG_NACK: u8 = 0x20;
/// On an ACK, the NACK bit's position means "B and AS follow" (RakNet's `DatagramHeaderFormat`).
pub const FLAG_ACK_HAS_B_AND_AS: u8 = 0x20;
pub const FLAG_NEEDS_B_AND_AS: u8 = 0x04;

const FLAG_SPLIT: u8 = 0x10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Reliability {
    Unreliable = 0,
    UnreliableSequenced = 1,
    Reliable = 2,
    ReliableOrdered = 3,
    ReliableSequenced = 4,
    UnreliableWithAck = 5,
    ReliableWithAck = 6,
    ReliableOrderedWithAck = 7,
}

impl Reliability {
    pub(crate) fn from_bits(v: u8) -> Self {
        match v & 7 {
            0 => Self::Unreliable,
            1 => Self::UnreliableSequenced,
            2 => Self::Reliable,
            3 => Self::ReliableOrdered,
            4 => Self::ReliableSequenced,
            5 => Self::UnreliableWithAck,
            6 => Self::ReliableWithAck,
            _ => Self::ReliableOrderedWithAck,
        }
    }

    pub fn is_reliable(self) -> bool {
        matches!(
            self,
            Self::Reliable
                | Self::ReliableOrdered
                | Self::ReliableSequenced
                | Self::ReliableWithAck
                | Self::ReliableOrderedWithAck
        )
    }

    pub fn is_sequenced(self) -> bool {
        matches!(self, Self::UnreliableSequenced | Self::ReliableSequenced)
    }

    pub fn is_ordered(self) -> bool {
        matches!(self, Self::ReliableOrdered | Self::ReliableOrderedWithAck)
    }

    fn has_order_info(self) -> bool {
        self.is_sequenced() || self.is_ordered()
    }

    /// Split messages must be reliable so every fragment eventually arrives.
    pub fn for_split(self) -> Self {
        match self {
            Self::Unreliable | Self::UnreliableWithAck => Self::Reliable,
            Self::UnreliableSequenced => Self::ReliableSequenced,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    pub count: u32,
    pub id: u16,
    pub index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub reliability: Reliability,
    pub reliable_index: u32,
    pub sequence_index: u32,
    pub order_index: u32,
    pub order_channel: u8,
    pub split: Option<Split>,
    pub body: Bytes,
}

pub const MAX_FRAME_HEADER_LEN: usize = 1 + 2 + 3 + 3 + 4 + 10;

impl Frame {
    pub fn header_len(&self) -> usize {
        let r = self.reliability;
        3 + if r.is_reliable() { 3 } else { 0 }
            + if r.is_sequenced() { 3 } else { 0 }
            + if r.has_order_info() { 4 } else { 0 }
            + if self.split.is_some() { 10 } else { 0 }
    }

    pub fn encoded_len(&self) -> usize {
        self.header_len() + self.body.len()
    }

    pub fn encode(&self, out: &mut BytesMut, f: Format) {
        let r = self.reliability;
        out.put_u8((r as u8) << 5 | if self.split.is_some() { FLAG_SPLIT } else { 0 });
        out.put_u16_in(f.byte_order, (self.body.len() * 8) as u16);
        if r.is_reliable() {
            out.put_u24_le(self.reliable_index);
        }
        if r.is_sequenced() {
            out.put_u24_le(self.sequence_index);
        }
        if r.has_order_info() {
            out.put_u24_le(self.order_index);
            out.put_u8(self.order_channel);
        }
        if let Some(s) = self.split {
            out.put_u32_in(f.byte_order, s.count);
            out.put_u16_in(f.byte_order, s.id);
            out.put_u32_in(f.byte_order, s.index);
        }
        out.put_slice(&self.body);
    }

    /// `src` must be the buffer `r` reads from; the body is sliced from it without copying.
    pub fn decode(r: &mut Reader, src: &Bytes) -> Result<Self> {
        let flags = r.u8()?;
        let reliability = Reliability::from_bits(flags >> 5);
        let len = usize::from(r.u16()?).div_ceil(8);
        let reliable_index = if reliability.is_reliable() {
            r.u24_le()?
        } else {
            0
        };
        let sequence_index = if reliability.is_sequenced() {
            r.u24_le()?
        } else {
            0
        };
        let (order_index, order_channel) = if reliability.has_order_info() {
            (r.u24_le()?, r.u8()?)
        } else {
            (0, 0)
        };
        let split = if flags & FLAG_SPLIT != 0 {
            Some(Split {
                count: r.u32()?,
                id: r.u16()?,
                index: r.u32()?,
            })
        } else {
            None
        };
        if len == 0 {
            return Err(WireError::Malformed("empty frame"));
        }
        let start = r.pos();
        r.take(len)?;
        let body = src.slice(start..start + len);
        Ok(Self {
            reliability,
            reliable_index,
            sequence_index,
            order_index,
            order_channel,
            split,
            body,
        })
    }
}

/// `time` is our send clock (µs, wrapping); written only when the format carries timestamps.
pub fn put_datagram_header(out: &mut BytesMut, f: Format, seq: u32, time: u32) {
    out.put_u8(FLAG_VALID | FLAG_NEEDS_B_AND_AS);
    if f.datagram_timestamps {
        out.put_u32_in(f.byte_order, time);
    }
    out.put_u24_le(seq);
}

/// Reads a data datagram's header: `(send time if any, sequence number)`.
pub fn read_datagram_header(r: &mut Reader, f: Format) -> Result<(Option<u32>, u32)> {
    r.u8()?;
    let time = if f.datagram_timestamps {
        Some(r.u32()?)
    } else {
        None
    };
    Ok((time, r.u24_le()?))
}

/// Encodes sorted 24-bit sequence numbers as ACK/NACK range records, writing at most
/// `max_len` bytes. `echo` is the send time an ACK reflects (see [`Format::datagram_timestamps`]).
/// Returns how many sequence numbers were consumed.
pub fn encode_acks(
    out: &mut BytesMut,
    f: Format,
    flag: u8,
    echo: u32,
    seqs: &[u32],
    max_len: usize,
) -> usize {
    out.put_u8(FLAG_VALID | flag);
    if flag == FLAG_ACK && f.datagram_timestamps {
        out.put_u32_in(f.byte_order, echo);
    }
    let count_pos = out.len();
    out.put_u16(0);
    let (mut records, mut used) = (0u16, 0);
    while used < seqs.len() {
        let start = seqs[used];
        let mut end_idx = used;
        while end_idx + 1 < seqs.len() && seqs[end_idx + 1] == (seqs[end_idx] + 1) & U24_MASK {
            end_idx += 1;
        }
        let single = end_idx == used;
        let record_len = if single { 4 } else { 7 };
        if out.len() + record_len > max_len || records == u16::MAX {
            break;
        }
        out.put_u8(u8::from(single));
        out.put_u24_le(start);
        if !single {
            out.put_u24_le(seqs[end_idx]);
        }
        records += 1;
        used = end_idx + 1;
    }
    let count = match f.byte_order {
        super::ByteOrder::Big => records.to_be_bytes(),
        super::ByteOrder::Little => records.to_le_bytes(),
    };
    out[count_pos..count_pos + 2].copy_from_slice(&count);
    used
}

/// Calls `f(start, end)` (inclusive, 24-bit) for each record of an ACK/NACK datagram.
pub fn decode_acks(data: &[u8], format: Format, mut f: impl FnMut(u32, u32)) -> Result<()> {
    let mut r = Reader::new(data, format.byte_order);
    let flags = r.u8()?;
    if flags & FLAG_ACK != 0 {
        r.take(format.timestamp_len())?;
        if flags & FLAG_ACK_HAS_B_AND_AS != 0 {
            r.take(4)?; // the float AS; sliding-window senders never set it
        }
    }
    for _ in 0..r.u16()? {
        let single = r.bool()?;
        let start = r.u24_le()?;
        let end = if single { start } else { r.u24_le()? };
        f(start, end);
    }
    Ok(())
}
