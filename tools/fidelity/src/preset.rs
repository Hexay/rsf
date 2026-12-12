//! Presets (`data/fidelity/presets.toml`): per tier, the client convars the real client must
//! carry and how rsf-game renders. Tier meanings: docs/client/FIDELITY.md § Tiers.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub description: String,
    /// `convar = value` the real client must have; empty map = take the user's settings as-is.
    #[serde(default)]
    pub client: BTreeMap<String, String>,
    #[serde(default)]
    pub game: GameSettings,
}

/// What rsf-game switches for this tier.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GameSettings {
    /// MSAA sample count (1 = off).
    #[serde(default = "one")]
    pub msaa: u32,
    /// Bevy tonemapping; false renders without it.
    #[serde(default = "yes")]
    pub tonemapping: bool,
    /// Post-processing (bloom, SSAO); none exists in rsf-game yet: true is warned about, ignored.
    #[serde(default)]
    pub post: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            msaa: 1,
            tonemapping: true,
            post: false,
        }
    }
}

fn one() -> u32 {
    1
}

fn yes() -> bool {
    true
}

pub type Presets = BTreeMap<String, Preset>;

pub fn parse(text: &str) -> Result<Presets, String> {
    let p: Presets = toml::from_str(text).map_err(|e| e.to_string())?;
    for (name, preset) in &p {
        if ![1, 2, 4, 8].contains(&preset.game.msaa) {
            return Err(format!("{name}: msaa must be 1, 2, 4 or 8"));
        }
    }
    Ok(p)
}

pub fn load(path: &Path) -> Result<Presets, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The named preset, or an error listing the known ones.
pub fn pick<'a>(presets: &'a Presets, name: &str) -> Result<&'a Preset, String> {
    presets.get(name).ok_or_else(|| {
        let known: Vec<&str> = presets.keys().map(String::as_str).collect();
        format!("no preset {name} (have {})", known.join(", "))
    })
}

/// The preset's client convars as RustClient launch arguments (`+convar value …`), and the ones a
/// command line cannot carry: Facepunch's `CommandLine` takes any token starting with `-`/`+` as
/// a new switch, so `+graphics.dlss -1` would run `graphics.dlss 1`. Those go in the F1 console.
pub fn launch_args(p: &Preset) -> (String, Vec<(&str, &str)>) {
    let (sendable, rest): (Vec<_>, Vec<_>) = p
        .client
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .partition(|(_, v)| !v.starts_with(['-', '+']));
    let args = sendable.iter().map(|(k, v)| format!("+{k} {v}"));
    (args.collect::<Vec<_>>().join(" "), rest)
}

/// F1 console lines that take a client from preset `from` to `to` (convars `to` sets differently).
pub fn switch_lines<'a>(from: &Preset, to: &'a Preset) -> Vec<(&'a str, &'a str)> {
    to.client
        .iter()
        .filter(|(k, v)| from.client.get(*k) != Some(*v))
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_switch_and_launch_args() -> Result<(), String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fidelity/presets.toml");
        let p = load(&path)?;
        let (t1, t2) = (pick(&p, "tier1")?, pick(&p, "tier2")?);
        let lines: Vec<String> = switch_lines(t1, t2)
            .iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect();
        assert_eq!(
            lines,
            [
                "effects.ao True",
                "effects.bloom True",
                "effects.shafts True",
                "effects.sharpen True",
                "effects.vignet True"
            ]
        );
        let (args, rest) = launch_args(t1);
        assert!(
            args.contains("+effects.antialiasing 0 ") && args.contains("+effects.sharpen False")
        );
        assert!(!args.contains("dlss -1"));
        assert_eq!(rest, [("graphics.dlss", "-1")]);
        Ok(())
    }

    #[test]
    fn checked_in_presets_parse() -> Result<(), String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fidelity/presets.toml");
        let p = load(&path)?;
        let t1 = pick(&p, "tier1")?;
        assert_eq!(
            t1.client.get("effects.bloom").map(String::as_str),
            Some("False")
        );
        assert!(!t1.game.post);
        assert!(pick(&p, "tier3")?.client.is_empty());
        assert!(pick(&p, "nope").is_err());
        Ok(())
    }
}
