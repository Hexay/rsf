//! One harness's leg of a board run (tools/board.sh, docs/net/BOARD.md): every vector of the named sets through
//! one [`Port`], a record per vector as it finishes. Vectors stream from disk, so memory doesn't grow with them.
//!
//! `RSF_BOARD_OUT` is the record file, `RSF_BOARD_SETS` = `<name>=<dir>[:<name>=<dir>…]`, `RSF_BOARD_ONLY` a file of
//! `<set>/<rel>/<fn>.jsonl\t<src>` lines to run alone (src `*`: the whole file; each still sees its whole capture's probe set).
//! `<out>.at` holds the running vector's index: a leg started again on the same file books that vector as a
//! `crash` and goes on after it. The last line, `{"end": …}`, is what makes a leg complete.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write as _};
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::check::{Outcome, Port, check_paired};
use crate::evidence;
use crate::format::{Vector, parse};
use crate::paired::Proof;
use crate::run::jsonl_files;

/// Longest failure text a record keeps (a callee list runs to pages).
const WHY: usize = 600;

/// What pass 1 reads of a vector.
#[derive(Deserialize)]
struct Head {
    #[serde(rename = "fn")]
    f: String,
    #[serde(default)]
    src: String,
    #[serde(default)]
    calls: Vec<Callee>,
}

#[derive(Deserialize)]
struct Callee {
    #[serde(rename = "fn")]
    f: String,
}

struct Source {
    path: PathBuf,
    /// `<set>/<rel>/<fn>.jsonl`.
    key: String,
    /// Line numbers to run.
    lines: HashSet<usize>,
}

/// Fn names vanilla probed, per (directory, run).
type Probed = HashMap<(PathBuf, String), HashSet<String>>;

static PANIC: Mutex<Option<String>> = Mutex::new(None);

/// Runs the leg when `RSF_BOARD_OUT` is set and says whether it did. `port` is the harness, or why it has none
/// (no bench): such a leg never completes, so its vectors stay unknown.
pub fn leg(port: Result<&dyn Port, &str>) -> bool {
    let Some(out) = std::env::var_os("RSF_BOARD_OUT").map(PathBuf::from) else { return false };
    let port = port.unwrap_or_else(|why| panic!("board: no harness: {why}"));
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = p.payload().downcast_ref::<String>().map(String::as_str).or_else(|| p.payload().downcast_ref::<&str>().copied()).unwrap_or_default();
        // the leg's own errors still print; a port's are recorded
        if text.starts_with("board: ") {
            hook(p);
        }
        let at = p.location().map_or_else(|| "?".to_owned(), |l| format!("{}:{}", l.file(), l.line()));
        *PANIC.lock().unwrap_or_else(PoisonError::into_inner) = Some(format!("{at} | {}", text.lines().next().unwrap_or_default()));
    }));
    run(&out, &std::env::var("RSF_BOARD_SETS").unwrap_or_default(), std::env::var_os("RSF_BOARD_ONLY").as_deref().map(Path::new), port)
        .unwrap_or_else(|e| panic!("board: {e}"));
    true
}

fn run(out: &Path, sets: &str, only: Option<&Path>, port: &dyn Port) -> Result<(), String> {
    let only = only.map(std::fs::read_to_string).transpose().map_err(|e| format!("RSF_BOARD_ONLY: {e}"))?;
    let only: Option<HashSet<&str>> = only.as_deref().map(|t| t.lines().collect());
    let (sources, probed) = scan(sets, only.as_ref())?;
    let Some(mut log) = Log::open(out)? else { return Ok(()) };
    let mut i = 0;
    for s in &sources {
        for (n, line) in lines(&s.path)? {
            if !s.lines.contains(&n) {
                continue;
            }
            let line = line?;
            if i + 1 == log.next {
                log.record(crashed(&line, s))?;
            } else if i >= log.next {
                log.at(i)?;
                if let Some(r) = one(port, &line, s, &probed) {
                    log.record(r)?;
                }
            }
            i += 1;
        }
    }
    log.end(&sources)
}

/// The sets' files with the lines to run, and every capture's probe set.
fn scan(sets: &str, only: Option<&HashSet<&str>>) -> Result<(Vec<Source>, Probed), String> {
    let (mut sources, mut probed) = (Vec::new(), Probed::new());
    for set in sets.split(':').filter(|s| !s.is_empty()) {
        let (name, dir) = set.split_once('=').ok_or_else(|| format!("RSF_BOARD_SETS: {set} isn't <name>=<dir>"))?;
        for path in jsonl_files(Path::new(dir))? {
            let key = format!("{name}/{}", path.strip_prefix(dir).unwrap_or(&path).display());
            let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
            let mut picked = HashSet::new();
            for (n, line) in lines(&path)? {
                // a line that doesn't parse is booked when it runs
                let Ok(h) = serde_json::from_str::<Head>(&line?) else {
                    picked.extend(only.is_none().then_some(n));
                    continue;
                };
                if only.is_none_or(|o| [h.src.as_str(), "*"].iter().any(|s| o.contains(format!("{key}\t{s}").as_str()))) {
                    picked.insert(n);
                }
                let run = h.src.split_once('#').map_or(h.src.as_str(), |(r, _)| r).to_owned();
                let set = probed.entry((dir.clone(), run)).or_default();
                set.insert(h.f);
                set.extend(h.calls.into_iter().map(|c| c.f));
            }
            if !picked.is_empty() {
                sources.push(Source { path, key, lines: picked });
            }
        }
    }
    Ok((sources, probed))
}

