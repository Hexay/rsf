//! `oracle spec <out.json> [name…]`: data/oracle/*.toml (or the named ones) as the one JSON array
//! the truth mod's OracleRunner reads from RSF_ORACLE_IN (tools/oracle-run.sh).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(n) => {
            eprintln!("oracle spec: {n} oracles");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("oracle: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<usize, String> {
    let [cmd, out, names @ ..] = args else {
        return Err("usage: oracle spec <out.json> [name…]".into());
    };
    if cmd != "spec" {
        return Err(format!("unknown command {cmd}"));
    }
    let dir = rsf_vectors::oracle::config_dir();
    let mut files: Vec<_> = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
    files.sort();
    let mut specs = Vec::new();
    for p in files {
        let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_owned();
        if !names.is_empty() && !names.contains(&name) {
            continue;
        }
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let table: toml::Table = text.parse().map_err(|e| format!("{}: {e}", p.display()))?;
        let mut v = serde_json::to_value(table).map_err(|e| e.to_string())?;
        v["name"] = name.into();
        specs.push(v);
    }
    if specs.is_empty() {
        return Err("no oracle tomls matched".into());
    }
    std::fs::write(out, serde_json::to_string_pretty(&specs).map_err(|e| e.to_string())?).map_err(|e| format!("{out}: {e}"))?;
    Ok(specs.len())
}
