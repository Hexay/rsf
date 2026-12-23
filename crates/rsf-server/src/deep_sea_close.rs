//! `DeepSeaManager.CloseDeepSea` / `CloseDeepSeaAsync` (docs/server/EVENTS.md § Deep sea): not
//! Open, Busy, the portals and billboards gone, three `KillAllEntitiesAsync` passes (one kill
//! per frame), then the closed timer re-rolled. `deepsea.close`, `deepsea.settimetowipe`.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::base::flags::{BUSY, OPEN, RESERVED1};
use crate::deep_sea_open::{Content, Opening, ServerRhibs};
use crate::deployable::ctx;

/// `CloseDeepSeaAsync`'s `KillAllEntitiesAsync` passes.
const PASSES: u8 = 3;

/// `CloseDeepSeaAsync` in progress: its pass, the pass's entities left, the frame of the last kill.
#[derive(Component, Debug)]
pub struct Closing {
    pass: u8,
    queue: VecDeque<Entity>,
    after: u64,
}

#[crate::probe::hit]
/// port: DeepSeaManager.CloseDeepSea — the coroutine runs to its first wait at once.
pub fn close(world: &mut World, e: Entity, force: bool) {
    if !force && !ctx::has(world, e, OPEN) {
        return;
    }
    // StopAllCoroutines
    world.entity_mut(e).remove::<(Opening, Closing)>();
    ctx::set_local(world, e, OPEN, false);
    ctx::set_local(world, e, RESERVED1, false);
    ctx::update(world, e);
    ctx::set_local(world, e, BUSY, true);
    crate::deep_sea::set_time_to_wipe(world, e, 0.0);
    crate::deep_sea_life::kill_all_billboards(world);
    crate::deep_sea_portals::deactivate_all_entrance_portals(world);
    crate::deep_sea_portals::kill_exit_portal(world);
    crate::deep_sea_rad::destroy_rad_volumes(world, e);
    world.entity_mut(e).remove::<crate::deep_sea_life::OpenState>();
    let queue = kill_list(world);
    resume(world, e, Closing { pass: 0, queue, after: 0 });
}

fn is_player(world: &World, x: Entity) -> bool {
    ctx::is(world, x, "BasePlayer")
}

#[crate::probe::hit]
/// port: DeepSeaManager.GetAllDeepSeaEntities(HashSet<BaseEntity>,bool) — `skipParented`: the islands, ghost ships,
/// floating cities and RHIBs, the `DeepSeaGroup`'s members, the global and limbo groups' inside
/// `DeepSeaBounds` (supply planes and drops), then the deep sea layer's cells (`ForEachGroup(5)`),
/// each group's members in join order; unparented, not the manager or the portals. Then
/// KillAllEntitiesAsync's players ([`clear_player`]).
fn kill_list(world: &mut World) -> VecDeque<Entity> {
    use crate::entity::visibility::{DEEP_SEA_GROUP, GLOBAL_GROUP, LIMBO_GROUP, VisibilityGrid};
    let mut lists = world.get_resource::<Content>().map(|c| [&c.0[1], &c.0[2], &c.0[0]].into_iter().flatten().copied().collect::<Vec<_>>()).unwrap_or_default();
    lists.extend(world.get_resource::<ServerRhibs>().map(|r| r.0.clone()).unwrap_or_default());
    let groups = world.resource::<crate::entity::groups::Groups>();
    let index = &world.resource::<crate::entity::NetIndex>().0;
    let cells = world.get_resource::<VisibilityGrid>().map(|v| v.deep_sea_cells(groups.ids())).unwrap_or_default();
    let ents = |g: &[u32]| g.iter().flat_map(|&g| groups.members(g)).filter_map(|id| index.get(id).copied()).collect::<Vec<Entity>>();
    let (sea, globals, grid) = (ents(&[DEEP_SEA_GROUP]), ents(&[GLOBAL_GROUP, LIMBO_GROUP]), ents(&cells));
    let inside = crate::deep_sea::is_entity_inside_deep_sea;
    let mut all: Vec<Entity> = lists;
    let tagged = sea.into_iter().map(|x| (x, false)).chain(globals.into_iter().map(|x| (x, true))).chain(grid.into_iter().map(|x| (x, false)));
    for (x, check_inside) in tagged {
        let parented = crate::entity::bounds::parent_entity(world, x).is_some() || crate::vehicle::mount::parent_seat(world, x).is_some();
        let skip = all.contains(&x) || (check_inside && !inside(world, x)) || parented;
        if !skip && !ctx::is(world, x, "DeepSeaManager") && !ctx::is(world, x, "DeepSeaPortal") {
            all.push(x);
        }
    }
    let (players, others): (Vec<Entity>, Vec<Entity>) = all.into_iter().partition(|&x| is_player(world, x));
    let manager = crate::deep_sea::instance(world);
    for p in players {
        clear_player(world, manager, p);
    }
    others.into()
}

