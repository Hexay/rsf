//! `replay calldiff gen --fns <glob,…> [--reads] [--ledger F] [--exclude F] [--stack N] [--out F]`:
//! a probes file arming every `/// port:` method the globs match, uncapped and frame-stamped
//! (`frame = true`), for one capture on both sides. data/probes.exclude.txt and, without
//! `--reads`, the reads ([`is_read`]) apply to globs only: a fn named exactly is armed anyway
//! (its per-frame cost is the caller's choice). `gen --wide`: every census method ([`wide`]).

use std::fmt::Write as _;

use crate::probes_gen::{PortFns, excludes, glob, port_fns};
use crate::regress::flag;

pub fn main(flags: &[(String, String)]) -> Result<(), String> {
    if flags.iter().any(|(k, _)| k == "wide") {
        return wide(flags);
    }
    let pats: Vec<&str> = flag(flags, "fns").ok_or("calldiff gen: --fns <glob,…> (Type.Method globs; `*` any run)")?.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    let ledger = flag(flags, "ledger").unwrap_or("out/ledger/26139947.json");
    let excl_path = flag(flags, "exclude").unwrap_or("data/probes.exclude.txt");
    let excl = excludes(&std::fs::read_to_string(excl_path).map_err(|e| format!("{excl_path}: {e}"))?);
    let stack: usize = flag(flags, "stack").unwrap_or("0").parse().map_err(|_| "--stack: a count")?;
    let out = flag(flags, "out").ok_or("calldiff gen: --out <probes.toml>")?;
    let reads = flags.iter().any(|(k, _)| k == "reads");
    let PortFns { build, fns, .. } = port_fns(ledger)?;
    let mut s = format!("# `replay calldiff gen --fns {}{}` over {ledger} (build {build}); docs/net/REPLAY.md § Which tool.\n\n", pats.join(","), if reads { " --reads" } else { "" });
    let mut n = 0;
    let mut unmatched: Vec<&str> = pats.iter().copied().filter(|p| !p.contains('*')).collect();
    for (f, tags) in &fns {
        let exact = pats.contains(&f.as_str());
        if !exact && !(pats.iter().any(|p| glob(p, f)) && !excl.iter().any(|p| glob(p, f)) && (reads || !is_read(f))) {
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

/// `gen --wide [--census F] [--ledger F] --out F`: every method vanilla calls (porttags' census,
/// out/census/<build>.json) except reads, property/event accessors, operators, ctors and generated
/// names; ported ones carry their tags so ours traces them too. For det runs, where the probes' cost
/// doesn't move the outcome (docs/net/replay/DET.md); raise RSF_PROBE_MAX_MB with it.
fn wide(flags: &[(String, String)]) -> Result<(), String> {
    let census = flag(flags, "census").unwrap_or("out/census/26139947.json");
    let ledger = flag(flags, "ledger").unwrap_or("out/ledger/26139947.json");
    let out = flag(flags, "out").ok_or("calldiff gen --wide: --out <probes.toml>")?;
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(census).map_err(|e| format!("{census}: {e}"))?).map_err(|e| format!("{census}: {e}"))?;
    let mut names: Vec<&str> = v["Methods"].as_array().ok_or(format!("{census}: no Methods"))?.iter().filter_map(|m| m["Name"].as_str()).filter(|n| wide_armed(n)).collect();
    names.sort_unstable();
    names.dedup();
    let PortFns { fns, .. } = port_fns(ledger)?;
    let mut s = format!("# `replay calldiff gen --wide` over {census}: {} methods; docs/net/replay/DET.md.\n\n", names.len());
    for f in &names {
        _ = writeln!(s, "[[probe]]\nfn = \"{f}\"");
        if let Some(tags) = fns.get(*f).filter(|t| !t.is_empty()) {
            let list: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
            _ = writeln!(s, "tags = [{}]", list.join(", "));
        }
        s.push_str("ret = true\nframe = true\n\n");
    }
    std::fs::write(out, s).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {} fns", names.len());
    Ok(())
}

/// `--wide`'s filter on a census `Type.Method`.
fn wide_armed(n: &str) -> bool {
    let Some((t, m)) = n.rsplit_once('.') else { return false };
    let accessor = ["get_", "set_", "op_", "add_", "remove_"].iter().any(|p| m.starts_with(p));
    !(t.is_empty() || is_read(n) || accessor || m.contains("ctor") || n.contains(['<', '`', '|']))
}

/// A pure accessor or lookup by name (`IsDead`, `HasPlayerFlag`, `GetParentEntity`, `ToPlayer`,
/// `FindItemByUID`, …). Armed, they are most of a capture's calls and slow vanilla's frames
/// ~2.6× (fix-recapture, dropmove-eggs-s35), which moves a wall-clock capture's timing.
pub fn is_read(f: &str) -> bool {
    let m = f.rsplit('.').next().unwrap_or(f);
    ["Is", "Has", "Get", "Can", "Should", "Supports", "Equal", "To", "Find"]
        .iter()
        .any(|p| m.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_uppercase())))
}

#[cfg(test)]
mod tests {
    #[test]
    fn wide_arms_behaviour_not_accessors() {
        for f in ["BasePlayer.Heal", "TreeEntity.ServerInit", "ItemContainer.OnCycle"] {
            assert!(super::wide_armed(f), "{f}");
        }
        for f in ["BasePlayer.get_IsDead", "BasePlayer.IsDead", "Item..ctor", "List`1.Add", "BasePlayer.<Tick>b__1", "op_Equality"] {
            assert!(!super::wide_armed(f), "{f}");
        }
    }

    #[test]
    fn reads_are_accessor_and_lookup_names() {
        for f in ["BaseCombatEntity.IsDead", "BasePlayer.ToPlayer", "BaseNetworkable.EqualNetID", "ItemContainer.FindItemByUID", "Item.IsValid"] {
            assert!(super::is_read(f), "{f}");
        }
        for f in ["BasePlayer.Toggle", "BasePlayer.Heal", "Item.Getaway", "PlayerInventory.GiveDefaultItems", "BaseNetworkable.Save"] {
            assert!(!super::is_read(f), "{f}");
        }
    }
}
