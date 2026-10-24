//! `passes <vanilla-export> <ours-shot-dir> --scene <name>`: per-pass diff (`crate::passes`).

use super::Args;
use fidelity::passes::{self, PassMap, Sides};
use std::path::{Path, PathBuf};

pub fn passes(a: &Args) -> Result<u8, String> {
    a.only(&["scene", "map", "out"])?;
    let vanilla = Path::new(a.pos(0, "vanilla export directory (rdc export output)")?);
    let shots = Path::new(a.pos(1, "rsf-game --shot-dir of a --dump-passes run")?);
    let scene = a.get("scene").ok_or("--scene <name> is required")?;
    let map = PassMap::load(Path::new(a.or("map", "data/fidelity/passes.toml")))?;
    let out = a
        .get("out")
        .map_or_else(|| vanilla.join("passdiff"), PathBuf::from);
    let ours = shots.join("passes").join(scene);
    let sides = Sides {
        vanilla,
        ours: &ours,
        ours_frame: shots.join(format!("{scene}.png")),
        out: &out,
    };
    let results = passes::run(&map, &sides)?;
    for r in &results {
        let what = match r.status {
            "compared" => format!(
                "ssim {:.3} edge {:.3}{}",
                r.ssim,
                r.edge_f1,
                r.exposure_ev
                    .map_or(String::new(), |e| format!(" exposure {e:+.2} EV"))
            ),
            _ => r.note.clone(),
        };
        println!("{:<20} {:<10} {}", r.name, r.status, what);
    }
    let title = format!("Pass diff: {} vs {}", vanilla.display(), ours.display());
    passes::write_reports(&out, &title, &results)?;
    println!("-> {}", out.join("report.md").display());
    Ok(0)
}
