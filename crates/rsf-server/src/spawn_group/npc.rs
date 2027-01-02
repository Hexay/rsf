//! ServerInit of what spawn groups spawn beyond `lifecycle::server_init`: an NPC player's draws and
//! invokes, an NPCDwelling's own groups. AI brains are not ported.

use bevy_ecs::prelude::*;

use super::spawn::spawn_initial;
use super::{Group, GroupSender, Live, SpawnGroups, action, loadout, tick};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key, invoke_randomized};
use crate::math::Vec3;
use crate::rand;
use crate::spawn::quat::Quat;
use crate::truth::PrefabInfo;

#[crate::probe::hit]
/// port: BaseEntity.ServerInit's ToggleNetworkPositionTick for a `syncPosition` prefab.
pub fn position_tick(world: &mut World, e: Entity, info: &PrefabInfo) {
    let Some((rate, _)) = info.position_tick.filter(|&(rate, fixed)| rate >= 0.0 && !fixed) else { return };
    let (method, initial, repeat, random) = crate::determinism::start_list::position_tick(rate);
    invoke_randomized(world, e, method, initial, repeat, random);
}

/// [`position_tick`] of a non-group spawn: BaseEntity.ServerInit's, before the type's own ServerInit.
pub fn position_tick_spawned(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    if let Some(info) = world.resource::<crate::truth::Prefabs>().get(prefab).cloned() {
        position_tick(world, e, &info);
    }
}

/// A non-group spawn's (`scenario`'s `rsf.spawn`) NPC half of [`super::spawn::create`].
pub fn server_init_spawned(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(info) = world.resource::<crate::truth::Prefabs>().get(prefab).cloned() else { return };
    if info.is("NPCPlayer") {
        server_init(world, e, prefab);
    } else if info.is("BaseNPC2") {
        gen2_init(world, e, prefab);
    }
}

#[crate::probe::hit]
/// port: BlackboardComponent.InitShared — `InvokeHandler.Instance.InvokeRepeating(CleanExpiredFacts, Random.value, 1)`
/// (a boot's are `start_list::blackboard_rows`). BaseEntity.Spawn runs InitShared before ServerInit: callers call it first.
// TODO(exact): vanilla's sender is the handler, so the repeat outlives the NPC; ours' ends with it
pub fn init_shared(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    if !world.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|i| i.is("BaseNPC2")) {
        return;
    }
    if world.get_resource::<loadout::NpcDefs>().and_then(|d| d.0.get(&prefab)).is_some_and(|d| d.blackboard) {
        let initial = rand::value(world, "BlackboardComponent.InitShared");
        if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
            let key = Key::named(e, crate::animal::brain::CLEAN_EXPIRED_FACTS);
            h.queue_add(InvokeAction { key, id: 0, initial, repeat: 1.0, random: 0.0 });
        } else if !crate::entity::invoke_lockstep::on_handler(world) {
            crate::entity::invoke::schedule_repeating(world, e, Invoke::CleanExpiredFacts, initial);
        }
    }
}

#[crate::probe::hit]
/// port: NpcShootingComponent.ServerInitPostNetworkGroupAssign of a Gen2 NPC: its gun.
pub fn gen2_init(world: &mut World, e: Entity, prefab: u32) {
    let Some(def) = world.get_resource::<loadout::NpcDefs>().and_then(|d| d.0.get(&prefab)).cloned() else { return };
    if let Some(gun) = &def.weapon {
        crate::npc::weapon::shooting_init(world, e, gun);
    }
}

/// The draw tag of an outfit drawn inside `NPCShopKeeper.ServerInit` (no net id): a window's other NPCs draw at the same site.
pub const KEEPER_TAG: u64 = u64::MAX;

#[crate::probe::hit]
/// port: NPCPlayer.ServerInit — its draws (`randomOffset`, BasePlayer.ServerInit's forced collider
/// refresh and metabolism reset, EquipLoadout's pick) and its invokes (`ServerThink_Internal`
/// only when not load balanced: ScarecrowNPC). The inventory's containers take their uids in
/// BasePlayer.ServerInit, the loadout's items after ([`loadout`]). TickMovement's 1.0 =
/// `MovementTickStartDelay` (1 on every 26139947 prefab).
/// TODO(exact): `randomOffset` is dropped: only the legacy MovementUpdate (`LegacyNavigation`:
/// vendors, Zombie) reads it, and `NPCPlayer.TickMovement` isn't dispatched. `spawnPos`,
/// `finalDestination` and the NavAgent/navigator setup are unaudited.
pub fn server_init(world: &mut World, e: Entity, prefab: u32) {
    rand::unpinned_range(world, "NPCPlayer.ServerInit", 0.0, 1.0);
    crate::npc::player_data::server_init(world, e);
    // BasePlayer.ServerInit's Query.Server.AddPlayer
    crate::npc::brain::wake_trigger::player_added_or_removed(world, e);
    loadout::server_init(world, e);
    crate::npc::spawn::spawned(world, e);
    crate::entity::bot_colliders::add(world, e);
    crate::entity::colliders::refresh_due(world, e, true);
    crate::npc::player_data::metabolism_reset(world, e);
    let loadouts = world.get_resource::<loadout::NpcDefs>().and_then(|s| s.0.get(&prefab)).map(|n| n.loadouts.clone()).unwrap_or_default();
    if !loadouts.is_empty() {
        equip_loadout(world, e, &loadouts);
    }
    server_init_invokes(world, e, prefab);
    if crate::deployable::ctx::is(world, e, "NPCShopKeeper") {
        crate::npc::shopkeeper::server_init(world, e);
        crate::npc::shopkeeper::post_init_shared(world, e);
    }
    super::chatter::server_init(world, e);
}

