//! One side's records, streamed: vanilla's `probe.jsonl` (`f`, `tt` stamps) or ours' `trace.jsonl`
//! (`f`, `vt` = vanilla's `Time.time` of the frame ours handles). Records are written at exit;
//! `seq` (taken at entry) restores call order and `depth` each call's probed parent (`load::nest`).

use std::io::{BufRead, BufReader, Lines};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::load::Call;

#[derive(Debug, Clone, Deserialize)]
struct Line {
    seq: Option<u64>,
    #[serde(rename = "fn")]
    f: String,
    depth: Option<u32>,
    #[serde(rename = "f")]
    frame: Option<u64>,
    tt: Option<u32>,
    vt: Option<u32>,
    ent: Option<Value>,
    user: Option<u64>,
    #[serde(default)]
    v: Map<String, Value>,
    stack: Option<Vec<String>>,
    #[serde(default)]
    capped: bool,
    #[serde(default)]
    skip: bool,
    #[serde(default)]
    loose: bool,
    pre: Option<serde::de::IgnoredAny>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Vanilla,
    Ours,
}

/// One record: a call with its side's frame number and `Time.time` bits (`tt` / `vt`).
pub enum Rec {
    Call { frame: u64, tt: u32, call: Call },
    /// Over the probe's byte cap: occurrence pairing is unreliable.
    Capped,
    /// No frame stamp (vanilla: not `frame = true`; ours: outside the window).
    Unstamped,
}

pub struct Records {
    path: PathBuf,
    lines: Lines<BufReader<std::fs::File>>,
    n: usize,
    which: Which,
}

pub fn open(path: &Path, which: Which) -> Result<Records, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Records { path: path.to_path_buf(), lines: BufReader::with_capacity(1 << 20, file).lines(), n: 0, which })
}

impl Iterator for Records {
    type Item = Result<Rec, String>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let line = match self.lines.next()? {
                Ok(l) => l,
                Err(e) => return Some(Err(format!("{}: {e}", self.path.display()))),
            };
            self.n += 1;
            if line.is_empty() {
                continue;
            }
            let r: Line = match serde_json::from_str(&line) {
                Ok(r) => r,
                Err(e) => return Some(Err(format!("{}:{}: {e}", self.path.display(), self.n))),
            };
            if r.capped {
                return Some(Ok(Rec::Capped));
            }
            let (Some(seq), Some(depth)) = (r.seq, r.depth) else { continue };
            if r.skip {
                continue;
            }
            let stamp = match self.which {
                Which::Vanilla => r.frame.zip(r.tt),
                Which::Ours => r.frame.zip(r.vt),
            };
            let Some((frame, tt)) = stamp else { return Some(Ok(Rec::Unstamped)) };
            let call = Call { seq, f: r.f, depth, ent: r.ent.as_ref().and_then(Value::as_u64), user: r.user, v: r.v, stack: r.stack.unwrap_or_default(), parent: None, loose: r.loose, vector: r.pre.is_some() };
            return Some(Ok(Rec::Call { frame, tt, call }));
        }
    }
}
