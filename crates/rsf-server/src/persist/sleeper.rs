//! Sleepers: a player who left stays in the world asleep (`BasePlayer.OnDisconnected` →
//! `StartSleeping`), is saved, loads back asleep (`BasePlayer.Load` fromDisk) and is resumed by
//! its user's next join (`ServerMgr.SpawnPlayerSleeping`).

use bevy_ecs::prelude::*;
use rsf_net::TickStream;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_unity::unity::transform::store;

use crate::combat::state::state;
use crate::combat::wounded::WOUNDED;
use crate::entity::groups::Groups;
use crate::entity::inventory::{PlayerInventory, update_active_item};
use crate::entity::life_story::LifeStory;
use crate::entity::player::{PLAYER_PREFAB, Player, flags, life};
use crate::entity::{NetId, NetIds, NetIndex, NetworkDirty, Networkable, Transform};
use crate::math::Vec3;
use crate::math::unity::euler;
use crate::sim::SimTime;
use crate::truth::PrefabInfo;

/// A saved `player.prefab` (not an NPC's prefab): restored as a sleeper. Vanilla loads bot ids
/// (`IsBotId`) the same way, reserving them.
pub fn is_sleeper_record(e: &ProtoEntity, info: &PrefabInfo) -> bool {
    info.id == PLAYER_PREFAB && e.base_player.is_some()
}

/// While present, a player record saved awake loads awake: no `StartSleeping`, no new life story.
/// Only the vector bench (`vector::Bench`), whose pre saves are live players mid-call.
#[derive(Resource)]
pub struct LoadAwake;

/// SaveRestore.Load's `CreateEntity` + `InitLoad` + `Spawn` for a sleeper record: the player in
/// its saved group; `load` fills it once the item definitions exist.
pub fn spawn(world: &mut World, disk: &ProtoEntity) -> Entity {
    let bn = disk.base_networkable.as_deref().cloned().unwrap_or_default();
    let bp = disk.base_player.as_deref().cloned().unwrap_or_default();
    let (pos, rot) = disk.base_entity.as_deref().map_or((Vec3::ZERO, Vec3::ZERO), |b| {
        (Vec3::from_proto(&b.pos), Vec3::from_proto(&b.rot))
    });
    let id = NetId(bn.uid.0);
    let player = Player {
        userid: bp.userid,
        name: bp.name.clone().unwrap_or_default(),
        to_string_cache: None,
        flags: bp.player_flags,
        lifestate: life::ALIVE,
        health: 0.0,
        view_angles: Vec3::ZERO,
        tick_view_angles: Vec3::ZERO,
        transform_yaw: rot.y,
        // under a parent the angles are local: `parent::disk::load_all`
        turned: disk.parent.is_none().then(|| store(euler(rot.into()))),
        // port: BasePlayer.ServerInit's `eyes.bodyRotation = transform.rotation` (Load's `Euler(rot)`).
        body_rotation: crate::math::unity::builtins::euler3(rot.x, rot.y, rot.z),
        view_offset: rsf_physics::Vec3::ZERO,
        model_state: bp.model_state.as_deref().cloned().unwrap_or_default(),
        model: Default::default(),
        owner: None,
        ticks: TickStream::default(),
        last_tick_time: None,
        last_stall_time: 0.0,
        stall_protection_time: 0.0,
        desync_time_raw: 0.0,
        buttons: (0, 0),
        mouse_delta: crate::math::Vec3::ZERO,
        aim_angles: crate::math::Vec3::ZERO,
        missions: Default::default(),
        life_story: None,
        parent: None,
        parent_triggers: Default::default(),
        safe_zones: Default::default(),
        ai_ignored: false,
        ladders: Default::default(),
        underground: Default::default(),
        loot_rads: Default::default(),
        fall: None,
        grid_cell: Some(crate::entity::player_grid::cell(pos)),
        heavy_landing: false,
        paintball_color: bp.paintball_color,
        gesture: Default::default(),
        noise: Default::default(),
    };
    let net = Networkable {
        id,
        prefab_id: bn.prefab_id,
        group: Some(bn.group),
        creation_frame: 0,
    };
    let tf = Transform {
        position: pos,
        rotation: Vec3::ZERO,
    };
    let e = world.spawn((net, tf, player)).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    world.resource_mut::<Groups>().join(bn.group, id);
    e
}

