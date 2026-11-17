//! `rsf-client bot …` flags (BOTFARM.md "Bot CLI").

use std::path::PathBuf;
use std::time::Duration;

use super::shared::BotConfig;

pub const USAGE: &str = "usage: rsf-client bot --server 127.0.0.1:PORT [--bots N] [--groups G] [--scenario auto|reach|gaps|<template>] \
[--seed S] [--surface surface.json] [--coverage coverage.json] [--auth dev|loopback|steam] \
[--duration SECS] [--out DIR] [--truth out/truth/<build>] [--map F.map] [--explore 0.15] [--rally x,z] \
[--rallies rallies.json] [--script steps.txt] [--id-base N] [-v]\n\
templates: box_loot lock_box try_lock craft melee shoot duel_revive sleep loot_sleeper deploy_pickup";

fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("not a number: {s}"))
}

/// Parses the flags after `bot`; returns the config and whether `-v` was given.
pub fn parse(mut it: impl Iterator<Item = String>) -> Result<(BotConfig, bool), String> {
    let mut server = None;
    let mut cfg = BotConfig {
        server: "127.0.0.1:28015".parse().map_err(|_| USAGE)?,
        bots: 1,
        groups: 1,
        scenario: "auto".into(),
        seed: 1,
        surface: Some(PathBuf::from("data/surface/26139947/surface.json")),
        coverage: None,
        auth: "dev".into(),
        duration: Duration::from_secs(120),
        out: None,
        truth: PathBuf::from("out/truth/26139947"),
        map: None,
        explore: 0.15,
        rally: None,
        rallies: None,
        script: None,
        god: false,
        id_base: 0,
    };
    let mut verbose = false;
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--server" => server = Some(val()?),
            "--bots" => cfg.bots = num(&val()?)?,
            "--groups" => cfg.groups = num(&val()?)?,
            "--rallies" => cfg.rallies = Some(val()?.into()),
            "--script" => cfg.script = Some(val()?.into()),
            "--scenario" => cfg.scenario = val()?,
            "--seed" => cfg.seed = num(&val()?)?,
            "--surface" => cfg.surface = Some(val()?.into()),
            "--coverage" => cfg.coverage = Some(val()?.into()),
            "--auth" => cfg.auth = val()?,
            "--duration" => cfg.duration = Duration::from_secs_f32(num(&val()?)?),
            "--out" => cfg.out = Some(val()?.into()),
            "--truth" => cfg.truth = val()?.into(),
            "--map" => cfg.map = Some(val()?.into()),
            "--explore" => cfg.explore = num(&val()?)?,
            "--id-base" => cfg.id_base = num(&val()?)?,
            "--rally" => {
                let v = val()?;
                let (x, z) = v.split_once(',').ok_or(format!("--rally wants x,z: {v}"))?;
                cfg.rally = Some((num(x)?, num(z)?));
            }
            "-v" => verbose = true,
            other => return Err(format!("unknown flag {other}\n{USAGE}")),
        }
    }
    if let Some(s) = server {
        cfg.server = crate::target::resolve_target(&s).map_err(|e| e.to_string())?;
    }
    if !["auto", "reach", "gaps"].contains(&cfg.scenario.as_str()) && super::templates::Template::by_name(&cfg.scenario).is_none() {
        return Err(format!("unknown scenario {}\n{USAGE}", cfg.scenario));
    }
    if cfg.groups == 0 {
        return Err("--groups must be at least 1".into());
    }
    if cfg.auth == "steam" && cfg.total() > 1 {
        return Err("--auth steam has one identity: use --bots 1".into());
    }
    Ok((cfg, verbose))
}
