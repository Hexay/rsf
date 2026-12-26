//! Field paths of the entity messages that only one side ever fills: a leak (ours) or a field the client
//! misses (vanilla). Counts and kinds are all the replay compares of an `Entities`, so neither fails there.
//! Entities both sides sent to the same viewer, over the window (`paired.rs`); a value that differs is no row (`--values`:
//! `values.rs`).
//! `replay fields <run dir>…|mine [--out F] [--since F]` (docs/net/replay/NIGHTLY.md § Fields).

mod paths;
#[cfg(test)]
mod tests;
mod values;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use capdiff::names::Names;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity;

use crate::paired::{Run, Viewer, unmeasurable};
use crate::regress::{flag, parse_flags, rundir};

const USAGE: &str = "usage: replay fields <run dir>…|mine [--out <tsv>] [--since <earlier tsv>] | --values <run dir>…";
const HEAD: &str = "side\tviewer\tprefab\tpath\tentities\tlate\tentries\texample";
const STORE: &str = "out/regress";
const THREADS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// The side that fills it.
    side: &'static str,
    /// The viewer's own player, else anything else.
    own: bool,
    prefab: u32,
    path: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Row {
    /// (entry, vanilla id).
    entities: BTreeSet<(String, u64)>,
    /// Those whose other side sent the viewer too few messages to reach the first filled one:
    /// another number of sends, not another field.
    late: BTreeSet<(String, u64)>,
}

type Rows = BTreeMap<Key, Row>;

/// What one side sent one viewer about one entity.
#[derive(Debug, Default)]
struct Sent {
    prefab: u32,
    own: bool,
    messages: usize,
    /// Path → the first message (0-based) that fills it.
    first: HashMap<String, usize>,
}

/// (vanilla id, viewer) → its messages.
type Side = HashMap<(u64, Viewer), Sent>;

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fields: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (dirs, flags) = parse_flags(args, &["values"])?;
    let dirs: Vec<PathBuf> = match dirs.as_slice() {
        [] => return Err(USAGE.into()),
        [mine] if mine == rundir::MINE => newest_runs()?,
        _ => dirs.iter().map(PathBuf::from).collect(),
    };
    if flag(&flags, "values").is_some() {
        println!("{}", values::HEAD);
        for d in &dirs {
            values::lines(d, crate::sendcounts::default_names())?.iter().for_each(|l| print!("{l}"));
        }
        return Ok(());
    }
    let since = flag(&flags, "since").map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))).transpose()?;
    let (rows, skipped) = measure(&dirs);
    let table = table(&rows, crate::sendcounts::default_names());
    match flag(&flags, "out") {
        Some(p) => std::fs::write(p, format!("{HEAD}\n{}", table.concat())).map_err(|e| format!("{p}: {e}"))?,
        None => print!("{HEAD}\n{}", table.concat()),
    }
    let ours = rows.keys().filter(|k| k.side == "ours").count();
    println!("fields: {} rows, {ours} only ours, {} runs, {skipped} skipped", rows.len(), dirs.len() - skipped);
    if let Some(since) = since {
        new_rows(&table, &since).iter().for_each(|r| print!("NEW {r}"));
    }
    Ok(())
}

/// This checkout's newest run of every entry that has one.
fn newest_runs() -> Result<Vec<PathBuf>, String> {
    let rd = std::fs::read_dir(STORE).map_err(|e| format!("{STORE}: {e}"))?;
    let mut dirs: Vec<PathBuf> = rd.filter_map(Result::ok).filter_map(|d| rundir::newest_own(&d.path()).ok()).collect();
    dirs.sort();
    if dirs.is_empty() { Err(format!("no run of {} in {STORE}", rundir::worktree())) } else { Ok(dirs) }
}

/// All rows and the number of runs that had nothing to count.
fn measure(dirs: &[PathBuf]) -> (Rows, usize) {
    let (rows, next, skipped) = (Mutex::new(Rows::new()), AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                while let Some(d) = dirs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match unmeasurable(d).map_or_else(|| sides(d), Err) {
                        Ok((vanilla, ours)) => add(&mut rows.lock().unwrap_or_else(|e| e.into_inner()), &entry_name(d), &vanilla, &ours),
                        Err(e) => {
                            skipped.fetch_add(1, Ordering::Relaxed);
                            eprintln!("{}: skipped: {e}", d.display());
                        }
                    }
                }
            });
        }
    });
    (rows.into_inner().unwrap_or_else(|e| e.into_inner()), skipped.into_inner())
}