/// NPCPlayer.EquipLoadout's pick: one of `sets` (not empty), its name kept (`loadoutname`). No port tag yet: no vectors.
pub fn equip_loadout(world: &mut World, e: Entity, sets: &[loadout::Loadout]) {
    let draw = |w: &mut World| rand::range_int(w, "NPCPlayer.EquipLoadout", 0, sets.len() as i32) as usize;
    let keeper = crate::deployable::ctx::is(world, e, "NPCShopKeeper");
    let pick = if keeper { rand::with_scope(world, Some(KEEPER_TAG), draw) } else { draw(world) };
    rand::end_call(world, "NPCPlayer.EquipLoadout");
    if let Some(mut n) = world.get_mut::<crate::npc::Npc>(e) {
        n.loadout = Some(sets[pick].name.clone());
    }
    loadout::give(world, e, &sets[pick]);
}

/// NPCPlayer.ServerInit's invokes: `ServerThink_Internal` unless load balanced, `EquipTest`,
/// `TickMovement`.
fn server_init_invokes(world: &mut World, e: Entity, prefab: u32) {
    if !crate::npc::brain::load_balanced(world, prefab) {
        invoke_randomized(world, e, crate::npc::brain::SERVER_THINK, 0.0, 0.1, 0.0);
    }
    invoke_randomized(world, e, "NPCPlayer.EquipTest", 0.25, -1.0, 0.0);
    // PositionTickRate 0.1, random = 0.1f * 0.1f rounded from double
    invoke_randomized(world, e, "NPCPlayer.TickMovement", 1.0, 0.1, f32::from_bits(0x3c23_d70b));
}

/// port: NPCPlayer.ServerInit's invokes on a restored record (SaveRestore.Load spawns it before
/// `Load`); its draws and loadout are the boot stream's, before lockstep starts.
#[crate::probe::hit]
pub fn restored_server_init(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let is_npc = world.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|i| i.is("NPCPlayer"));
    if is_npc && world.get::<crate::entity::saved::Restored>(e).is_some() {
        server_init_invokes(world, e, prefab);
    }
}

/// The dwelling prefab's groups awake ([`awake`]) at `AwakeFromInstantiate`, before it spawns.
pub fn dwelling_awake(world: &mut World, prefab: u32, pos: Vec3, rot: Quat) -> Vec<usize> {
    let Some(d) = world.resource::<SpawnGroups>().dwellings.get(&prefab).cloned() else { return Vec::new() };
    awake(world, &d.groups, pos, rot)
}

#[crate::probe::hit]
/// port: SpawnGroup.Awake of an instantiated prefab's groups (prefab space) under its pose:
/// `LocalClock.Add` for a timed one, SpawnHandler's list for a non-temporary one,
/// `Invoke(SpawnInitial, 1)` for a forced one; the live indices in `groups` order. TODO: the Tier
/// topology check (dwellings' groups are all-tier).
pub fn awake(world: &mut World, groups: &[Group], pos: Vec3, rot: Quat) -> Vec<usize> {
    let mut out = Vec::new();
    for g in groups {
        let g = g.placed(pos, rot);
        let clock = super::group_port::wants_timed_spawn(&g).then(|| super::group_port::awake_clock(world, &g));
        let (force, registered) = (g.force_initial, g.registered);
        let mut s = world.resource_mut::<SpawnGroups>();
        s.live.push(Live { clock, ..Live::new(g) });
        let i = s.live.len() - 1;
        out.push(i);
        if registered {
            tick::register(world, i);
        }
        if force {
            let sender = world.spawn(GroupSender(i)).id();
            if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
                h.queue_add(action(sender, "SpawnGroup.SpawnInitial", 1.0, -1.0, 0.0));
            }
        }
    }
    out
}