/// KillAllEntitiesAsync's player branch: a living NPC is killed; a real player is hurt for 1000
/// Radiation and, still alive, told to clear its shore data.
fn clear_player(world: &mut World, manager: Option<Entity>, p: Entity) {
    if world.get_entity(p).is_err() || crate::combat::state::is_dead(world, p) {
        return;
    }
    if ctx::is(world, p, "NPCPlayer") {
        return crate::entity::kill::kill(world, p);
    }
    crate::combat::hurt_call::hurt_amount(world, p, 1000.0, crate::combat::damage::RADIATION, None, true);
    if let Some(m) = manager
        && world.get_entity(p).is_ok()
        && !crate::combat::state::is_dead(world, p)
    {
        ctx::rpc_player(world, m, p, "CLIENT_ClearDeepSeaShoreData", ctx::Args::new());
    }
}

/// Runs the coroutine to its next frame, or to its end.
fn resume(world: &mut World, e: Entity, mut c: Closing) {
    loop {
        while let Some(x) = c.queue.pop_front() {
            if world.get_entity(x).is_err() || world.get::<crate::entity::Networkable>(x).is_none() {
                continue;
            }
            tracing::debug!(target: "rsf_server::deep_sea", "close pass {}: kill {} {}", c.pass, ctx::net_id(world, x), crate::guns::verify::short_name(world, x));
            crate::entity::kill::kill(world, x);
            c.after = world.resource::<crate::sim::SimTime>().frame;
            world.entity_mut(e).insert(c);
            return;
        }
        // the pass's end: the Server* lists cleared
        world.insert_resource(Content::default());
        world.insert_resource(ServerRhibs::default());
        c.pass += 1;
        if c.pass == PASSES {
            break;
        }
        c.queue = kill_list(world);
    }
    closed(world, e);
}

#[crate::probe::hit]
/// port: DeepSeaManager.CloseDeepSeaAsync after the passes — ClearDeepSeaTerrainData's height
/// reset, BoatAICoordination.WipeCoordination, `foodTollPaid` cleared, ResetTimeToNextOpening, not Busy. TODO:
/// the players' fog (`ServerClearFog`: no fog-of-war state).
fn closed(world: &mut World, e: Entity) {
    crate::deep_sea_terrain::reset_to_floor(world);
    crate::spawn_group::boat_ai::coordination::wipe_coordination(world);
    crate::deep_sea_sync::clear_toll(world, e);
    let (min, max) = crate::deep_sea::WIPE_COOLDOWN;
    let v = crate::rand::range(world, "DeepSeaManager.ResetTimeToNextOpening", min, max.max(min));
    crate::deep_sea::set_next_opening(world, e, v);
    ctx::set_local(world, e, BUSY, false);
}

/// Mid-frame (`yield return null` resumes after Update): the closing's next kill.
pub fn mid_frame(world: &mut World, e: Entity) {
    let frame = world.resource::<crate::sim::SimTime>().frame;
    if world.get::<Closing>(e).is_some_and(|c| frame > c.after)
        && let Some(c) = world.entity_mut(e).take::<Closing>()
    {
        resume(world, e, c);
    }
}

/// `deepsea.close`
pub fn close_command(world: &mut World, _arg: &crate::console::Arg) -> String {
    let Some(e) = crate::deep_sea::instance(world) else { return "Deep sea not active, run deepsea.createdeepsea first".into() };
    if ctx::has(world, e, BUSY) {
        return "Deep sea is busy (opening or closing)".into();
    }
    if !ctx::has(world, e, OPEN) {
        return "Deep sea already closed".into();
    }
    close(world, e, false);
    "Closing deep sea...".into()
}

/// `deepsea.settimetowipe`
pub fn set_time_to_wipe_command(world: &mut World, arg: &crate::console::Arg) -> String {
    let Some(e) = crate::deep_sea::instance(world) else { return String::new() };
    let v = arg.args.float(0, 0.0);
    crate::deep_sea::set_time_to_wipe(world, e, v);
    format!("Time to wipe set to {} seconds", rsf_vectors::cs_format::single(v))
}
