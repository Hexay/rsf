use std::fmt;

#[derive(Debug)]
pub enum Error {
    Truncated { want: usize, have: usize },
    UnsupportedVersion(u32),
    MultiPassChunk(u64),
    ChunkTooLarge { stored: usize, original: usize },
    DecompressedTooLarge(usize),
    Lz4(String),
    BadUtf8,
    BadWireType(u8),
    VarintOverflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated { want, have } => {
                write!(f, "truncated: wanted {want} bytes, {have} remaining")
            }
            Error::UnsupportedVersion(v) => write!(f, "unsupported world version {v} (expected 9 or 10)"),
            Error::MultiPassChunk(flags) => write!(f, "multi-pass lz4 chunk unsupported (flags {flags})"),
            Error::ChunkTooLarge { stored, original } => {
                write!(f, "chunk stored len {stored} exceeds original len {original}")
            }
            Error::DecompressedTooLarge(n) => write!(f, "decompressed payload {n} exceeds sanity cap"),
            Error::Lz4(e) => write!(f, "lz4 block decode failed: {e}"),
            Error::BadUtf8 => write!(f, "invalid utf-8 in string field"),
            Error::BadWireType(w) => write!(f, "unknown protobuf wire type {w}"),
            Error::VarintOverflow => write!(f, "varint longer than 64 bits"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
