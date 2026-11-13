//! PowergridManager (the point entity a save restores): heavy fuses in PowergridFuseBoxes →
//! `CurrentStage` (auto-saved sync var) and `On`, the stage pushed to the grid's IO entities,
//! the fuses' decay. Arithmetic: rsf_io::powergrid (docs/server/DEPLOYABLES.md § Powergrid).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_io::powergrid::{self as pg, GridConvars};

use super::{IoState, with_io};
use crate::deployable::ctx::{self, Args};
use crate::entity::{Networkable, Transform, sync_vars};
use crate::loot::LootInventory;

/// `StringPool.Get("assets/bundled/prefabs/system/powergrid_manager.prefab")`.
pub const MANAGER_PREFAB: u32 = 2_475_379_399;
pub const SERVER_TICK: &str = "PowergridManager.ServerTick";
pub const DETERIORATION_TICK: &str = "PowergridManager.ServerFuseDeteriorationTick";
const ON: i32 = crate::base::flags::ON;

#[derive(Resource, Debug, Default)]
pub struct Grid {
    pub conv: GridConvars,
    /// `PowergridStageConfig.stages[*].requiredFuses` (truth powergridstages.json).
    stages: Option<Vec<i32>>,
    manager: Option<Entity>,
    /// Ticked here, not by lockstep's restored invoke list.
    own_ticks: bool,
    previous_inserted: i32,
    has_ticked_once: bool,
    last_deterioration: f32,
    /// `fuseBoxes` with `GetMaxNoOfFuses`.
    boxes: Vec<(Entity, i32)>,
    /// `insertedFuses`: box, item uid.
    fuses: Vec<(Entity, u64)>,
    /// `stageChangeWorkQueue` restarted: it runs at the next `ServerMgr.Update`.
    queue_running: bool,
    /// Containers seen at the last box scan.
    inventories: usize,
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn current_stage(world: &World, m: Entity) -> i32 {
    sync_vars::bytes(world, m).and_then(|b| b.get(0..4)).map_or(0, |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_convars(world: &World) -> GridConvars {
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    let get = |n: &str| vars.and_then(|v| v.get(&format!("powergrid.{n}")));
    let f = |n: &str, d: f32| get(n).and_then(|s| s.parse().ok()).unwrap_or(d);
    let i = |n: &str, d: i32| get(n).and_then(|s| s.parse().ok()).unwrap_or(d);
    let d = GridConvars::default();
    GridConvars {
        enabled: get("enabled").and_then(crate::config::parse_bool).unwrap_or(d.enabled),
        simulate_fuses: i("simulatepowerplantfuses", d.simulate_fuses),
        fuse_lifespan: f("fuselifespanseconds", d.fuse_lifespan),
        full_decay_count: i("fusefulldecaycount", d.full_decay_count),
        slow_min: f("fuseslowdecayfractionmin", d.slow_min),
        slow_max: f("fuseslowdecayfractionmax", d.slow_max),
        low_pop: i("fusedecaylowpop", d.low_pop),
        high_pop: i("fusedecayhighpop", d.high_pop),
        low_pop_scale: f("fusedecaylowpopscale", d.low_pop_scale),
        base_output: i("powerlinebasepoweroutput", d.base_output),
        max_output: i("powerlinemaxpoweroutput", d.max_output),
    }
}

fn load_stages(world: &World) -> Option<Vec<i32>> {
    let dir = world.get_resource::<crate::config::ServerConfig>()?.truth.clone();
    let text = std::fs::read_to_string(dir.join("powergridstages.json")).ok();
    let v: Option<serde_json::Value> = text.and_then(|t| serde_json::from_str(&t).ok());
    let stages = v.as_ref().and_then(|v| v.get("requiredFuses")?.as_array().map(|a| a.iter().filter_map(|x| x.as_i64().map(|x| x as i32)).collect()));
    if stages.is_none() {
        tracing::warn!("powergrid: no powergridstages.json in the truth dir — the grid stays at stage 0");
    }
    stages
}

/// The fuse items of a box that pass its filter, in slot order.
fn box_fuses(world: &World, e: Entity) -> Vec<u64> {
    let Some(c) = world.get::<LootInventory>(e).map(|c| &c.0) else { return Vec::new() };
    let mut v: Vec<(i32, u64)> = c.items.iter().filter(|i| c.allowed_items.contains(&i.itemid)).map(|i| (i.position, i.uid)).collect();
    v.sort_unstable();
    v.into_iter().map(|(_, uid)| uid).collect()
}

/// port: PowergridManager.ServerInit + PostServerLoad (Server_RestoreFuseInsertionOrder) — the
/// restored manager, the fuse boxes' ServerInit registration and their loaded fuses in the
/// saved `fuseItemIds` order (the rest after, as loaded).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let mut q = world.query::<(Entity, &Networkable)>();
    let manager = q.iter(world).find(|(_, n)| n.prefab_id == MANAGER_PREFAB).map(|(e, _)| e);
    let mut boxes: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
    boxes.sort_unstable();
    boxes.retain(|&(_, e)| ctx::is(world, e, "PowergridFuseBox"));
    let mut g = Grid { conv: read_convars(world), stages: load_stages(world), manager, ..Default::default() };
    for &(_, e) in &boxes {
        let max = world.get::<LootInventory>(e).map_or(0, |c| c.0.capacity);
        g.boxes.push((e, max));
        g.fuses.extend(box_fuses(world, e).into_iter().map(|uid| (e, uid)));
    }
    let order: Vec<u64> = manager
        .and_then(|m| world.get::<crate::entity::saved::Restored>(m))
        .and_then(|r| r.0.powergrid_manager.as_ref().map(|p| p.fuse_item_ids.iter().map(|i| i.0).collect()))
        .unwrap_or_default();
    let mut ordered: Vec<(Entity, u64)> = order.iter().filter_map(|&uid| g.fuses.iter().position(|f| f.1 == uid).map(|k| g.fuses.remove(k))).collect();
    ordered.append(&mut g.fuses);
    g.fuses = ordered;
    if let Some(m) = manager {
        g.own_ticks = !crate::entity::invoke_handler::is_invoking(world, m, SERVER_TICK);
        g.last_deterioration = crate::determinism::start::time(world);
    }
    world.insert_resource(g);
    set_graph_state(world);
}

/// `powergrid.enabled` with a manager (rsf_io's `conv.powergrid`) and the powerline energy.
fn set_graph_state(world: &mut World) {
    let Some(g) = world.get_resource::<Grid>() else { return };
    let on = g.manager.is_some() && g.conv.enabled;
    let sockets: i32 = g.boxes.iter().map(|b| b.1).sum();
    let energy = if g.manager.is_some() && g.stages.is_some() { pg::powerline_energy(g.fuses.len(), sockets, &g.conv) } else { 0 };
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        s.io.conv.powergrid = on;
        s.io.world.powerline_energy = energy;
    }
}

/// Per frame, first in `ServerMgr.Update`: fuses players moved (OnItemAddedOrRemoved), the
/// convars, then the stage-change work queue (every entity in one frame: vanilla's budget is
/// wall time).
pub fn frame(world: &mut World) {
    let Some(mut g) = world.remove_resource::<Grid>() else { return };
    g.conv = read_convars(world);
    let mut q = world.query::<(Entity, &Networkable, &LootInventory)>();
    let n = q.iter(world).count();
    if n != g.inventories {
        // a fuse box's ServerInit (Server_AddPowergridFuseBox): rescan when containers come or go
        g.inventories = n;
        let mut new: Vec<(u64, Entity, i32)> = q.iter(world).filter(|(e, ..)| !g.boxes.iter().any(|b| b.0 == *e)).map(|(e, net, c)| (net.id.0, e, c.0.capacity)).collect();
        new.sort_unstable_by_key(|x| x.0);
        g.boxes.extend(new.into_iter().filter(|&(_, e, _)| ctx::is(world, e, "PowergridFuseBox")).map(|(_, e, c)| (e, c)));
    }
    g.boxes.retain(|&(e, _)| world.get_entity(e).is_ok());
    g.fuses.retain(|&(e, uid)| box_fuses(world, e).contains(&uid));
    for &(e, _) in &g.boxes {
        for uid in box_fuses(world, e) {
            if !g.fuses.iter().any(|f| f.1 == uid) {
                g.fuses.push((e, uid));
            }
        }
    }
    let run = std::mem::take(&mut g.queue_running);
    let stage = g.manager.map_or(0, |m| current_stage(world, m));
    world.insert_resource(g);
    set_graph_state(world);
    if run {
        run_stage_queue(world, stage);
    }
}

/// port: PowergridStageChangeWorkQueue.RunList — the powergrid entities by distance to the power
/// plant (none on the small map: the origin), each told the stage.
#[crate::probe::hit]
fn run_stage_queue(world: &mut World, stage: i32) {
    let plant = power_plant_position(world);
    let mut ents: Vec<(f32, u64)> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .values()
            .filter(|n| is_grid_entity(&n.kind))
            .filter_map(|n| {
                let p = world.get::<Transform>(*s.ents.get(&n.id)?)?.position;
                let d = [p.x - plant[0], p.y - plant[1], p.z - plant[2]];
                Some((d[0] * d[0] + d[1] * d[1] + d[2] * d[2], n.id))
            })
            .collect()
    };
    ents.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, id) in ents {
        with_io(world, |io| stage_changed(io, id, stage));
    }
}

