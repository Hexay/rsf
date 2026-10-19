mod blocks;
mod directory;
mod resolve;

pub(crate) type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Payload of one synthetic block and the codec it is stored with (0 stored, 3 LZ4HC).
pub(crate) struct BlockSpec {
    pub data: Vec<u8>,
    pub codec: u16,
}

pub(crate) struct Built {
    pub file: Vec<u8>,
    /// Where block 0 really starts.
    pub data_start: usize,
    /// End of the directory: where a reader that skips the 0x200 pad would start.
    pub info_end: usize,
}

fn pad16(v: &mut Vec<u8>) {
    while !v.len().is_multiple_of(16) {
        v.push(0);
    }
}

/// A UnityFS v8 file laid out like Rust's (directory at the front unless `flags & 0x80`).
pub(crate) fn build(
    flags: u32,
    revision: &str,
    blocks: &[BlockSpec],
    nodes: &[(u64, u64, &str)],
) -> Built {
    let mut info = vec![0u8; 16];
    info.extend_from_slice(&(blocks.len() as u32).to_be_bytes());
    let packed: Vec<Vec<u8>> = blocks
        .iter()
        .map(|b| {
            if b.codec == 3 {
                lz4_flex::block::compress(&b.data)
            } else {
                b.data.clone()
            }
        })
        .collect();
    for (b, p) in blocks.iter().zip(&packed) {
        info.extend_from_slice(&(b.data.len() as u32).to_be_bytes());
        info.extend_from_slice(&(p.len() as u32).to_be_bytes());
        info.extend_from_slice(&b.codec.to_be_bytes());
    }
    info.extend_from_slice(&(nodes.len() as u32).to_be_bytes());
    for (offset, size, name) in nodes {
        info.extend_from_slice(&offset.to_be_bytes());
        info.extend_from_slice(&size.to_be_bytes());
        info.extend_from_slice(&4u32.to_be_bytes());
        info.extend_from_slice(name.as_bytes());
        info.push(0);
    }
    let info_raw = if flags & 0x3f == 3 {
        lz4_flex::block::compress(&info)
    } else {
        info.clone()
    };

    let mut file = b"UnityFS\0".to_vec();
    file.extend_from_slice(&8u32.to_be_bytes());
    file.extend_from_slice(b"5.x.x\0");
    file.extend_from_slice(revision.as_bytes());
    file.push(0);
    let size_at = file.len();
    file.extend_from_slice(&0u64.to_be_bytes());
    file.extend_from_slice(&(info_raw.len() as u32).to_be_bytes());
    file.extend_from_slice(&(info.len() as u32).to_be_bytes());
    file.extend_from_slice(&flags.to_be_bytes());
    pad16(&mut file);

    let at_end = flags & 0x80 != 0;
    if !at_end {
        file.extend_from_slice(&info_raw);
    }
    let info_end = file.len();
    if flags & 0x200 != 0 {
        pad16(&mut file);
    }
    let data_start = file.len();
    packed.iter().for_each(|p| file.extend_from_slice(p));
    if at_end {
        file.extend_from_slice(&info_raw);
    }
    let size = file.len() as u64;
    file[size_at..size_at + 8].copy_from_slice(&size.to_be_bytes());
    Built {
        file,
        data_start,
        info_end,
    }
}

/// Deterministic, poorly compressible-but-not-random bytes so LZ4 blocks differ from stored ones.
pub(crate) fn pattern(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| ((i * 31 + seed as usize) % 251) as u8 ^ ((i / 7) as u8))
        .collect()
}
