//! `attrib`: per-class error attribution of a run directory (`fidelity::attrib`).

use super::Args;
use fidelity::attrib::{AttribDirs, attribute, markdown, table};
use fidelity::pair::FovOverrides;
use fidelity::scenes::SceneFile;
use std::path::Path;

pub fn attrib(a: &Args) -> Result<u8, String> {
    a.only(&[
        "reference",
        "ours",
        "passes",
        "out",
        "far-m",
        "reference-fov",
        "ours-fov",
        "scenes",
    ])?;
    let num = |k: &str| -> Result<Option<f64>, String> {
        a.get(k)
            .map(|v| v.parse().map_err(|_| format!("--{k}: not a number: {v}")))
            .transpose()
    };
    let fovs = FovOverrides {
        reference: num("reference-fov")?,
        ours: num("ours-fov")?,
    };
    let far_m = num("far-m")?.unwrap_or(300.0) as f32;
    let f = SceneFile::load(Path::new(a.pos(0, "scenes file")?))?;
    let root = Path::new(a.pos(1, "run directory")?);
    let ours = root.join(a.or("ours", "ours"));
    let dirs = AttribDirs {
        reference: root.join(a.or("reference", "vanilla")),
        passes: a
            .get("passes")
            .map_or_else(|| ours.join("passes"), Into::into),
        out: a.get("out").map_or_else(|| root.join("attrib"), Into::into),
        ours,
    };
    let only: Option<Vec<&str>> = a
        .get("scenes")
        .map(|s| s.split(',').map(str::trim).collect());
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    for s in f.resolve() {
        if only.as_ref().is_some_and(|o| !o.contains(&s.name.as_str())) {
            continue;
        }
        if !dirs.reference.join(format!("{}.png", s.name)).exists() {
            continue;
        }
        match attribute(&dirs, &s, f64::from(f.run.fov), &fovs, far_m) {
            Ok(r) => {
                println!("{}", table(&r));
                done.push(r);
            }
            Err(e) => {
                println!("{}: not attributed: {e}", s.name);
                failed.push(e);
            }
        }
    }
    let md = markdown(
        &format!("Error attribution ({})", root.display()),
        &done,
        &failed,
    );
    let write = |name: &str, text: String| {
        let p = dirs.out.join(name);
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
    };
    std::fs::create_dir_all(&dirs.out).map_err(|e| format!("{}: {e}", dirs.out.display()))?;
    write("attrib.md", md)?;
    write(
        "attrib.json",
        serde_json::to_string_pretty(&done).map_err(|e| e.to_string())?,
    )?;
    println!("report: {}", dirs.out.join("attrib.md").display());
    Ok(u8::from(done.is_empty()))
}
