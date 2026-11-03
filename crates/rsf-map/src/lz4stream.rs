use crate::error::{Error, Result};
use crate::reader::Reader;

const FLAG_COMPRESSED: u64 = 1;

/// Sanity cap against hostile chunk headers, not a format limit: 4500 maps exceed the 60 MB
/// initial capacity in WorldSerialization.ReadWorldData.
const MAX_DECOMPRESSED: usize = 1 << 31;

struct Chunk {
    original_len: usize,
    stored_len: usize,
    compressed: bool,
}

fn chunk_header(r: &mut Reader<'_>) -> Result<Chunk> {
    let flags = r.varint()?;
    if flags >> 2 != 0 {
        return Err(Error::MultiPassChunk(flags));
    }
    let compressed = flags & FLAG_COMPRESSED != 0;
    let original_len = r.varint()? as usize;
    let stored_len = if compressed { r.varint()? as usize } else { original_len };
    if stored_len > original_len {
        return Err(Error::ChunkTooLarge { stored: stored_len, original: original_len });
    }
    Ok(Chunk { original_len, stored_len, compressed })
}

/// Pre-sizes the output so a multi-hundred-MB payload is allocated once, not doubled into.
fn total_len(mut r: Reader<'_>) -> Result<usize> {
    let mut total = 0usize;
    while !r.is_empty() {
        let c = chunk_header(&mut r)?;
        total = total.saturating_add(c.original_len);
        if total > MAX_DECOMPRESSED {
            return Err(Error::DecompressedTooLarge(total));
        }
        r.bytes(c.stored_len)?;
    }
    Ok(total)
}

/// Decodes lz4net's `LZ4Stream` container to EOF; see README.md.
pub(crate) fn decompress(r: &mut Reader<'_>) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(total_len(r.clone())?);
    while !r.is_empty() {
        let c = chunk_header(r)?;
        let src = r.bytes(c.stored_len)?;
        if c.compressed {
            let start = out.len();
            out.resize(start + c.original_len, 0);
            let n = lz4_flex::block::decompress_into(src, &mut out[start..])
                .map_err(|e| Error::Lz4(e.to_string()))?;
            out.truncate(start + n);
        } else {
            out.extend_from_slice(src);
        }
    }
    Ok(out)
}
