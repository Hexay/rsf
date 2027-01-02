//! `ConsoleSystem` variables (`[ServerVar]` fields) run from a client's console: get and set by
//! full name with vanilla's reply line. Values start at `<rsf.truth>/convars.json`'s `current`
//! (vanilla's live values at extraction; 509 of 509 the botfarm queried equal them). Most are not
//! read by the server: a set only changes the reply, except the ones forwarded in [`apply`].

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::convar_index::{ServerIndex, auto_correct_tags};
use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Int,
    Float,
    Bool,
    Text,
}

#[derive(Debug, Clone)]
pub(super) struct ConVar {
    pub(super) value: String,
    pub(super) kind: Kind,
    /// `ServerAdmin`: what an admin source may run.
    pub(super) admin: bool,
    /// `RconOnly`: refused to a connection or a command block (`Arg.HasPermission`).
    rcon_only: bool,
    /// `Saved`: written to serverauto.cfg.
    pub(super) saved: bool,
    replicated: bool,
    /// `Command.Default`, else the field's own initial value.
    pub(super) default: String,
    /// The C# field, `Class.field` (`ConVar.Server.x` for the ConVar classes).
    pub(super) source: String,
}

/// `ConsoleSystem.Index` variables by lowercase full name, a [`ConsoleVars::stamp`] and the name lookup.
#[derive(Resource, Debug, Clone, Default)]
pub struct ConsoleVars(pub(super) HashMap<String, ConVar>, u64, Arc<ServerIndex>);

fn next_stamp() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl ConsoleVars {
    /// convars.json: `[{fullName, current, type, flags, variable}]`; commands are skipped.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            full_name: String,
            current: Option<String>,
            #[serde(rename = "type", default)]
            ty: String,
            flags: Vec<String>,
            variable: bool,
            #[serde(default)]
            source: Option<String>,
            #[serde(default)]
            default_value: Option<String>,
            #[serde(default)]
            default_override: Option<String>,
        }
        let raw: Vec<Raw> = serde_json::from_str(json).map_err(|e| format!("convars.json: {e}"))?;
        let has = |r: &Raw, f: &str| r.flags.iter().any(|x| x == f);
        let index = ServerIndex::new(
            raw.iter()
                .filter(|r| has(r, "ServerAdmin") || has(r, "ServerUser"))
                .map(|r| (r.full_name.as_str(), r.source.as_deref().unwrap_or_default())),
        );
        Ok(Self(
            raw.into_iter()
                .filter(|r| r.variable)
                .map(|r| {
                    let kind = match r.ty.as_str() {
                        "Int32" => Kind::Int,
                        "Single" => Kind::Float,
                        "Boolean" => Kind::Bool,
                        _ => Kind::Text,
                    };
                    let (admin, rcon_only) = (has(&r, "ServerAdmin"), has(&r, "RconOnly"));
                    let source = r.source.clone().unwrap_or_default();
                    let (saved, replicated) = (has(&r, "Saved"), has(&r, "Replicated"));
                    let default = r.default_override.or(r.default_value).unwrap_or_default();
                    let value = r.current.unwrap_or_default();
                    let v = ConVar { value, kind, admin, rcon_only, saved, replicated, default, source };
                    (r.full_name.to_lowercase(), v)
                })
                .collect(),
            next_stamp(),
            Arc::new(index),
        ))
    }

    pub fn index(&self) -> &ServerIndex {
        &self.2
    }

    /// `Command.Replicated`: a startup argument for one goes to the (absent) client side and sets nothing.
    pub fn is_replicated(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|v| v.replicated)
    }

    /// `name`'s `SetOveride` of `raw` read back.
    /// TODO(exact): the other setters that change their value (server.era, env.nightlight_*).
    fn coerce(&self, name: &str, kind: Kind, raw: &str) -> String {
        match name {
            "server.tags" => auto_correct_tags(raw, self.get("server.pve").is_some_and(to_bool)),
            "player.tickrate_sv" | "player.tickrate_cl" => crate::console_args::to_int(raw).clamp(16, 128).to_string(),
            "blackjackmachine.maxbet" => crate::console_args::to_int(raw).clamp(25, 1_000_000).to_string(),
            _ => parse(kind, raw),
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(|v| v.value.as_str())
    }

    /// Equal stamps, equal values: every change takes a process-unique stamp (for per-frame
    /// readers that cache what they parsed).
    pub fn stamp(&self) -> u64 {
        self.1
    }

    /// The full name of the variable backed by C# field `source` (`BoomBox.BacktrackLength`).
    pub fn name_of_source(&self, source: &str) -> Option<&str> {
        self.0.iter().find(|(_, v)| v.source == source).map(|(k, _)| k.as_str())
    }

    /// Variable `name`'s value typed by its kind: a number, a bool, else the text.
    pub fn json(&self, name: &str) -> Option<serde_json::Value> {
        let v = self.0.get(name)?;
        Some(match v.kind {
            Kind::Int => v.value.parse::<i64>().map_or(serde_json::Value::Null, Into::into),
            Kind::Float => rsf_vectors::cs_parse::single(&v.value).map_or(serde_json::Value::Null, |f| f64::from(f).into()),
            Kind::Bool => to_bool(&v.value).into(),
            Kind::Text => v.value.clone().into(),
        })
    }

    /// The server's own `Command.Set` (no reply, no permission check); unknown names are ignored.
    pub fn set(&mut self, name: &str, raw: &str) {
        let Some(kind) = self.0.get(name).map(|v| v.kind) else { return };
        let value = self.coerce(name, kind, raw);
        if let Some(v) = self.0.get_mut(name) {
            v.value = value;
            self.1 = next_stamp();
        }
    }
}