/// port: PowergridManager.GetPowerPlantPosition — the mean of the power plant monuments' map
/// positions (their MonumentInfo sits on the prefab root), else the origin.
#[crate::probe::hit]
fn power_plant_position(world: &World) -> [f32; 3] {
    let Some(info) = world.get_resource::<crate::world::WorldInfo>() else { return [0.0; 3] };
    let id = world.resource::<crate::truth::StringPool>().get(POWER_PLANT);
    let at: Vec<[f32; 3]> = info.prefabs.iter().filter(|p| p.id == id).map(|p| [p.position.x, p.position.y, p.position.z]).collect();
    match at.len() {
        0 => [0.0; 3],
        1 => at[0],
        n => {
            let s = at.iter().fold([0.0f32; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
            [s[0] / n as f32, s[1] / n as f32, s[2] / n as f32]
        }
    }
}

const POWER_PLANT: &str = "assets/bundled/prefabs/autospawn/monument/large/powerplant_1.prefab";

/// `IPowergridEntity.Server_ShouldConnectToPowergrid` among the ported IO kinds.
fn is_grid_entity(k: &Kind) -> bool {
    matches!(k, Kind::Generator(g) if g.required_powergrid_stage > 0) || matches!(k, Kind::PowergridAccess { .. })
}

fn stage_changed(io: &mut rsf_io::graph::Io, id: u64, stage: i32) {
    match io.n(id).kind {
        Kind::Generator(_) => rsf_io::switches::generator_powergrid_stage_changed(io, id, stage),
        Kind::PowergridAccess { .. } => rsf_io::monument::access_stage_changed(io, id, stage),
        _ => {}
    }
}

/// port: PowergridManager.Server_AddPowergridEntity's live notify — a grid entity spawned while
/// the manager runs gets the current stage at once.
#[crate::probe::hit]
pub fn on_spawned(world: &mut World, id: u64) {
    let Some(m) = world.get_resource::<Grid>().and_then(|g| g.manager) else { return };
    if world.resource::<IoState>().io.nodes.get(&id).is_some_and(|n| is_grid_entity(&n.kind)) {
        let stage = current_stage(world, m);
        with_io(world, |io| stage_changed(io, id, stage));
    }
}

/// port: PowergridManager.ServerTick — a changed fuse count re-derives the stage; a new stage
/// sets `CurrentStage` and `On`, restarts the work queue and tells the fuse boxes.
#[crate::probe::hit]
pub fn server_tick(world: &mut World) {
    let Some(mut g) = world.remove_resource::<Grid>() else { return };
    let (Some(m), true) = (g.manager, g.conv.enabled) else {
        world.insert_resource(g);
        return;
    };
    let n = pg::inserted_fuses(g.fuses.len(), &g.conv);
    let mut changed = None;
    if n != g.previous_inserted || !g.has_ticked_once {
        g.previous_inserted = n;
        let stage = pg::calculate_current_stage(g.stages.as_deref().unwrap_or(&[]), g.fuses.len(), &g.conv);
        if current_stage(world, m) != stage || !g.has_ticked_once {
            g.queue_running = true;
            changed = Some((stage, g.boxes.iter().map(|b| b.0).collect::<Vec<_>>()));
        }
    }
    g.has_ticked_once = true;
    world.insert_resource(g);
    let Some((stage, boxes)) = changed else { return };
    if let Some(b) = sync_vars::bytes_mut(world, m).filter(|b| b.len() >= 4)
        && b[0..4] != stage.to_le_bytes()
    {
        b[0..4].copy_from_slice(&stage.to_le_bytes());
        sync_vars::queue(world, m, 0, layout);
    }
    if ctx::has(world, m, ON) != (stage > 0) {
        ctx::set_local(world, m, ON, stage > 0);
        let f = ctx::flags(world, m);
        crate::guns::broadcast::send_flags(world, m, f);
    }
    for b in boxes {
        ctx::rpc_group(world, b, "ClientRPC_OnPowergridStageChanged", Args::new().i32(stage));
    }
}

/// Unlocked runs: ServerTick every frame and the decay tick every second (no jitter).
pub fn late_update(world: &mut World) {
    let Some(g) = world.get_resource::<Grid>().filter(|g| g.own_ticks) else { return };
    let due = crate::determinism::start::time(world) - g.last_deterioration >= 1.0;
    server_tick(world);
    if due {
        super::grid_decay::deterioration_tick(world);
    }
}

/// The decay tick's inputs: the inserted fuses (box, uid), the last tick's time, the convars.
pub(super) type Tick = (Vec<(Entity, u64)>, f32, GridConvars);

/// For the decay tick, the time moved on to `now`.
pub(super) fn take_tick(world: &mut World, now: f32) -> Option<Tick> {
    let mut g = world.get_resource_mut::<Grid>()?;
    g.manager?;
    let last = std::mem::replace(&mut g.last_deterioration, now);
    Some((g.fuses.clone(), last, g.conv))
}
