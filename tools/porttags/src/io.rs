//! rsf-io's device classes: the coverage holds their `traced` names (`rsf_io::cover`), so a change
//! in `crates/rsf-io/src/device/` selects by those names instead of everything.

use std::collections::BTreeSet;

use crate::diff::{self, Ranges};
use crate::fns;

pub const CRATE: &str = "crates/rsf-io/";
pub const DEVICE: &str = "crates/rsf-io/src/device/";
/// The kind map and dispatch: a change there can create or retype nodes in worlds whose coverage
/// holds no device name.
const DISPATCH: &[&str] = &["mod.rs", "virt.rs"];

/// The `traced(io, "<name>", …)` literals in `src` (the same scan as rsf-io's build.rs).
pub fn traced_names(src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in src.lines() {
        let Some(i) = line.find("traced(") else { continue };
        let Some((_, rest)) = line[i + 7..].split_once(',') else { continue };
        if let Some((name, _)) = rest.trim_start().strip_prefix('"').and_then(|r| r.split_once('"')) {
            out.insert(name.to_owned());
        }
    }
    out
}

/// Every device class file's traced names at `rev` (the working tree with `None`; dispatch files
/// left out: their own names are the base's, reached by every IO entry).
fn device_names(rev: Option<&str>) -> Result<BTreeSet<String>, String> {
    let files: Vec<String> = match rev {
        Some(r) => diff::git(&["ls-tree", "--name-only", &format!("{r}:{DEVICE}")])?.lines().map(|f| format!("{DEVICE}{f}")).collect(),
        None => std::fs::read_dir(DEVICE)
            .map_err(|e| format!("{DEVICE}: {e}"))?
            .filter_map(|d| Some(format!("{DEVICE}{}", d.ok()?.file_name().to_str()?)))
            .collect(),
    };
    let own = |f: &&String| f.ends_with(".rs") && !DISPATCH.iter().any(|d| f.ends_with(&format!("/{d}")));
    Ok(files.iter().filter(own).filter_map(|f| diff::content(rev, f)).flat_map(|s| traced_names(&s)).collect())
}

/// The names a change to device file `path` reaches: a line in a fn → that fn's traced names; one
/// in a fn without any, or outside fns → every device name. `Err` = select everything.
pub fn tags(path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) -> Result<BTreeSet<String>, String> {
    let file = path.strip_prefix(DEVICE).unwrap_or(path);
    if DISPATCH.contains(&file) {
        return Err(format!("{path}: device dispatch changed"));
    }
    let src = diff::content(rev, path).ok_or_else(|| format!("{path}: unreadable at {rev:?}"))?;
    let ff = fns::parse(&src).map_err(|e| format!("{path}: unparsable: {e}"))?;
    let text: Vec<&str> = src.lines().collect();
    let all_lines = [(1, text.len())];
    let (mut out, mut wide) = (BTreeSet::new(), false);
    for &(a, b) in if whole { &all_lines[..] } else { ranges } {
        for line in a..=b.min(text.len()) {
            let t = text[line - 1].trim();
            if ff.inert(line) || t.is_empty() || t.starts_with("//") {
                continue;
            }
            let own = ff.enclosing(line, |_| true).map(|f| traced_names(&text[f.lines.0 - 1..f.lines.1.min(text.len())].join("\n")));
            match own {
                Some(n) if !n.is_empty() => out.extend(n),
                _ => wide = true,
            }
        }
    }
    if wide {
        out.extend(device_names(rev)?);
    }
    if out.is_empty() {
        return Err(format!("{path}: no traced device fn"));
    }
    Ok(out)
}
