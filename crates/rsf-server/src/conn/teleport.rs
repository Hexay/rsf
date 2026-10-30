//! Admin teleport commands (`ConVar.Global.teleport*`); each ends in `BasePlayer.Teleport`
//! ([`crate::entity::antihack::teleport`]). Not ported: the team, marker, death, mission, grid,
//! boat and owned/authed-item variants, and `teleportpos`'s `--topofbase`/`--underground`.

use bevy_ecs::prelude::*;

use crate::console_args::Args;
use crate::entity::player::{Player, flags, life};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::math::Vec3;

/// `None`: `sub` is not a teleport command. `Some(reply)` otherwise ("" = no reply).
pub fn run(world: &mut World, caller: Entity, sub: &str, line: &str) -> Option<String> {
    let args = Args::parse(line);
    if let Some(p) = world.get::<Player>(caller) {
        tracing::debug!(target: "rsf_server::tpdbg", "{sub} {line}: caller life {} flags {:#x} [player {}]", p.lifestate, p.flags, world.get::<Networkable>(caller).map_or(0, |n| n.id.0));
    }
    let reply = match sub {
        "teleport" => teleport(world, caller, &args),
        "teleport2me" => teleport2me(world, caller, &args),
        "teleporteveryone2me" => to_me(world, caller, true, true),
        "teleportsleepers2me" => to_me(world, caller, true, false),
        "teleportnonsleepers2me" => to_me(world, caller, false, true),
        "teleportany" => teleportany(world, caller, &args),
        "teleport2nearest" => teleport2nearest(world, caller, &args),
        "teleport2entityid" => teleport2entityid(world, caller, &args),
        "teleportpos" => teleportpos(world, caller, line),
        "teleportlos" => teleportlos(world, caller, &args),
        _ => return None,
    };
    Some(reply.unwrap_or_default())
}

fn alive(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some_and(|p| p.lifestate == life::ALIVE)
}

fn position(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position)
}

fn move_to(world: &mut World, e: Entity, to: Vec3) {
    tracing::debug!(target: "rsf_server::tpdbg", "teleportpos {},{},{} alive true [player Some({})]", to.x, to.y, to.z, world.get::<Networkable>(e).map_or(0, |n| n.id.0));
    crate::entity::antihack::teleport(world, e, to);
}

/// port: ArgEx.GetPlayerOrSleeperOrBot — a u32 names a bot (there are none), else
/// `GetPlayerOrSleeper`.
fn player_arg(world: &mut World, args: &Args, i: usize) -> Option<Entity> {
    let s = args.0.get(i)?;
    if s.parse::<u32>().is_ok() {
        return None;
    }
    crate::admin::find_awake_or_sleeping(world, s)
}

/// port: ConVar.Global.teleport — `a b` moves player a to b; `a` moves the caller to a.
fn teleport(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    let (who, to) = if args.0.len() >= 2 {
        (player_arg(world, args, 0)?, player_arg(world, args, 1))
    } else {
        (caller, player_arg(world, args, 0))
    };
    if alive(world, who)
        && let Some(to) = to.filter(|&t| alive(world, t))
    {
        let pos = position(world, to);
        move_to(world, who, pos);
    }
    None
}

/// port: ConVar.Global.teleport2me
fn teleport2me(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    let Some(target) = player_arg(world, args, 0) else {
        return Some("Player or bot not found".into());
    };
    if !alive(world, target) {
        return Some("Target is not alive".into());
    }
    if alive(world, caller) {
        let pos = position(world, caller);
        move_to(world, target, pos);
    }
    None
}

/// port: ConVar.Global.TeleportPlayersToMe (no team filter): every other alive player of
/// `allPlayerList`, asleep or awake as asked.
fn to_me(world: &mut World, caller: Entity, sleepers: bool, awake: bool) -> Option<String> {
    if !alive(world, caller) {
        return None;
    }
    let mut all = crate::admin::active_players(world);
    all.extend(crate::admin::sleeping_players(world));
    let pos = position(world, caller);
    for e in all {
        let Some(p) = world.get::<Player>(e) else { continue };
        let pick = if p.has(flags::SLEEPING) { sleepers } else { awake };
        if e != caller && p.lifestate == life::ALIVE && pick {
            move_to(world, e, pos);
        }
    }
    None
}

