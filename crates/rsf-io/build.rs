//! `$OUT_DIR/traced.rs`: the fn names `traced(io, "<name>", …)` call sites pass as literals, and
//! how many sites compute their name instead (`trace::COMPUTED` lists those by hand).

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

fn scan(dir: &Path, names: &mut BTreeSet<String>, computed: &mut usize) -> io::Result<()> {
    let mut entries = std::fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<io::Result<Vec<_>>>()?;
    entries.sort();
    for p in entries {
        if p.is_dir() {
            // the emit pilot's harness re-traces hand-port names under the emitted bodies
            if !p.ends_with("emit") {
                scan(&p, names, computed)?;
            }
            continue;
        }
        if p.extension().is_none_or(|e| e != "rs") || p.ends_with("trace.rs") {
            continue;
        }
        for line in std::fs::read_to_string(&p)?.lines() {
            if let Some((name, _)) = line.split_once("trace::mark(\"").and_then(|(_, r)| r.split_once('"')) {
                names.insert(name.to_owned());
            }
            let Some(i) = line.find("traced(") else { continue };
            let Some((_, rest)) = line[i + 7..].split_once(',') else { continue };
            match rest.trim_start().strip_prefix('"').and_then(|r| r.split_once('"')) {
                Some((name, _)) => _ = names.insert(name.to_owned()),
                None => *computed += 1,
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=src");
    let (mut names, mut computed) = (BTreeSet::new(), 0);
    scan(Path::new("src"), &mut names, &mut computed)?;
    let list: String = names.iter().map(|n| format!("    {n:?},\n")).collect();
    let out = format!("pub const LITERAL: &[&str] = &[\n{list}];\n#[cfg(test)]\npub const COMPUTED_SITES: usize = {computed};\n");
    std::fs::write(Path::new(&std::env::var("OUT_DIR")?).join("traced.rs"), out)?;
    Ok(())
}