#[crate::probe::hit]
/// port: SpawnGroup.Awake of the scene's groups `live[..scene]` at load, in Awake order (the truth
/// boot's `$handlerIndex`): a timed one's `LocalClock.Add`. The dump lists only groups whose Awake
/// passed its Tier/topology check; registering and SpawnInitial come with the start list.
pub fn awake_scene(world: &mut World, scene: usize) {
    let live = &world.resource::<SpawnGroups>().live;
    let mut order: Vec<usize> = (0..scene).filter(|&i| super::group_port::wants_timed_spawn(&live[i].def)).collect();
    order.sort_by_key(|&i| live[i].def.handler_index.unwrap_or(i64::MAX));
    for i in order {
        let g = world.resource::<SpawnGroups>().live[i].def.clone();
        let clock = super::group_port::awake_clock(world, &g);
        world.resource_mut::<SpawnGroups>().live[i].clock = Some(clock);
    }
}

/// A spawned NPCDwelling's live groups (`dwelling_awake`'s indices).
#[derive(Component, Debug, Clone)]
pub struct DwellingGroups(pub Vec<usize>);

#[crate::probe::hit]
/// port: NPCDwelling.DestroyShared → CleanupSpawned — its `spawnGroups` cleared, then its NPC
/// spawner; its zone points leave; then its groups' OnDestroy (the GameObject's end-of-frame
/// destroy; vanilla probe out/npc43/vsg: 4 dwellings' groups leave SpawnHandler at f128).
pub fn cleanup_spawned(world: &mut World, e: Entity) {
    crate::npc::brain::dwelling::remove_points(world, e);
    let Some(DwellingGroups(groups)) = world.entity_mut(e).take::<DwellingGroups>() else { return };
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(d) = world.resource::<SpawnGroups>().dwellings.get(&prefab).cloned() else { return };
    for &g in d.spawn_groups.iter().chain(&d.npc_spawner) {
        super::spawn::clear(world, groups[g]);
    }
    destroy_groups(world, &groups);
}

/// SpawnGroup.OnDestroy of `groups`, whose components die with their entity's GameObject: their
/// pending invokes (LateSpawn) turn null for InvokeHandler.RemoveExpired.
pub(super) fn destroy_groups(world: &mut World, groups: &[usize]) {
    for &g in groups {
        tick::unregister(world, g);
    }
    let senders: Vec<Entity> = world.query::<(Entity, &GroupSender)>().iter(world).filter(|(_, s)| groups.contains(&s.0)).map(|(e, _)| e).collect();
    for s in senders {
        crate::entity::invoke_tick::destroy_object(world, s);
    }
}

/// The dwelling `e`'s ServerInit with its awoken `groups`: its zone points, then [`dwelling_server_init`].
pub fn dwelling_spawned(world: &mut World, e: Entity, prefab: u32, groups: Vec<usize>) {
    crate::npc::brain::dwelling::add_points(world, e);
    for &g in &groups {
        world.resource_mut::<SpawnGroups>().live[g].owner = Some(e);
    }
    dwelling_server_init(world, prefab, &groups);
    world.entity_mut(e).insert(DwellingGroups(groups));
}

const SERVER_INIT: &str = "NPCDwelling.ServerInit";

/// A restored NPCDwelling's groups awake (its instantiate), then [`dwelling_spawned`]; SaveRestore
/// runs it inside the record's Spawn. Vanilla's recorded ServerInit call opens with the NPC roll
/// and spans its groups' draws, so they draw nested in it and it ends with the dwelling.
pub fn restored_dwelling(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    if !world.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|i| i.is("NPCDwelling")) {
        return;
    }
    // a window's pinned world already holds what vanilla's groups spawned
    let groups = crate::children::restored::inline_boot(world) && world.get_resource::<SpawnGroups>().is_some_and(|s| s.dwellings.contains_key(&prefab));
    if !groups {
        return crate::npc::brain::dwelling::add_points(world, e);
    }
    let Some(tf) = world.get::<crate::entity::Transform>(e).copied() else { return };
    let groups = dwelling_awake(world, prefab, tf.position, Quat::euler(tf.rotation));
    rand::with_nested(world, SERVER_INIT, |w| dwelling_spawned(w, e, prefab, groups));
    rand::end_call(world, SERVER_INIT);
}

#[crate::probe::hit]
/// port: NPCDwelling.ServerInit — its NPC spawner on a `NPCSpawnChance` roll, then each group.
pub fn dwelling_server_init(world: &mut World, prefab: u32, groups: &[usize]) {
    let Some(d) = world.resource::<SpawnGroups>().dwellings.get(&prefab).cloned() else { return };
    if let Some(s) = d.npc_spawner
        && rand::unpinned_range(world, SERVER_INIT, 0.0, 1.0) <= d.npc_spawn_chance
    {
        spawn_initial(world, groups[s]);
    }
    for &g in &d.spawn_groups {
        spawn_initial(world, groups[g]);
    }
}