/// port: BasePlayer.Load (fromDisk) — combat state, reputation, inventory, metabolism, life stories
/// and the crafting queue; then `StartSleeping` (the fall lands), not Connected. A wounded one dies at
/// the end of the load (`post_load`).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, rec: &ProtoEntity) {
    // SetParent's UpdateNetworkGroup; a live snapshot keeps its saved groups
    if rec.parent.is_some() && !world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        crate::entity::player::update_network_group(world, e);
    }
    let now = world.resource::<SimTime>().seconds();
    let bp = rec.base_player.as_deref().cloned().unwrap_or_default();
    let (lifestate, health) = rec
        .base_combat
        .as_deref()
        .map_or((life::ALIVE, 0.0), |c| (c.state, c.health));
    let inv = bp
        .inventory
        .as_deref()
        .and_then(|i| super::rehydrate::inventory(world, i))
        .unwrap_or_else(|| PlayerInventory::server_init(&mut world.resource_mut::<NetIds>()));
    let crafter = bp
        .item_crafter
        .as_deref()
        .and_then(|c| super::player_disk::load_crafter(world, c));
    let live_body = awake_body(world, bp.player_flags);
    let awake = live_body || world.contains_resource::<LoadAwake>() && bp.player_flags & flags::SLEEPING == 0;
    let story = match bp.current_life.as_deref() {
        Some(l) => Some(LifeStory::loaded(l)),
        None => (lifestate == life::ALIVE && !awake).then(|| LifeStory {
            time_born: crate::persist::epoch_at(world, now),
            ..Default::default()
        }),
    };
    world.entity_mut(e).insert(crate::notify::relationship_port::Reputation { value: bp.reputation, requesting_update: false });
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.lifestate = lifestate;
        p.health = health;
        p.life_story = story;
        if !awake {
            p.set(flags::SLEEPING, true);
            p.set(flags::SERVER_FALL, false);
            p.set(flags::CONNECTED, false);
        }
    }
    if !awake {
        crate::entity::sleep_time::on_start_sleeping(world, e);
        // a live snapshot's sleeper fell long ago. TODO(exact): under lockstep this fall draws no repeat jitter
        if !world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
            crate::entity::server_fall::set_server_fall(world, e, true);
        }
    }
    let timers = super::player_disk::LoadedTimers::of(world, &bp);
    world.entity_mut(e).insert((inv, timers));
    if let Some(c) = crafter {
        world.entity_mut(e).insert(c);
    }
    if let Some(m) = bp.metabolism.as_deref() {
        crate::metabolism::load(world, e, m);
    }
    if let Some(m) = bp.modifiers.as_deref() {
        crate::modifiers::load(world, e, m, true);
    }
    // A live window's sleepers had their modifiers and containers sent before it, unless vanilla rebooted since.
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save && !p.notify.modifiers_unsent(bp.userid)) {
        crate::modifiers::get_mut(world, e).mark_sent();
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(e) {
            for c in &mut inv.containers.0 {
                crate::loot::nested::take_dirty(c);
            }
        }
    }
    if let Some(prev) = bp.previous_life.as_deref() {
        state(world, e).previous_life = Some(prev.clone());
        crate::combat::persistence::add_saved_life_story(world, bp.userid, prev.clone());
    }
    // Its `Die` was a DisablePlayerCollider.
    if !(live_body && lifestate != life::ALIVE) {
        crate::plugins::player_hooks::enable_player_collider(world, e);
    }
}

/// A body a replayed window's save holds neither Connected nor Sleeping. Vanilla's server never loaded that save, so
/// Load's `StartSleeping` didn't run: a dead sleeper `Die` woke up (netvis-reconnect 33109, sent with flags 0x8000).
fn awake_body(world: &World, saved: i32) -> bool {
    saved & (flags::SLEEPING | flags::CONNECTED) == 0
        && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// The end of the load: `BasePlayer.Load`'s `if (IsWounded()) Die()` for every loaded sleeper.
/// Not in a replayed window (`SpawnPins::hold_clock`): its save is a snapshot of a server that
/// kept running, where the wounded sleeper stayed wounded (and could rejoin so).
pub fn post_load(world: &mut World, loaded: &[Entity]) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.hold_clock) {
        return;
    }
    for &e in loaded {
        let wounded = world
            .get::<Player>(e)
            .is_some_and(|p| p.has(WOUNDED) && p.lifestate == life::ALIVE && p.has(flags::SLEEPING));
        if wounded {
            crate::combat::wounded::die(world, e, None);
        }
    }
}

/// port: BasePlayer.OnDisconnected — end looting, cancel the gesture; alive (or asleep): holster,
/// `StartSleeping` (arms `ServerFall`), not Connected; dead: killed (`KillMessage`). `false`
/// when killed.
#[crate::probe::hit]
pub fn on_disconnected(world: &mut World, e: Entity) -> bool {
    let Some(p) = world.get::<Player>(e) else {
        return false;
    };
    let dead = p.lifestate != life::ALIVE && !p.has(flags::SLEEPING);
    crate::loot::panel::clear(world, e);
    crate::notify::gesture::cancel(world, e);
    if dead {
        crate::entity::kill::kill(world, e);
        return false;
    }
    update_active_item(world, e, 0);
    crate::entity::inventory_tick::cancel_updates(world, e);
    if world.get::<Player>(e).is_some_and(|p| !p.has(flags::SLEEPING)) {
        crate::plugins::hooks::player_sleep(world, e);
        crate::entity::scheduled_death::schedule(world, e, false);
        crate::entity::sleep_time::on_start_sleeping(world, e);
        crate::vehicle::dismount::on_start_sleeping(world, e);
        if let Some(mut p) = world.get_mut::<Player>(e) {
            p.set(flags::SLEEPING, true);
        }
        // RemovePlayerRigidbody → RemoveFromTriggers; the other triggers' part follows below
        crate::parent::trigger::remove_from_triggers(world, e);
        crate::entity::server_fall::set_server_fall(world, e, true);
        crate::vehicle::hurt::remove_from_triggers(world, e);
    }
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.set(flags::SLEEPING, true);
        p.set(flags::CONNECTED, false);
        p.owner = None;
        // `lastReceivedTick` outlives the session: a reconnect's first (full) tick merges into it.
        p.last_tick_time = None;
        p.buttons = (0, 0);
    }
    world.entity_mut(e).insert(NetworkDirty).remove::<crate::entity::loading::FogSent>();
    crate::entity::colliders::refresh_player_collider(world, e);
    crate::missions::player_disconnected(world, e);
    crate::npc::talking::end_active_conversation(world, e);
    true
}

/// ServerMgr.SpawnPlayerSleeping's `PlayerInit` resets `tickHistory` before it runs (the AntiHack
/// state is `player_init`'s).
pub fn before_resume(world: &mut World, e: Entity) {
    crate::entity::tick_history::reset(world, e);
}

/// port: PlayerInventory.SendSnapshot — every container as `UpdatedItemContainer` (main to the
/// owner, belt and wear to the group too).
#[crate::probe::hit]
pub fn send_inventory_snapshot(world: &mut World, e: Entity) {
    crate::entity::inventory::send_snapshot(world, e);
}
