//! `rdc export|trigger`: runs tools/fidelity/rdc/*.py inside qrenderdoc's embedded Python (the
//! only place RenderDoc's `renderdoc` module ships on Windows), passing inputs through the
//! environment, waits, and prints the script's log. docs/client/FIDELITY.md § RenderDoc.

use super::Args;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_QRENDERDOC: &str = r"C:\Program Files\RenderDoc\qrenderdoc.exe";
const SCRIPTS: &str = "tools/fidelity/rdc";

fn qrenderdoc(a: &Args) -> PathBuf {
    a.get("qrenderdoc")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("RENDERDOC_DIR").map(|d| Path::new(&d).join("qrenderdoc.exe")))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_QRENDERDOC))
}

fn abs(p: &Path) -> String {
    std::path::absolute(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .display()
        .to_string()
}

/// Runs one script with `env`; prints `log` afterwards; the script's exit code.
fn run_script(a: &Args, script: &str, env: &[(&str, String)], log: &Path) -> Result<u8, String> {
    let exe = qrenderdoc(a);
    let tools = abs(Path::new(SCRIPTS));
    let mut cmd = Command::new(&exe);
    cmd.arg("--python").arg(Path::new(&tools).join(script));
    cmd.env("RDC_TOOLS", &tools);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let status = cmd.status().map_err(|e| {
        format!(
            "{}: {e} (install RenderDoc or pass --qrenderdoc)",
            exe.display()
        )
    })?;
    match std::fs::read_to_string(log) {
        Ok(text) => print!("{text}"),
        Err(e) => eprintln!("{}: {e}", log.display()),
    }
    Ok(status.code().map_or(2, |c| c.clamp(0, 255) as u8))
}

pub fn rdc(a: &Args) -> Result<u8, String> {
    a.only(&[
        "out",
        "draws",
        "targets",
        "signals",
        "timeout",
        "connect-timeout",
        "qrenderdoc",
    ])?;
    match a.pos(0, "rdc subcommand (export|trigger)")? {
        "export" => {
            let cap = Path::new(a.pos(1, "capture .rdc")?);
            let out = a
                .get("out")
                .map_or_else(|| cap.with_extension(""), PathBuf::from);
            let env = [
                ("RDC_FILE", abs(cap)),
                ("RDC_OUT", abs(&out)),
                ("RDC_DRAWS", a.or("draws", "").to_string()),
                ("RDC_TARGETS", a.or("targets", "main").to_string()),
            ];
            run_script(a, "export.py", &env, &out.join("export.log"))
        }
        "trigger" => {
            let out = PathBuf::from(a.or("out", "out/fidelity/rdc"));
            let env = [
                (
                    "RDC_SIGNALS",
                    abs(Path::new(a.or("signals", "out/fidelity/signal.jsonl"))),
                ),
                ("RDC_OUT", abs(&out)),
                ("RDC_TIMEOUT_S", a.or("timeout", "900").to_string()),
                ("RDC_CONNECT_S", a.or("connect-timeout", "60").to_string()),
            ];
            run_script(a, "trigger.py", &env, &out.join("trigger.log"))
        }
        other => Err(format!("unknown rdc subcommand {other} (export|trigger)")),
    }
}
