use super::{Directory, Node, decompress, parse_directory, slice};
use crate::reader::bad;
use memmap2::Mmap;
use std::borrow::Cow;
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::OnceLock;

/// Where one block sits in the file and in the decompressed stream.
struct Span {
    file: u64,
    stream: u64,
    compressed: u64,
    uncompressed: u64,
    codec: u8,
    stored: bool,
}

/// A bundle mapped into memory. Stored blocks are served as slices of the map; compressed
/// blocks are decompressed on first touch into one owned buffer each and kept until
/// [`Bundle::release_blocks`]. Nothing is copied to disk.
pub struct Bundle<B: AsRef<[u8]> = Mmap> {
    bytes: B,
    pub dir: Directory,
    spans: Vec<Span>,
    cache: Vec<OnceLock<Box<[u8]>>>,
}

impl Bundle<Mmap> {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        // SAFETY: read-only map of a game install; the file must not be truncated while mapped
        // (never deploy into an install that is open).
        let map = unsafe { Mmap::map(&file)? };
        Self::from_bytes(map)
    }
}

impl<B: AsRef<[u8]>> Bundle<B> {
    pub fn from_bytes(bytes: B) -> io::Result<Self> {
        let dir = parse_directory(bytes.as_ref())?;
        let mut spans = Vec::with_capacity(dir.blocks.len());
        let (mut file, mut stream) = (dir.data_start, 0u64);
        for b in &dir.blocks {
            spans.push(Span {
                file,
                stream,
                compressed: b.compressed as u64,
                uncompressed: b.uncompressed as u64,
                codec: b.codec(),
                stored: b.stored(),
            });
            file += b.compressed as u64;
            stream += b.uncompressed as u64;
        }
        if file > bytes.as_ref().len() as u64 {
            return Err(bad(format!(
                "blocks end at {file}, file is {} bytes",
                bytes.as_ref().len()
            )));
        }
        let cache = (0..spans.len()).map(|_| OnceLock::new()).collect();
        Ok(Self {
            bytes,
            dir,
            spans,
            cache,
        })
    }

    pub fn nodes(&self) -> &[Node] {
        &self.dir.nodes
    }

    /// Total length of the decompressed block stream.
    pub fn stream_len(&self) -> u64 {
        self.spans.last().map_or(0, |s| s.stream + s.uncompressed)
    }

    pub fn node_bytes(&self, node: &Node) -> io::Result<Cow<'_, [u8]>> {
        self.read(node.offset, node.size)
    }

    /// The node whose name is the last segment of a `m_StreamData.path` like
    /// `archive:/CAB-x/CAB-x.resS`.
    pub fn stream_node(&self, path: &str) -> Option<&Node> {
        let name = path.rsplit('/').next().unwrap_or(path);
        self.dir.nodes.iter().find(|n| n.name == name)
    }

    /// Bytes a `m_StreamData { path, offset, size }` points at.
    pub fn stream_bytes(&self, path: &str, offset: u64, size: u64) -> io::Result<Cow<'_, [u8]>> {
        let node = self
            .stream_node(path)
            .ok_or_else(|| bad(format!("no node for {path}")))?;
        if offset.checked_add(size).is_none_or(|end| end > node.size) {
            return Err(bad(format!(
                "stream {offset}+{size} past the end of {}",
                node.name
            )));
        }
        self.read(node.offset + offset, size)
    }

    /// `len` bytes at `offset` in the decompressed stream. Borrowed whenever the range lies in
    /// stored blocks (contiguous in the file) or in a single compressed block.
    pub fn read(&self, offset: u64, len: u64) -> io::Result<Cow<'_, [u8]>> {
        let end = offset.checked_add(len).filter(|&e| e <= self.stream_len());
        let end = end.ok_or_else(|| bad(format!("stream range {offset}+{len} out of bounds")))?;
        if len == 0 {
            return Ok(Cow::Borrowed(&[]));
        }
        let first = self
            .spans
            .partition_point(|s| s.stream + s.uncompressed <= offset);
        let last = self.spans.partition_point(|s| s.stream < end) - 1;
        let touched = &self.spans[first..=last];

        if touched.iter().all(|s| s.stored) {
            let at = touched[0].file + (offset - touched[0].stream);
            return slice(self.bytes.as_ref(), at, len).map(Cow::Borrowed);
        }
        if first == last {
            let from = (offset - touched[0].stream) as usize;
            return Ok(Cow::Borrowed(
                &self.block(first)?[from..from + len as usize],
            ));
        }
        let mut out = Vec::with_capacity(len as usize);
        for i in first..=last {
            let s = &self.spans[i];
            let from = offset.max(s.stream) - s.stream;
            let to = end.min(s.stream + s.uncompressed) - s.stream;
            out.extend_from_slice(&self.block(i)?[from as usize..to as usize]);
        }
        Ok(Cow::Owned(out))
    }

    /// One block's decompressed bytes; stored blocks come straight from the map.
    fn block(&self, i: usize) -> io::Result<&[u8]> {
        let s = &self.spans[i];
        let raw = slice(self.bytes.as_ref(), s.file, s.compressed)?;
        if s.stored {
            return Ok(raw);
        }
        if let Some(b) = self.cache[i].get() {
            return Ok(b);
        }
        let data = decompress(raw, s.uncompressed as usize, s.codec)?;
        if data.len() as u64 != s.uncompressed {
            return Err(bad(format!(
                "block {i} decompressed to {} of {} bytes",
                data.len(),
                s.uncompressed
            )));
        }
        Ok(self.cache[i].get_or_init(|| data.into_boxed_slice()))
    }

    /// Frees every decompressed block; later reads decompress again.
    pub fn release_blocks(&mut self) {
        self.cache.iter_mut().for_each(|c| *c = OnceLock::new());
    }

    /// Decompressed blocks currently held, in bytes.
    pub fn cached_bytes(&self) -> u64 {
        self.cache
            .iter()
            .filter_map(OnceLock::get)
            .map(|b| b.len() as u64)
            .sum()
    }
}