/// port: BaseEntity.Util.FindTargets — players by name/SteamID part (or `!alive`, `!sleeping`),
/// other entities by short prefab name part, in net id order.
fn find_targets(world: &mut World, filter: &str, players_only: bool) -> Vec<Entity> {
    let mut q = world.query::<(Entity, &Networkable, Option<&Player>)>();
    let pool = world.resource::<crate::truth::StringPool>();
    let lower = filter.to_lowercase();
    let mut out: Vec<(u64, Entity)> = q
        .iter(world)
        .filter(|(_, n, p)| match p {
            Some(p) => match filter {
                "" => true,
                "!alive" => p.lifestate == life::ALIVE,
                "!sleeping" => p.has(flags::SLEEPING),
                f if f.starts_with('!') => true,
                f => p.name.to_lowercase().contains(&lower) || p.userid.to_string().contains(f),
            },
            None => !players_only && !filter.is_empty() && short_name(pool.name(n.prefab_id)).contains(filter),
        })
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    out.sort_unstable();
    out.into_iter().map(|(_, e)| e).collect()
}

fn short_name(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".prefab").unwrap_or(file)
}

/// port: ConVar.Global.teleportany / BasePlayer.Teleport(string, bool) — a random match.
fn teleportany(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    if !alive(world, caller) {
        return None;
    }
    let found = find_targets(world, args.get(0), false);
    if !found.is_empty() {
        let i = crate::rand::range_int(world, "teleportany", 0, found.len() as i32) as usize;
        let pos = position(world, found[i.min(found.len() - 1)]);
        move_to(world, caller, pos);
    }
    None
}

/// port: ConVar.Global.teleport2nearest / BasePlayer.TeleportToNearestTargetEntity — the
/// `index`th closest match, clamped to the list.
fn teleport2nearest(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    if !alive(world, caller) {
        return None;
    }
    let c = position(world, caller);
    let mut found: Vec<(f32, Vec3)> = find_targets(world, args.get(0), false)
        .into_iter()
        .map(|e| position(world, e))
        .map(|p| ((p.x - c.x).powi(2) + (p.y - c.y).powi(2) + (p.z - c.z).powi(2), p))
        .collect();
    if found.is_empty() {
        return None;
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let i = args.int(1, 0).clamp(0, found.len() as i32 - 1) as usize;
    move_to(world, caller, found[i].1);
    None
}

/// port: ConVar.Global.teleport2entityid
fn teleport2entityid(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    if !alive(world, caller) {
        return None;
    }
    let id = args.uint64(0, 0);
    let target = world.resource::<NetIndex>().0.get(&NetId(id)).copied();
    let Some(t) = target else {
        return Some(format!("No entity found with id {id}"));
    };
    let pos = position(world, t);
    let prefab = world.get::<Networkable>(t).map_or(0, |n| n.prefab_id);
    let name = short_name(world.resource::<crate::truth::StringPool>().name(prefab)).to_owned();
    move_to(world, caller, pos);
    Some(format!("Teleporting to {name} at ({:.2}, {:.2}, {:.2})", pos.x, pos.y, pos.z))
}

/// port: ConVar.Global.teleportpos — `x,y,z` (quotes and ", " allowed); a malformed position is
/// the origin (`ToVector3`).
fn teleportpos(world: &mut World, caller: Entity, line: &str) -> Option<String> {
    if alive(world, caller) {
        let [x, y, z] = crate::console_args::to_vector3(line.replace(", ", ",").trim().trim_matches('"'));
        move_to(world, caller, Vec3::new(x, y, z));
    }
    None
}

/// `teleportlos`'s raycast layers (Global.cs).
const LOS_MASK: i32 = 1_218_652_417;

/// port: ConVar.Global.teleportlos — along the head ray to its first hit within `arg0` (1000) m,
/// else that far along it.
fn teleportlos(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    if !alive(world, caller) {
        return None;
    }
    let max = args.int(0, 1000) as f32;
    let origin = crate::entity::bounds::eyes_position(world, caller);
    let dir = crate::combat::player::body_forward(world, caller);
    let filter = rsf_physics::QueryFilter::mask(LOS_MASK);
    let hit = world.resource::<crate::physics::Physics>().world.raycast(origin, dir, max, &filter);
    let to = hit.map_or(origin + dir * max, |h| origin + dir * h.distance);
    move_to(world, caller, to.into());
    None
}
