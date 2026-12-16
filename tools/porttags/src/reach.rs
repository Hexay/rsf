//! `porttags reach [--run NAME] [--extra DIR]… [--out DIR]`: which rsf-server port fns any recording
//! reaches. Per tag (`/// port:` fn with `#[hit]`/`#[port]`): how many recordings hit it and which.
//! Recordings = every data/regress entry's `out/regress/<entry>/<run>/coverage.json` (`--run`, default the
//! run with a file in the most entries, newest on ties) plus every coverage.json under each `--extra` dir
//! (botfarm/repro runs write `r<n>/replay/coverage.json`). Writes `<out>/reach.tsv` and
//! `<out>/reach-summary.txt` (default out/coverage). docs/net/REPRO.md § Reach.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::coverage::files_under;
use crate::{fns, lint, verified};

const REGRESS_DATA: &str = "data/regress";
const REGRESS_OUT: &str = "out/regress";
const FILE: &str = "coverage.json";

struct Site {
    module: String,
    at: String,
}

pub fn reach(run: Option<&str>, extras: &[&str], out: &str) -> Result<u8, String> {
    let sites = port_sites()?;
    let entries = regress_entries()?;
    let run = match run {
        Some(r) => r.to_owned(),
        None => best_run(&entries).ok_or("porttags reach: no out/regress/<entry>/last-*/coverage.json")?,
    };
    let mut recs: Vec<(String, PathBuf)> = Vec::new();
    let mut missing = Vec::new();
    for e in &entries {
        let p = Path::new(REGRESS_OUT).join(e).join(&run).join(FILE);
        if p.is_file() { recs.push((e.clone(), p)) } else { missing.push(e.as_str()) }
    }
    for x in extras {
        let mut files = Vec::new();
        files_under(Path::new(x), &mut files);
        files.sort();
        recs.extend(files.into_iter().map(|f| (label(x, &f), f)));
    }
    let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, p) in &recs {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        for h in verified::parse_hits(&text).map_err(|e| format!("{}: {e}", p.display()))? {
            if let Some((tag, _)) = sites.get_key_value(h.as_str()) {
                by.entry(tag.as_str()).or_default().push(name);
            }
        }
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{out}: {e}"))?;
    let mut tsv = String::from("tag\trecordings\tmodule\tsite\thit_by\n");
    let mut per_mod: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (tag, s) in &sites {
        let hit = by.get(tag.as_str()).map(Vec::as_slice).unwrap_or_default();
        tsv += &format!("{tag}\t{}\t{}\t{}\t{}\n", hit.len(), s.module, s.at, hit.join(","));
        let m = per_mod.entry(&s.module).or_default();
        m.0 += 1;
        m.1 += usize::from(!hit.is_empty());
    }
    let tsv_path = Path::new(out).join("reach.tsv");
    std::fs::write(&tsv_path, tsv).map_err(|e| format!("{}: {e}", tsv_path.display()))?;
    let reached = by.len();
    let mut sum = format!(
        "recordings: {} ({} regress entries at run {run}, {} missing it; {} extra)\n\
         port fns (rsf-server #[hit]/#[port] tags): {}\nreached by >=1: {reached} ({:.1}%)\nnever reached: {}\n\n\
         module\tfns\treached\tunreached\n",
        recs.len(),
        entries.len() - missing.len(),
        missing.len(),
        recs.len() - (entries.len() - missing.len()),
        sites.len(),
        100.0 * reached as f64 / sites.len().max(1) as f64,
        sites.len() - reached,
    );
    let mut mods: Vec<_> = per_mod.into_iter().collect();
    mods.sort_by_key(|(m, (n, r))| (std::cmp::Reverse(n - r), *m));
    for (m, (n, r)) in mods {
        sum += &format!("{m}\t{n}\t{r}\t{}\n", n - r);
    }
    if !missing.is_empty() {
        sum += &format!("\nentries without {run}: {}\n", missing.join(" "));
    }
    let sum_path = Path::new(out).join("reach-summary.txt");
    std::fs::write(&sum_path, &sum).map_err(|e| format!("{}: {e}", sum_path.display()))?;
    print!("{}", sum.lines().take(5).map(|l| format!("{l}\n")).collect::<String>());
    println!("→ {} and {}", tsv_path.display(), sum_path.display());
    Ok(0)
}

/// Every instrumented port tag of rsf-server → its first site and module (first path component under
/// src/, a file's stem up to its first `_`).
fn port_sites() -> Result<BTreeMap<String, Site>, String> {
    let mut files = Vec::new();
    lint::rs_files(Path::new(lint::SRC), &mut files)?;
    files.sort();
    let mut out = BTreeMap::new();
    for f in &files {
        let src = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let ff = fns::parse(&src).map_err(|e| format!("{}:{e}", f.display()))?;
        let rel = f.strip_prefix(lint::SRC).unwrap_or(f);
        let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        let module = match first.strip_suffix(".rs") {
            Some(stem) => stem.split('_').next().unwrap_or(stem).to_owned(),
            None => first,
        };
        for p in &ff.fns {
            if let Some(tag) = p.hit_tag() {
                out.entry(tag.to_owned())
                    .or_insert_with(|| Site { module: module.clone(), at: format!("{}:{}", f.display(), p.sig_line) });
            }
        }
    }
    Ok(out)
}

fn regress_entries() -> Result<Vec<String>, String> {
    let rd = std::fs::read_dir(REGRESS_DATA).map_err(|e| format!("{REGRESS_DATA}: {e}"))?;
    let mut v: Vec<String> = rd
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .collect();
    v.sort();
    Ok(v)
}

/// The `last-*` run name with a coverage.json in the most entries; the newest file breaks ties.
fn best_run(entries: &[String]) -> Option<String> {
    let mut runs: BTreeMap<String, (usize, SystemTime)> = BTreeMap::new();
    for e in entries {
        let Ok(rd) = std::fs::read_dir(Path::new(REGRESS_OUT).join(e)) else { continue };
        for d in rd.filter_map(Result::ok) {
            let name = d.file_name().to_string_lossy().into_owned();
            let Ok(t) = std::fs::metadata(d.path().join(FILE)).and_then(|m| m.modified()) else { continue };
            if name.starts_with("last-") {
                let r = runs.entry(name).or_insert((0, SystemTime::UNIX_EPOCH));
                r.0 += 1;
                r.1 = r.1.max(t);
            }
        }
    }
    runs.into_iter().max_by_key(|(_, v)| *v).map(|(k, _)| k)
}

/// A recording's name: its path under the `--extra` dir, the coverage.json (and a `replay/` dir) dropped.
fn label(root: &str, f: &Path) -> String {
    let rel = f.parent().unwrap_or(f).strip_prefix(root).unwrap_or(f);
    let rel = if rel.ends_with("replay") { rel.parent().unwrap_or(rel) } else { rel };
    let base = Path::new(root).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    [base, rel.display().to_string()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/")
}
