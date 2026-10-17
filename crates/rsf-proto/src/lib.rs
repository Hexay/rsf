//! Wire-identical codecs for every `IProto` message in the game's `Rust.Data.dll`.
//!
//! `generated/` is written by `tools/protogen` from `data/schema/<build>/schema.json`; never edit it.
//! The runtime here reproduces the game's reader and writer byte for byte, including padded length
//! prefixes, delta encoding and the strict-decode rules. Pipeline and rules: docs/proto/PROTO-PIPELINE.md.

mod error;
mod limits;
mod message;
mod reader;
mod writer;

pub mod generated;

pub use error::{DecodeError, EncodeError};
pub use limits::Limits;
pub use message::{
    Message, ValueMessage, encode_nested, encode_nested_delta, merge_boxed, merge_delimited,
    merge_len, merge_stream, read_delimited, unity_eq,
};
pub use reader::{Key, Reader};
pub use writer::{Reserved, Writer};

#[cfg(test)]
mod tests;