/// Non-blank lines of `path`, numbered.
fn lines(path: &Path) -> Result<impl Iterator<Item = (usize, Result<String, String>)> + use<>, String> {
    let p = path.to_path_buf();
    let f = File::open(path).map_err(|e| format!("{}: {e}", p.display()))?;
    let all = BufReader::new(f).lines().enumerate();
    Ok(all.filter(|(_, l)| l.as_ref().map_or(true, |l| !l.trim().is_empty())).map(move |(n, l)| (n, l.map_err(|e| format!("{}:{}: {e}", p.display(), n + 1)))))
}

/// `None`: this harness has no body for the fn.
fn one(port: &dyn Port, line: &str, s: &Source, probed: &Probed) -> Option<Value> {
    let v: Vector = match parse(line, s.path.parent().unwrap_or(Path::new(""))) {
        Ok(v) => v,
        Err(e) => return Some(json!({ "k": s.key, "s": "?", "o": "crash", "w": cut(&format!("unreadable vector: {e}")) })),
    };
    let run = v.src.split_once('#').map_or(v.src.as_str(), |(r, _)| r).to_owned();
    let empty = HashSet::new();
    *PANIC.lock().unwrap_or_else(PoisonError::into_inner) = None;
    let (out, proof) = check_paired(port, &v, probed.get(&(v.dir.clone(), run)).unwrap_or(&empty));
    let (o, why) = match &out {
        Outcome::Skip(w) if w == "not ported" => return None,
        Outcome::Skip(w) => ("skip", w.clone()),
        Outcome::Pass => ("pass", String::new()),
        Outcome::Fail(w) => ("fail", with_site(w)),
        Outcome::FailUnmodelled(w) => ("failu", with_site(w)),
    };
    let mut r = json!({ "k": s.key, "s": v.src, "o": o });
    if !why.is_empty() {
        r["w"] = cut(&why).into();
    }
    if evidence::untrusted(&v) {
        r["u"] = true.into();
    }
    if o == "pass" {
        r["p"] = proof.paired.into();
        if evidence::judged(&v.f, v.ret.as_ref()) {
            r["r"] = v.ret.clone().unwrap_or_default();
        }
        if let Some(w) = weak(&proof) {
            r["n"] = w.into();
        }
    }
    Some(r)
}

/// Why a pass proves nothing.
fn weak(p: &Proof) -> Option<String> {
    if p.paired > 0 {
        return None;
    }
    if let Some(u) = p.unseen {
        return Some(format!("effects unchecked: {u}"));
    }
    let why = if p.no_return {
        "no return recorded"
    } else if p.save_unlisted {
        "only a save change not traced to the fn"
    } else if p.paired_old > 0 {
        "only save drift"
    } else {
        "nothing vanilla changed"
    };
    Some(why.to_owned())
}

fn with_site(w: &str) -> String {
    let site = PANIC.lock().unwrap_or_else(PoisonError::into_inner).take();
    match site.filter(|_| w.ends_with("port panicked")) {
        Some(s) => format!("{w} at {s}"),
        None => w.to_owned(),
    }
}

fn crashed(line: &str, s: &Source) -> Value {
    let src = serde_json::from_str::<Head>(line).map_or_else(|_| "?".to_owned(), |h| h.src);
    json!({ "k": s.key, "s": src, "o": "crash", "w": "the harness died or hung on it" })
}

fn cut(s: &str) -> String {
    s.chars().take(WHY).collect()
}

struct Log {
    file: File,
    at: File,
    /// First index not yet started; the one before it was running when the last attempt died.
    next: usize,
    records: usize,
}

impl Log {
    /// `None`: the leg is complete already.
    fn open(out: &Path) -> Result<Option<Self>, String> {
        let err = |e: std::io::Error| format!("{}: {e}", out.display());
        let old = if out.exists() { std::fs::read_to_string(out).map_err(err)? } else { String::new() };
        let done: Vec<Value> = old.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        if done.last().is_some_and(|r| r.get("end").is_some()) {
            return Ok(None);
        }
        let mut file = OpenOptions::new().create(true).append(true).open(out).map_err(err)?;
        if !old.is_empty() && !old.ends_with('\n') {
            file.write_all(b"\n").map_err(err)?;
        }
        let at_path = PathBuf::from(format!("{}.at", out.display()));
        let at = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(at_path).map_err(err)?;
        let mut b = [0; 8];
        let next = if at.read_exact_at(&mut b, 0).is_ok() { u64::from_le_bytes(b) as usize + 1 } else { 0 };
        Ok(Some(Self { file, at, next, records: done.len() }))
    }

    fn at(&self, i: usize) -> Result<(), String> {
        self.at.write_all_at(&(i as u64).to_le_bytes(), 0).map_err(|e| format!("board .at: {e}"))
    }

    /// One write per record: a killed leg loses the running vector only.
    fn record(&mut self, r: Value) -> Result<(), String> {
        self.records += 1;
        self.file.write_all(format!("{r}\n").as_bytes()).map_err(|e| format!("board record: {e}"))
    }

    fn end(&mut self, sources: &[Source]) -> Result<(), String> {
        let files: BTreeMap<&str, usize> = sources.iter().map(|s| (s.key.as_str(), s.lines.len())).collect();
        let records = self.records;
        self.record(json!({ "end": records, "files": files }))
    }
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;
