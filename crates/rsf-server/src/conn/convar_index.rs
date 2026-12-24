//! `ConsoleSystem.Index` over the truth's convars.json: vanilla's name lookup, the variables' values
//! before the world exists, and serverauto.cfg's text.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::World;

use super::convars::{ConsoleVars, apply, display, parse, quote_safe};

/// `Index.Server`: every variable and command a server source can name.
#[derive(Debug, Clone, Default)]
pub struct ServerIndex {
    /// `Dict`'s keys, lowercase.
    names: HashSet<String>,
    /// `GlobalDict`: bare name → full name, the first in `ConsoleGen.All`'s order.
    globals: HashMap<String, String>,
}

/// `ConsoleGen.All`'s order: by class, then C# member, both without case. Holds for every saved variable
/// and every bare name of 26139947.
pub type GenOrder = (String, String);

pub fn gen_order(source: &str) -> GenOrder {
    let (class, member) = source.rsplit_once('.').unwrap_or(("", source));
    (class.to_lowercase(), member.to_lowercase())
}

impl ServerIndex {
    /// `entries`: each `Command.Server` one's full name and C# source.
    pub fn new<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> Self {
        let mut all: Vec<(GenOrder, String)> = entries.map(|(name, source)| (gen_order(source), name.to_lowercase())).collect();
        all.sort();
        let mut out = Self::default();
        for (_, full) in all {
            if let Some((parent, name)) = full.split_once('.')
                && parent != "global"
            {
                out.globals.entry(name.to_owned()).or_insert_with(|| full.clone());
            }
            out.names.insert(full);
        }
        out
    }

    /// port: ConsoleSystem.Index.Server.Find(StringView,bool) — the full name `name` (lowercase, with its
    /// parent) stands for; with `allow_global_fallback` a `global.x` that is no entry is any class's `x`.
    #[crate::probe::hit]
    pub fn find(&self, name: &str, allow_global_fallback: bool) -> Option<&str> {
        if let Some(n) = self.names.get(name) {
            return Some(n);
        }
        let bare = name.strip_prefix("global.").filter(|_| allow_global_fallback)?;
        self.globals.get(bare).map(String::as_str)
    }
}

/// The variables whose setter does nothing until the scene is loaded (`TOD_Sky`, `Climate` and
/// `ServerMgr` instances): a cfg line or a startup argument for one is lost in vanilla.
pub fn needs_scene(name: &str) -> bool {
    match name.split_once('.') {
        Some(("env", n)) => matches!(n, "progresstime" | "daylength" | "time" | "day" | "month" | "year"),
        Some(("weather", n)) => {
            !matches!(n, "wetness_rain" | "wetness_snow" | "rain_grace_period" | "rain_grace_active" | "ocean_time")
        }
        _ => name == "server.player_state_cache_size",
    }
}

impl ConsoleVars {
    /// `Index.Initialize` + `Index.Reset`: every variable at the value it has before the scene loads.
    pub fn at_boot(mut self) -> Self {
        for v in self.0.values_mut() {
            v.value = parse(v.kind, &v.default);
        }
        self
    }

    /// port: ConsoleSystem.SaveToConfigString — `bServer`: each saved `ServerAdmin` variable as `name "value"`.
    #[crate::probe::hit]
    pub fn save_to_config_string(&self) -> String {
        let mut saved: Vec<_> = self.0.iter().filter(|(_, v)| v.saved && v.admin).collect();
        saved.sort_by_cached_key(|(name, v)| (gen_order(&v.source), (*name).clone()));
        saved
            .into_iter()
            .map(|(name, v)| format!("{name} {}\n", quote_safe(&sanitize_config_value(&display(v.kind, &v.value)))))
            .collect()
    }
}

/// The boot's settings (`ServerConfig::convars`) into what holds its own copy, before the world loads.
pub fn apply_boot(world: &mut World) {
    let Some(cfg) = world.get_resource::<crate::config::ServerConfig>() else { return };
    let mut names: Vec<String> = cfg.convars.iter().map(|(k, _)| k.clone()).collect();
    names.sort_unstable();
    names.dedup();
    for name in names {
        let Some((kind, value)) = world.resource::<ConsoleVars>().0.get(&name).map(|v| (v.kind, v.value.clone())) else { continue };
        if crate::farming::FarmConvars::owns(&name) {
            world.init_resource::<crate::farming::FarmConvars>();
        }
        apply(world, &name, &value);
        super::replicated::on_replicated_var_changed(world, &name, &display(kind, &value));
    }
}

/// port: ConsoleSystem.SanitizeConfigValue — line breaks removed.
#[crate::probe::hit]
pub fn sanitize_config_value(value: &str) -> String {
    value.replace(['\r', '\n'], "")
}

/// port: ConVar.Server.AutoCorrectTags — the known tags among `value`'s, at most four, one of each group.
/// `pve` is only added while `server.pve` is off (vanilla's test, as written).
#[crate::probe::hit]
pub fn auto_correct_tags(value: &str, pve: bool) -> String {
    const GROUPS: [&[&str]; 13] = [
        &["monthly", "biweekly", "weekly"],
        &["vanilla", "hardcore", "softcore"],
        &["roleplay"],
        &["creative"],
        &["minigame"],
        &["training"],
        &["battlefield"],
        &["broyale"],
        &["builds"],
        &["NA", "SA", "EU", "WA", "EA", "OC", "AF"],
        &["tut"],
        &["premium"],
        &["pve"],
    ];
    let input: Vec<String> = value.split(',').map(|s| s.trim().to_lowercase()).collect();
    let mut out: Vec<&str> = Vec::new();
    for group in &GROUPS[..if pve { 12 } else { 13 }] {
        if out.len() < 4 {
            out.extend(group.iter().find(|t| input.contains(&t.to_lowercase())));
        }
    }
    out.join(",")
}