fn entry_name(run_dir: &Path) -> String {
    run_dir.parent().and_then(Path::file_name).map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Vanilla's and ours' messages of a run dir, both under vanilla's ids.
fn sides(dir: &Path) -> Result<(Side, Side), String> {
    let run = Run::load(dir)?;
    let (mut vanilla, mut ours) = (Side::new(), Side::new());
    run.each_vanilla(|p, to| take(p, to, |id| run.pairs.ours(id).map(|_| id), &mut vanilla))?;
    run.each_ours(|p, to| take(p, to, |id| run.pairs.vanilla(id), &mut ours))?;
    Ok((vanilla, ours))
}

fn take(p: &Packet, to: &[Viewer], id: impl Fn(u64) -> Option<u64>, side: &mut Side) {
    let Packet::Entities(e) = p else { return };
    if !to.is_empty() {
        take_entity(&e.entity, to, id, side);
    }
}

fn take_entity(e: &Entity, to: &[Viewer], id: impl Fn(u64) -> Option<u64>, side: &mut Side) {
    let Some(n) = e.base_networkable.as_deref() else { return };
    let Some(id) = id(n.uid.0) else { return };
    let user = e.base_player.as_deref().map(|p| p.userid);
    let filled = paths::filled(e);
    for &viewer in to {
        let sent = side.entry((id, viewer)).or_default();
        (sent.prefab, sent.own) = (n.prefab_id, user == Some(viewer.userid));
        for path in &filled {
            if !sent.first.contains_key(path) {
                sent.first.insert(path.clone(), sent.messages);
            }
        }
        sent.messages += 1;
    }
}

/// Adds an entry's one-sided paths, of the entities both sides sent the viewer under one prefab.
fn add(rows: &mut Rows, entry: &str, vanilla: &Side, ours: &Side) {
    for (k, o) in ours {
        let Some(v) = vanilla.get(k).filter(|v| v.prefab == o.prefab) else { continue };
        for (side, a, b) in [("ours", o, v), ("vanilla", v, o)] {
            for (path, &first) in a.first.iter().filter(|(p, _)| !b.first.contains_key(*p)) {
                let key = Key { side, own: a.own, prefab: a.prefab, path: path.clone() };
                let row = rows.entry(key).or_default();
                let entity = (entry.to_owned(), k.0);
                if first >= b.messages {
                    row.late.insert(entity.clone());
                }
                row.entities.insert(entity);
            }
        }
    }
}

/// The rows as [`HEAD`]'s lines: only ours first, then by entities.
fn table(rows: &Rows, names: &Names) -> Vec<String> {
    let mut rows: Vec<_> = rows.iter().collect();
    rows.sort_by(|a, b| (a.0.side, b.1.entities.len(), a.0).cmp(&(b.0.side, a.1.entities.len(), b.0)));
    rows.into_iter()
        .map(|(k, r)| {
            let entries: BTreeSet<_> = r.entities.iter().map(|e| &e.0).collect();
            // an example whose sends match shows the field itself
            let example = r.entities.difference(&r.late).next().or(r.entities.first());
            let example = example.map_or_else(String::new, |(e, id)| format!("{e}:{id}"));
            let viewer = if k.own { "own" } else { "other" };
            let (n, late) = (r.entities.len(), r.late.len());
            format!("{}\t{viewer}\t{}\t{}\t{n}\t{late}\t{}\t{example}\n", k.side, names.get(k.prefab), k.path, entries.len())
        })
        .collect()
}

/// `table`'s lines whose side, viewer, prefab and path `since` (an earlier table) lacks.
fn new_rows<'a>(table: &'a [String], since: &str) -> Vec<&'a String> {
    let key = |l: &str| l.split('\t').take(4).map(str::to_owned).collect::<Vec<_>>();
    let known: BTreeSet<Vec<String>> = since.lines().map(key).collect();
    table.iter().filter(|l| !known.contains(&key(l))).collect()
}
