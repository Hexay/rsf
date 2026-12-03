//! The player world check's scenario members (docs/server/NPCS.md § Player world check): the clock
//! calls on a held weapon and a player, and `rsf.dumpplayer` as tools/tap ScenarioPlayers.cs logs it.

use bevy_ecs::prelude::*;

use crate::entity::player::{Player, flags};

/// Every `rsf.dumpplayer`'s lines (after `plw `), for the world check.
#[derive(Resource, Debug, Default)]
pub struct PlayerDumps(pub Vec<Vec<String>>);

fn b(f: f32) -> String {
    format!("0x{:08x}", f.to_bits())
}

fn cs(v: bool) -> String {
    (if v { "True" } else { "False" }).into()
}

/// `rsf.call` on a player or a held weapon: the reply after `-> ` (empty for a void call).
pub(super) fn call(world: &mut World, e: Entity, method: &str, args: &[String]) -> Option<String> {
    let num = || args.first().and_then(|a| a.parse::<f32>().ok());
    Some(match method {
        "StartAttackCooldown" => {
            let owner = crate::entity::held_port::get_owner_player(world, e);
            crate::entity::attack::start_attack_cooldown(world, e, owner, num()?);
            String::new()
        }
        "StartReloadCooldown" => {
            crate::guns::projectile_port::start_reload_cooldown(world, e, num()?);
            String::new()
        }
        "HasAttackCooldown" => cs(crate::entity::attack::has_attack_cooldown(world, e)),
        "HasReloadCooldown" => cs(crate::guns::reload::has_reload_cooldown(world, e)),
        "StartSleeping" if world.get::<Player>(e).is_some() => {
            crate::entity::respawn::start_sleeping(world, e);
            String::new()
        }
        "BecomeWounded" if world.get::<Player>(e).is_some() => {
            crate::combat::wounded::become_wounded(world, e, None);
            String::new()
        }
        _ => return None,
    })
}

/// Logs one dump (and keeps it in [`PlayerDumps`] when present); the number of entities dumped.
pub fn dump(world: &mut World) -> usize {
    let real = crate::sim::realtime(world);
    let mut lines = vec![format!("t {} {} {}", b(crate::determinism::start::time(world)), b(real), b(real))];
    let mut tags: Vec<(String, Entity)> = world.resource::<super::Scenario>().tags.iter().map(|(t, &e)| (t.clone(), e)).collect();
    tags.sort();
    for (tag, e) in tags.into_iter().filter(|&(_, e)| world.get_entity(e).is_ok()) {
        if let Some(p) = world.get::<Player>(e) {
            let fall = if p.has(flags::SERVER_FALL) { p.fall.map_or("-".into(), |f| b(f.last())) } else { "-".into() };
            let sleep = world.get::<crate::entity::sleep_time::SleepStart>(e).map_or(-1.0, |s| s.0);
            let wound = world.get::<crate::combat::state::CombatState>(e).and_then(|c| c.wounding.started).unwrap_or(f32::NEG_INFINITY);
            lines.push(format!("{tag} P {} {} {} {fall}", p.flags, b(sleep), b(wound)));
        } else if let Some(a) = world.get::<crate::entity::attack::AttackCooldown>(e).copied().or_else(|| crate::guns::magazine::weapon_fields(world, e).map(|_| Default::default())) {
            let reload = match crate::guns::magazine::weapon_fields(world, e) {
                Some(_) => {
                    let r = world.get::<crate::guns::reload::ReloadState>(e).copied().unwrap_or_default();
                    format!("{} {}", b(r.next_reload_time), b(r.start_reload_time))
                }
                None => "- -".into(),
            };
            lines.push(format!("{tag} A {} {reload}", b(a.next_attack_time)));
        }
    }
    for l in &lines {
        tracing::info!("[rsf-tap] plw {l}");
    }
    let n = lines.len() - 1;
    if let Some(mut d) = world.get_resource_mut::<PlayerDumps>() {
        d.0.push(lines);
    }
    n
}
