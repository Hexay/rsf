//! `check` (scene file), `settings` (client.cfg checklist and rsf-game mapping) and `client-args`
//! (a preset as RustClient launch arguments / F1 lines).

use super::Args;
use fidelity::clientcfg::{self, Mapping};
use fidelity::preset;
use fidelity::scenes::SceneFile;
use std::fmt::Write as _;
use std::path::Path;

pub fn check(a: &Args) -> Result<u8, String> {
    a.only(&[])?;
    let f = SceneFile::load(Path::new(a.pos(0, "scenes file")?))?;
    println!(
        "run: map {}, preset {}, fov {}, {}x{}, signals {}",
        f.run.map,
        f.run.preset,
        f.run.fov,
        f.run.width,
        f.run.height,
        f.run.signal_file.display()
    );
    for s in f.resolve() {
        println!(
            "{}: pos {:?} yaw {} pitch {} time {} date {:?} settle {} ms, {} weather, {} masks",
            s.name,
            s.pos,
            s.yaw,
            s.pitch,
            s.time,
            s.date,
            s.settle_ms,
            s.weather.len(),
            s.masks.len()
        );
    }
    Ok(0)
}

fn scene_preset<'a>(
    presets: &'a preset::Presets,
    scenes: &str,
) -> Result<&'a preset::Preset, String> {
    preset::pick(presets, &SceneFile::load(Path::new(scenes))?.run.preset)
}

/// `client-args <scenes> [--from <scenes>] [--presets P]`: without `--from`, line 1 = the scene
/// file's preset as RustClient launch arguments, further lines = `convar value` F1 lines the
/// command line cannot carry (`preset::launch_args`); with `--from`, only the F1 lines switching
/// from that file's preset.
pub fn client_args(a: &Args) -> Result<u8, String> {
    a.only(&["from", "presets"])?;
    let presets = preset::load(Path::new(a.or("presets", "data/fidelity/presets.toml")))?;
    let to = scene_preset(&presets, a.pos(0, "scenes file")?)?;
    let lines = match a.get("from") {
        Some(from) => preset::switch_lines(scene_preset(&presets, from)?, to),
        None => {
            let (args, rest) = preset::launch_args(to);
            println!("{args}");
            rest
        }
    };
    for (k, v) in lines {
        println!("{k} {v}");
    }
    Ok(0)
}

pub fn settings(a: &Args) -> Result<u8, String> {
    a.only(&["cfg", "presets", "tier", "out"])?;
    let f = SceneFile::load(Path::new(a.pos(0, "scenes file")?))?;
    let presets = preset::load(Path::new(a.or("presets", "data/fidelity/presets.toml")))?;
    let tier = a.get("tier").unwrap_or(&f.run.preset).to_string();
    let p = preset::pick(&presets, &tier)?;
    let cfg_path = a.or("cfg", clientcfg::DEFAULT_CFG);
    let cfg = clientcfg::load(Path::new(cfg_path))?;
    let checks = clientcfg::checklist(&cfg, p, &f.run);
    let mut md = format!(
        "# Fidelity checklist: {tier}\n\n{}\n\nFrom `{cfg_path}`. Type each CHANGE line into the \
         client's F1 console (none is server-settable). `graphics.hud` is never saved, so set it \
         every session.\n\n| convar | want | have | |\n|---|---|---|---|\n",
        p.description
    );
    for c in &checks {
        let have = c.have.as_deref().unwrap_or("(not in cfg)");
        let state = if c.ok() { "ok" } else { "CHANGE" };
        let _ = writeln!(md, "| {} | {} | {have} | {state} |", c.convar, c.want);
    }
    md.push_str("\nF1 console lines:\n\n```\n");
    for c in checks.iter().filter(|c| !c.ok()) {
        let _ = writeln!(md, "{} {}", c.convar, c.want);
    }
    let _ = write!(
        md,
        "```\n\nAlso: windowed or borderless at {}x{} client area, empty hands (no held item), \
         no input once the director starts.\n\n## client.cfg -> rsf-game\n\n| convar | value | rsf-game |\n|---|---|---|\n",
        f.run.width, f.run.height
    );
    let mut unmapped = 0;
    for (k, v, m) in clientcfg::mapping(&cfg) {
        let what = match m {
            Some(Mapping::Flag(flag)) => format!("`{flag}`"),
            Some(Mapping::Fixed(note)) => note.to_string(),
            None => {
                unmapped += 1;
                "UNMAPPED".to_string()
            }
        };
        let _ = writeln!(md, "| {k} | {v} | {what} |");
    }
    let _ = writeln!(
        md,
        "\n{unmapped} rendering convars have no rsf-game equivalent yet."
    );
    if p.game.post {
        md.push_str("\nNote: this preset wants post-processing in rsf-game, which has none yet.\n");
    }
    print!("{md}");
    if let Some(out) = a.get("out") {
        let out = Path::new(out);
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(out, &md).map_err(|e| format!("{}: {e}", out.display()))?;
        eprintln!("checklist written to {}", out.display());
    }
    Ok(0)
}
