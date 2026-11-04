//! Cutting a scenario's part out of the mod's live files: byte offsets taken before the save,
//! everything after them copied once the end marker is in.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rsf_net::tap::{Line, parse_line};
use serde::Deserialize;

use crate::proc;

/// The live files a scenario slices: source, name in the scenario dir, where it started.
pub struct Offsets(Vec<(PathBuf, String, u64)>);

pub fn len(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

impl Offsets {
    pub fn take(files: &[PathBuf]) -> Self {
        let named = files.iter().map(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            (p.clone(), name, len(p))
        });
        Self(named.collect())
    }

    /// Also slices `src`, saved as `name`.
    pub fn also(mut self, src: PathBuf, name: &str) -> Self {
        let off = len(&src);
        self.0.push((src, name.to_owned(), off));
        self
    }

    /// Copies each file's whole lines past its offset into `dir` (as its name): the mod flushes
    /// buffers, not lines, so either end may fall mid-line.
    pub fn slice_into(&self, dir: &Path) -> Result<(), String> {
        for (p, name, off) in &self.0 {
            let mut buf = Vec::new();
            if let Ok(mut f) = std::fs::File::open(p) {
                f.seek(SeekFrom::Start(off.saturating_sub(1))).map_err(|e| e.to_string())?;
                f.read_to_end(&mut buf)
                    .map_err(|e| format!("{}: {e}", p.display()))?;
            }
            std::fs::write(dir.join(name), whole_lines(&buf, *off == 0)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// `buf` read from the byte before the offset (`at_start`: from the file's start): from the
/// first line that starts at or after the offset to the last newline.
fn whole_lines(buf: &[u8], at_start: bool) -> &[u8] {
    let start = if at_start { 0 } else { buf.iter().position(|&b| b == b'\n').map_or(buf.len(), |i| i + 1) };
    let end = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1).max(start);
    &buf[start..end]
}

#[cfg(test)]
mod slice_tests {
    #[test]
    fn a_slice_keeps_whole_lines_only() {
        assert_eq!(super::whole_lines(b"\na\nb\npart", false), b"a\nb\n");
        assert_eq!(super::whole_lines(b"xx\na\npart", false), b"a\n", "the offset fell mid-line");
        assert_eq!(super::whole_lines(b"a\nb", true), b"a\n");
        assert_eq!(super::whole_lines(b"x", false), b"");
    }
}

/// The `t` of marker `label` in `tap` past byte `from`.
pub fn find_mark(tap: &Path, from: u64, label: &str) -> Option<f64> {
    let mut f = std::fs::File::open(tap).ok()?;
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    s.lines()
        .filter(|l| l.contains("\"mark\""))
        .find_map(|l| match parse_line(l) {
            Ok(Line::Mark { t, label: m, .. }) if m == label => Some(t),
            _ => None,
        })
}

pub fn wait_mark(tap: &Path, from: u64, label: &str) -> Result<f64, String> {
    proc::poll(Duration::from_secs(30), || find_mark(tap, from, label))
        .ok_or_else(|| format!("marker {label} not in {} within 30 s", tap.display()))
}

/// One coverage.jsonl line (docs/design/BOTFARM.md § coverage.jsonl).
#[derive(Debug, Clone, Deserialize)]
pub struct CovLine {
    pub t: f64,
    pub conn: u64,
    pub kind: String,
    #[serde(rename = "type")]
    pub ty: Option<String>,
    pub name: Option<String>,
    pub id: Option<u32>,
    pub ok: bool,
    pub reject: Option<String>,
}

pub fn coverage_lines(p: &Path, window: (f64, f64)) -> Vec<CovLine> {
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<CovLine>(l).ok())
        .filter(|c| c.t >= window.0 && c.t <= window.1)
        .collect()
}

/// Client→server packet types in the window: `(conn, type)`.
pub fn inbound(tap: &Path, window: (f64, f64)) -> Vec<(u64, String)> {
    std::fs::read_to_string(tap)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.contains("\"dir\":\"in\""))
        .filter_map(|l| match parse_line(l) {
            Ok(Line::Packet(r)) if r.t >= window.0 && r.t <= window.1 => Some((r.conn, r.ty)),
            _ => None,
        })
        .collect()
}
