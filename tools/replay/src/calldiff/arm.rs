//! `replay calldiff gen --fns <glob,…> [--ledger F] [--exclude F] [--stack N] [--out F]`: a probes
//! file arming every `/// port:` method the globs match, uncapped and frame-stamped (`frame =
//! true`), for one capture on both sides. data/probes.exclude.txt applies to globs only: a fn
//! named exactly is armed even when excluded (its per-frame cost is the caller's choice).

use std::fmt::Write as _;

use crate::probes_gen::{PortFns, excludes, glob, port_fns};
use crate::regress::flag;

pub fn main(flags: &[(String, String)]) -> Result<(), String> {
    let pats: Vec<&str> = flag(flags, "fns").ok_or("calldiff gen: --fns <glob,…> (Type.Method globs; `*` any run)")?.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    let ledger = flag(flags, "ledger").unwrap_or("out/ledger/26139947.json");
    let excl_path = flag(flags, "exclude").unwrap_or("data/probes.exclude.txt");
    let excl = excludes(&std::fs::read_to_string(excl_path).map_err(|e| format!("{excl_path}: {e}"))?);
    let stack: usize = flag(flags, "stack").unwrap_or("0").parse().map_err(|_| "--stack: a count")?;
    let out = flag(flags, "out").ok_or("calldiff gen: --out <probes.toml>")?;
    let PortFns { build, fns, .. } = port_fns(ledger)?;
    let mut s = format!("# `replay calldiff gen --fns {}` over {ledger} (build {build}); docs/net/REPLAY.md § Which tool.\n\n", pats.join(","));
    let mut n = 0;
    let mut unmatched: Vec<&str> = pats.iter().copied().filter(|p| !p.contains('*')).collect();
    for (f, tags) in &fns {
        let exact = pats.contains(&f.as_str());
        if !exact && !(pats.iter().any(|p| glob(p, f)) && !excl.iter().any(|p| glob(p, f))) {
            continue;
        }
        unmatched.retain(|p| p != f);
        n += 1;
        _ = writeln!(s, "[[probe]]\nfn = \"{f}\"");
        if !tags.is_empty() {
            let list: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
            _ = writeln!(s, "tags = [{}]", list.join(", "));
        }
        _ = writeln!(s, "ret = true\nframe = true");
        if stack > 0 {
            _ = writeln!(s, "stack = {stack}");
        }
        s.push('\n');
    }
    if n == 0 {
        return Err(format!("calldiff gen: no `/// port:` method of {ledger} matches {pats:?}"));
    }
    std::fs::write(out, s).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {n} fns");
    if !unmatched.is_empty() {
        println!("not a resolved `/// port:` method (never armed): {unmatched:?}");
    }
    Ok(())
}
