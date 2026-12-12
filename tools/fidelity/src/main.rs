//! `fidelity`: see [`USAGE`] and docs/client/FIDELITY.md.

mod cli;

use std::process::ExitCode;

const USAGE: &str = "\
usage:
  fidelity check <scenes.toml>
  fidelity settings <scenes.toml> [--cfg <client.cfg>] [--presets data/fidelity/presets.toml]
                    [--tier <preset>] [--out <checklist.md>]
  fidelity client-args <scenes.toml> [--from <scenes.toml>] [--presets data/fidelity/presets.toml]
  fidelity windows
  fidelity grab <out.png> --title <title> [--class <class>] [--method printwindow|screen]
  fidelity capture <scenes.toml> --run <dir> [--as vanilla] [--title Rust] [--class UnityWndClass]
                   [--method printwindow|screen] [--fov <deg> | --cfg <client.cfg>]
  fidelity compare <scenes.toml> <run-dir> [--reference vanilla] [--ours ours]
                   [--allow data/fidelity-allow.toml] [--report compare]
                   [--reference-fov <deg>] [--ours-fov <deg>]
  fidelity rdc export <capture.rdc> [--out <dir>] [--draws <eid,top:N,instanced:N,consts:N,consts-blit:N>]
                   [--targets main|main+smaller|all]
  fidelity rdc trigger [--signals <signal.jsonl>] [--out <dir>] [--timeout <s>] [--connect-timeout <s>]
                   (both: [--qrenderdoc <qrenderdoc.exe>])
  fidelity passes <rdc-export-dir> <rsf-game-shot-dir> --scene <name>
                  [--map data/fidelity/passes.toml] [--out <dir>]
  fidelity drawmatch <export-dir>/<scene> <ours-dump-dir> [--runtime <runtime.json>] [--out <dir>]
  fidelity statediff <a.json> <b.json> [--allow data/fidelity/state-allow.toml]
                     [--tol rel=1e-3,abs=1e-5] [--out <dir>]
exit: 0 ok, 1 a scene missed its thresholds (compare) / open differences (statediff), 2 bad input";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            let usage_error = ["help", "no command", "unknown", "missing", "--"]
                .iter()
                .any(|p| e.starts_with(p));
            if usage_error {
                eprintln!("fidelity: {e}\n{USAGE}");
            } else {
                eprintln!("fidelity: {e}");
            }
            ExitCode::from(2)
        }
    }
}
