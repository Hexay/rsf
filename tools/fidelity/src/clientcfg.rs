//! The real client's `cfg/client.cfg` (read-only): the preset checklist and the convar -> rsf-game
//! mapping. Nothing here is server-settable (see data/fidelity/presets.toml's header).

use crate::preset::Preset;
use crate::scenes::Run;
use std::collections::BTreeMap;
use std::path::Path;

/// Where Steam installs the client by default.
pub const DEFAULT_CFG: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Rust\cfg\client.cfg";

/// Rendering convar groups worth mapping.
const RENDER_PREFIXES: &[&str] = &[
    "effects.",
    "graphics.",
    "grass.",
    "terrain.",
    "water.",
    "tree.",
    "mesh.",
    "particle.",
    "decor.",
    "sss.",
    "reflection.",
];

/// How rsf-game covers a client convar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapping {
    /// The rsf-game flag that takes the value.
    Flag(&'static str),
    /// rsf-game behaves one fixed way; the note says which.
    Fixed(&'static str),
}

const MAPPED: &[(&str, Mapping)] = &[
    ("graphics.fov", Mapping::Flag("--fov (scene file run.fov)")),
    (
        "graphics.lodbias",
        Mapping::Flag("--lod-bias (default: this cfg)"),
    ),
    (
        "mesh.quality",
        Mapping::Flag("--mesh-quality (default: this cfg)"),
    ),
    (
        "tree.quality",
        Mapping::Flag("--tree-quality (default: this cfg)"),
    ),
    (
        "effects.antialiasing",
        Mapping::Fixed("MSAA from the preset's game.msaa"),
    ),
    ("effects.ao", Mapping::Fixed("off: no SSAO")),
    ("effects.bloom", Mapping::Fixed("off: no bloom")),
    ("effects.lensdirt", Mapping::Fixed("off: not implemented")),
    ("effects.motionblur", Mapping::Fixed("off: not implemented")),
    ("effects.shafts", Mapping::Fixed("off: not implemented")),
    ("effects.sharpen", Mapping::Fixed("off: not implemented")),
    ("effects.vignet", Mapping::Fixed("off: not implemented")),
    (
        "effects.hurtoverlay",
        Mapping::Fixed("off: no damage overlay"),
    ),
    ("graphics.dof", Mapping::Fixed("off: not implemented")),
    (
        "graphics.renderscale",
        Mapping::Fixed("1: native resolution"),
    ),
    ("graphics.dlss", Mapping::Fixed("off")),
    ("graphics.dlaa", Mapping::Fixed("off")),
    (
        "graphics.shadowmode",
        Mapping::Fixed("sun shadows, 4 cascades to 600 m"),
    ),
    (
        "graphics.drawdistance",
        Mapping::Fixed("far plane 8000 m; map prefabs within --world-radius"),
    ),
    ("graphics.vsync", Mapping::Fixed("off (AutoNoVsync)")),
];

pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with("//") || l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
            Some((
                k.to_ascii_lowercase(),
                v.trim().trim_matches('"').to_string(),
            ))
        })
        .collect()
}

pub fn load(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(parse(&text))
}

/// Booleans by truth, numbers by value, the rest case-insensitively.
pub fn same_value(a: &str, b: &str) -> bool {
    let truth = |s: &str| match s.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    };
    if let (Some(x), Some(y)) = (truth(a), truth(b)) {
        return x == y;
    }
    if let (Ok(x), Ok(y)) = (a.parse::<f64>(), b.parse::<f64>()) {
        return (x - y).abs() < 1e-6;
    }
    a.eq_ignore_ascii_case(b)
}

/// One required setting and whether the cfg already has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub convar: String,
    pub want: String,
    pub have: Option<String>,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.have
            .as_deref()
            .is_some_and(|h| same_value(h, &self.want))
    }
}

/// The preset's convars plus the run's FOV, against the cfg. `graphics.hud` is never saved to
/// the cfg, so it is always listed (unknown).
pub fn checklist(cfg: &BTreeMap<String, String>, preset: &Preset, run: &Run) -> Vec<Check> {
    let mut want: BTreeMap<String, String> = preset.client.clone();
    want.insert("graphics.fov".into(), format!("{}", run.fov));
    let mut out: Vec<Check> = want
        .into_iter()
        .map(|(convar, want)| Check {
            have: cfg.get(&convar).cloned(),
            convar,
            want,
        })
        .collect();
    out.push(Check {
        convar: "graphics.hud".into(),
        want: "False".into(),
        have: None,
    });
    out
}

/// Every rendering convar in the cfg with its rsf-game mapping (None = unmapped).
pub fn mapping(cfg: &BTreeMap<String, String>) -> Vec<(String, String, Option<Mapping>)> {
    cfg.iter()
        .filter(|(k, _)| RENDER_PREFIXES.iter().any(|p| k.starts_with(p)))
        .map(|(k, v)| {
            let m = MAPPED.iter().find(|(name, _)| name == k).map(|(_, m)| *m);
            (k.clone(), v.clone(), m)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::GameSettings;

    #[test]
    fn checklist_and_mapping() -> Result<(), String> {
        let cfg = parse(
            "effects.bloom False\ngraphics.fov \"90\"\nwater.quality 1\n// x\nfps.limit 240\n",
        );
        let preset = Preset {
            description: String::new(),
            client: [("effects.bloom".to_string(), "false".to_string())].into(),
            game: GameSettings::default(),
        };
        let run = crate::scenes::SceneFile::parse(
            "[run]\nmap='m'\npreset='tier1'\nfov=75\nwidth=1\nheight=1\nsignal_file='s'\n\
             [[scene]]\nname='a'\npos=[0,0]\nyaw=0\n",
        )?
        .run;
        let c = checklist(&cfg, &preset, &run);
        let get = |n: &str| c.iter().find(|x| x.convar == n).cloned();
        assert!(get("effects.bloom").is_some_and(|x| x.ok()));
        assert!(get("graphics.fov").is_some_and(|x| !x.ok() && x.have.as_deref() == Some("90")));
        assert!(get("graphics.hud").is_some_and(|x| x.have.is_none()));
        let m = mapping(&cfg);
        assert_eq!(m.len(), 3, "fps.limit is not a rendering convar");
        assert!(
            m.iter()
                .any(|(k, _, m)| k == "water.quality" && m.is_none())
        );
        assert!(same_value("75", "75.0") && same_value("TRUE", "true") && !same_value("1", "0"));
        Ok(())
    }
}