/// port: ConsoleSystem.Internal — a variable's run: `None` when `name` is no variable this
/// source may run (`Arg.HasPermission`: `ServerAdmin` for an admin source, `RconOnly` not from a
/// connection or a command block: `rcon_restricted`), else the reply `name: "value"` after a set
/// (`Command.Set(GetString(0))`). The decompile's "changed from" branch compares the value read
/// after the call with itself, so it never fires.
#[crate::probe::hit]
pub fn run(world: &mut World, name: &str, args: &str, admin: bool, rcon_restricted: bool) -> Option<String> {
    let var = world.get_resource::<ConsoleVars>()?.0.get(name)?.clone();
    if !(var.admin && admin) || (var.rcon_only && rcon_restricted) {
        return None;
    }
    let args = crate::console_args::Args::parse(args);
    let value = shown(world, name, args.0.first().map(String::as_str))?;
    Some(format!("{name}: {}", quote_safe(&value)))
}

/// [`get_or_set`] as `GetOveride` prints it (what a reply or a plugin's `ConVar.String` sees).
pub fn shown(world: &mut World, name: &str, set: Option<&str>) -> Option<String> {
    let kind = world.get_resource::<ConsoleVars>()?.0.get(name)?.kind;
    get_or_set(world, name, set).map(|v| display(kind, &v))
}

/// A stored value's `ToString()`: a float as Mono's G7 (`cs_format`), the rest as stored.
pub fn display(kind: Kind, value: &str) -> String {
    match (kind, value.parse::<f32>()) {
        (Kind::Float, Ok(f)) => rsf_vectors::cs_format::single(f),
        _ => value.to_owned(),
    }
}

/// A variable's value after `Command.Set(set)` when given (parsed as its type, applied live);
/// `None` for an unknown name. No permission check: the server's and plugins' own sets.
pub fn get_or_set(world: &mut World, name: &str, set: Option<&str>) -> Option<String> {
    let var = world.get_resource::<ConsoleVars>()?.0.get(name)?.clone();
    let Some(raw) = set else { return Some(var.value) };
    let v = world.resource::<ConsoleVars>().coerce(name, var.kind, raw);
    apply(world, name, &v);
    {
        let mut vars = world.resource_mut::<ConsoleVars>();
        vars.0.get_mut(name)?.value = v.clone();
        vars.1 = next_stamp();
    }
    let (before, after) = (display(var.kind, &var.value), display(var.kind, &v));
    if before != after {
        super::replicated::on_replicated_var_changed(world, name, &after);
    }
    Some(v)
}

