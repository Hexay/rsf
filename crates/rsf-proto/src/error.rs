use std::fmt;

/// A decode failure. Each variant is an exception the game's reader throws for the same input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// `ReadByte` hit the end inside a varint, key or length-delimited body.
    EndOfStream,
    /// A fixed-width read or skip ran past the buffer (`ThrowReadOutOfBounds`).
    OutOfBounds,
    /// "Got larger VarInt than 32bit unsigned".
    Varint32Overflow,
    /// "Got larger VarInt than 64 bit unsigned".
    Varint64Overflow,
    /// A bool byte other than 0 or 1.
    InvalidBool,
    /// A string/bytes length larger than the remaining buffer.
    LengthExceedsRemaining,
    /// A nested message's last field ran past its declared length.
    ReadPastLimit,
    /// Wire type 3, 4, 6 or 7 reached SkipKey.
    UnknownWireType(u8),
    /// Field order validation (on only under [`crate::Limits::rpc`]).
    FieldOrder {
        context: &'static str,
        previous: u32,
        received: u32,
    },
    /// The field-operation budget ran out.
    FieldBudget { limit: u32, context: &'static str },
    /// The repeated-element budget ran out.
    RepeatedBudget,
    /// NaN or ±inf while non-finite floats are rejected.
    NonFinite,
}

/// An encode failure. Each variant is an exception the game's writer throws for the same value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// A `required` field is null ("Required by proto specification.").
    RequiredMissing(&'static str),
    /// A nested body is longer than the length prefix reserved for it.
    ReserveOverflow(&'static str),
    /// SerializeDelta dereferenced a null sub-message of `previous` (a NullReferenceException in C#).
    DeltaPreviousMissing(&'static str),
    /// A string's UTF-8 exceeds ProtocolParser's 128 KiB static buffer.
    StringTooLong,
    /// A non-required string/bytes/message field written unconditionally was null.
    NullField(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FieldOrder {
                context,
                previous,
                received,
            } => {
                write!(
                    f,
                    "invalid field order in {context}: previous field {previous}, received field {received}"
                )
            }
            Self::FieldBudget { limit, context } => {
                write!(
                    f,
                    "field operation budget of {limit} exceeded while reading {context}"
                )
            }
            other => write!(f, "{other:?}"),
        }
    }
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DecodeError {}
impl std::error::Error for EncodeError {}