/// The generated `SetOveride`: the string parsed as the field's type, kept exact (a float's
/// `GetOveride` text is [`display`]).
pub fn parse(kind: Kind, raw: &str) -> String {
    use crate::console_args::{to_float, to_int};
    match kind {
        Kind::Int => to_int(raw).to_string(),
        Kind::Float => to_float(raw).to_string(),
        Kind::Bool => if to_bool(raw) { "True" } else { "False" }.to_owned(),
        Kind::Text => raw.to_owned(),
    }
}

/// A float `[ServerVar]` field's live value; `def` when ours has no value for it.
pub fn float(world: &World, name: &str, def: f32) -> f32 {
    world.get_resource::<ConsoleVars>().and_then(|v| v.get(name)).and_then(rsf_vectors::cs_parse::single).unwrap_or(def)
}

/// An int `[ServerVar]` field's live value; `def` when ours has no value for it.
pub fn int(world: &World, name: &str, def: i32) -> i32 {
    world.get_resource::<ConsoleVars>().and_then(|v| v.get(name)).map_or(def, crate::console_args::to_int)
}

/// A bool `[ServerVar]` field's live value; `def` when ours has no value for it.
pub fn flag(world: &World, name: &str, def: bool) -> bool {
    world.get_resource::<ConsoleVars>().and_then(|v| v.get(name)).filter(|s| !s.is_empty()).map_or(def, to_bool)
}

/// port: StringExtensions.ToBool(StringView)
#[crate::probe::hit]
pub(crate) fn to_bool(s: &str) -> bool {
    s == "1" || ["true", "t", "yes", "y"].iter().any(|t| s.trim().eq_ignore_ascii_case(t))
}

/// port: StringExtensions.QuoteSafe — `"…"` with `"` escaped and a trailing `\` doubled.
#[crate::probe::hit]
pub fn quote_safe(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.replace('\n', "").chars() {
        if ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    if out.ends_with('\\') {
        out.push('\\');
    }
    out.push('"');
    out
}

/// The variables the server reads live (the same groups `ServerConfig` takes at startup).
pub(super) fn apply(world: &mut World, name: &str, value: &str) {
    if crate::events::heli::Convars::set(world, name, value)
        || crate::events::cargo::Convars::set(world, name, value)
        || crate::spawn_group::puzzle_tick::Convars::set(world, name, value)
        || crate::loot::hackable::set_convar(world, name, value)
        || crate::populate::plugin::set_population_convar(world, name, value)
        || crate::populate::sidings::set_wagons_per_engine(world, name, value)
        || crate::io::treatment_cmd::set_convar(world, name, value)
        || crate::clans::set_convar(world, name, value)
    {
        return;
    }
    if name == "env.time" {
        if let (Ok(h), Some(mut c)) = (value.parse(), world.get_resource_mut::<crate::metabolism::tod::TodClock>()) {
            c.set_hour(h);
        }
        return;
    }
    if crate::farming::FarmConvars::owns(name) {
        if let Some(mut c) = world.get_resource_mut::<crate::farming::FarmConvars>()
            && let Err(e) = c.set(name, value)
        {
            tracing::debug!("{name} {value}: {e}");
        }
        return;
    }
    let Some(mut cfg) = world.get_resource_mut::<crate::config::ServerConfig>() else {
        return;
    };
    let r = if crate::stability::StabilityConvars::owns(name) {
        cfg.stability.set(name, value)
    } else if crate::building::convars::DecayConvars::owns(name) {
        cfg.decay.set(name, value)
    } else if crate::privilege::UpkeepConvars::owns(name) {
        cfg.upkeep.set(name, value)
    } else if crate::occlusion::OcclusionConvars::owns(name) {
        cfg.occlusion.set(name, value)
    } else if crate::conn::auth::AuthConvars::owns(name) {
        cfg.auth.set(name, value)
    } else {
        Ok(())
    };
    if let Err(e) = r {
        tracing::debug!("{name} {value}: {e}");
    }
}
