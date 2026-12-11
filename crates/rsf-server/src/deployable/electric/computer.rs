//! ComputerStation (deployed, static and monument desks): its bookmarks (RC identifiers), the
//! camera it views and the viewer's secondary network group. RPCs: `computer_rpc.rs`; the
//! camera's side: `cctv_view.rs`. The deployed station's IO child is a children.json child
//! (`SpawnIOEnt`), linked once it exists. `DestroyShared`'s StopControl: the kill's
//! `DismountAllPlayers` → `OnPlayerDismounted` does it. Not ported: the BIG_BROTHER
//! achievement (`GameInfo.HasAchievements` is off on a dedicated server), reskins.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ComputerStation as ProtoStation, Entity as ProtoEntity, IOEntity as IoEntity, SimpleUID};

use super::cctv_view;
use super::{Timer, timer};
use crate::base::flags::{ON, RESERVED2};
use crate::deployable::ctx::{self, Args};
use crate::entity::save::SaveInfo;
use crate::entity::secondary as groups;
use crate::persist::load::SavedRecord;

/// `Vis.Entities` mask of `GatherStaticCameras` (Deployed).
const GATHER_MASK: i32 = 256;
/// `CanPlayerSeeMountAnchor`'s capsule mask.
const ANCHOR_MASK: i32 = 2_097_152;

#[derive(Component, Debug, Clone, Default)]
pub struct Station {
    pub bookmarks: Vec<String>,
    /// `currentlyControllingEnt`
    pub controlling: Option<Entity>,
    /// `currentPlayerID`
    pub player: u64,
    pub is_static: bool,
    pub gather_radius: f32,
    /// `spawnedIo` (net id)
    pub spawned_io: u64,
    /// `nextAddTime` (realtime seconds)
    pub next_add: f32,
}

fn field(world: &World, e: Entity, name: &str) -> Option<serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name).cloned()
}

/// port: ComputerStation.ServerInit (+ Load from disk: bookmarks, `spawnedIo`) — the gather in 5 s.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "ComputerStation") {
        return;
    }
    let is_static = field(world, e, "isStatic").and_then(|v| v.as_bool()).unwrap_or(false);
    let gather_radius = field(world, e, "autoGatherRadius").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let mut s = Station { is_static, gather_radius, ..Default::default() };
    if let Some(r) = world.get::<SavedRecord>(e).map(|r| &r.0) {
        let marks = r.computer_station.as_ref().and_then(|c| c.bookmarks.as_deref()).unwrap_or("");
        s.bookmarks = marks.split(';').filter(|m| !m.is_empty() && rsf_deploy::cctv::valid(m)).map(str::to_owned).collect();
        if !is_static {
            s.spawned_io = r.simple_uid.as_ref().map_or(0, |u| u.uid.0);
        }
    }
    world.entity_mut(e).insert(s);
    sync_drain(world, e);
    ctx::invoke(world, e, timer(Timer::GatherStaticCameras), 5.0);
}

/// `PostServerLoad`'s GatherStaticCameras: it runs while the save loads, so in 1 s.
pub fn post_server_load(world: &mut World) {
    let es: Vec<Entity> = world.query_filtered::<Entity, With<Station>>().iter(world).collect();
    for e in es {
        ctx::invoke(world, e, timer(Timer::GatherStaticCameras), 1.0);
    }
}

/// port: ComputerStation.GatherStaticCameras — a static station bookmarks the static cameras
/// within `autoGatherRadius`; while a save loads, again in 1 s.
#[crate::probe::hit]
pub fn gather_static_cameras(world: &mut World, e: Entity) {
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return ctx::invoke(world, e, timer(Timer::GatherStaticCameras), 1.0);
    }
    let Some(s) = world.get::<Station>(e).filter(|s| s.is_static && s.gather_radius > 0.0).cloned() else { return };
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return };
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let found = crate::building::vis::entities(world, phys, pos, s.gather_radius, GATHER_MASK);
    for c in found {
        let Some(id) = world.get::<super::cctv::Camera>(c).filter(|_| crate::emit::live::rc::is_static(world, c)).map(|c| c.identifier.clone()) else { continue };
        if !world.get::<Station>(e).is_some_and(|s| s.bookmarks.contains(&id)) {
            force_add_bookmark(world, e, &id);
        }
    }
}

/// port: ComputerStation.ForceAddBookmark — a valid identifier an installed camera answers to.
#[crate::probe::hit]
pub fn force_add_bookmark(world: &mut World, e: Entity, id: &str) {
    let ok = world.get::<Station>(e).is_some_and(|s| s.bookmarks.len() < 128 && !s.bookmarks.iter().any(|b| b == id));
    if !ok || !rsf_deploy::cctv::valid(id) || cctv_view::find(world, id).is_none() {
        return;
    }
    if let Some(mut s) = world.get_mut::<Station>(e) {
        s.bookmarks.push(id.to_owned());
    }
}

/// port: ComputerStation.SendControlBookmarks — `ReceiveBookmarks("a;b;…")` to the player.
#[crate::probe::hit]
pub fn send_bookmarks(world: &mut World, e: Entity, player: Option<Entity>) {
    let (Some(p), Some(s)) = (player, world.get::<Station>(e)) else { return };
    let list = s.bookmarks.join(";");
    ctx::rpc_player(world, e, p, "ReceiveBookmarks", Args::new().string(&list));
}

/// The live camera the station views.
pub fn controlling(world: &World, e: Entity) -> Option<Entity> {
    world.get::<Station>(e)?.controlling.filter(|&c| world.get_entity(c).is_ok())
}

/// port: ComputerStation.StopControl
#[crate::probe::hit]
pub fn stop_control(world: &mut World, e: Entity, player: Option<Entity>) {
    use crate::plugins::interact_hooks::bookmark;
    let viewer = world.get::<Station>(e).map_or(0, |s| s.player);
    let cam = controlling(world, e);
    if bookmark(world, rsf_plugins::Hook::OnBookmarkControlEnd, e, player, "", cam) {
        return;
    }
    if let Some(c) = cam {
        cctv_view::stop_control(world, c, viewer);
    }
    if let Some(p) = player {
        groups::switch_secondary_group(world, p, None);
    }
    if let Some(mut s) = world.get_mut::<Station>(e) {
        (s.controlling, s.player) = (None, 0);
    }
    ctx::set_local(world, e, RESERVED2, false);
    ctx::update(world, e);
    send_bookmarks(world, e, player);
    ctx::cancel(world, e, timer(Timer::ControlCheck));
    bookmark(world, rsf_plugins::Hook::OnBookmarkControlEnded, e, player, "", cam);
}

/// port: ComputerStation.ControlCheck (InvokeRepeating 0, 0: every frame) — the mounted player
/// keeps the camera's group while it may control it, else the control stops.
#[crate::probe::hit]
pub fn control_check(world: &mut World, e: Entity) {
    let mounted = crate::vehicle::mount::mounted_on(world, e);
    let cam = controlling(world, e);
    let ok = match (cam, mounted) {
        (Some(c), Some(p)) => {
            // TODO(exact): vanilla's camera range check unverified; f32 length_squared, Mono's sqrMagnitude is wide.
            let near = (crate::entity::bounds::position(world, e).unwrap_or_default() - crate::entity::bounds::position(world, c).unwrap_or_default()).length_squared() < 1e8;
            cctv_view::can_control(world, c) && near && {
                let g = world.get::<crate::entity::Networkable>(c).and_then(|n| n.group);
                groups::switch_secondary_group(world, p, g);
                true
            }
        }
        _ => false,
    };
    if ok {
        ctx::rearm(world, e, timer(Timer::ControlCheck), 0.0);
    } else {
        stop_control(world, e, mounted);
    }
}

/// port: ComputerStation.OnPlayerMounted — the bookmarks to the rider, `On`.
#[crate::probe::hit]
pub fn on_player_mounted(world: &mut World, seat: Entity) {
    if world.get::<Station>(seat).is_none() {
        return;
    }
    let p = crate::vehicle::mount::mounted_on(world, seat);
    send_bookmarks(world, seat, p);
    if !ctx::has(world, seat, ON) {
        ctx::set_local(world, seat, ON, true);
        ctx::update(world, seat);
    }
    sync_drain(world, seat);
}

/// port: ComputerStation.OnPlayerDismounted — control stops, `On` off.
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, seat: Entity, player: Entity) {
    if world.get::<Station>(seat).is_none() {
        return;
    }
    stop_control(world, seat, Some(player));
    if ctx::has(world, seat, ON) {
        ctx::set_local(world, seat, ON, false);
        ctx::update(world, seat);
    }
    sync_drain(world, seat);
}

/// port: ComputerStation.AttemptMount (CanPlayerSeeMountAnchor) — nothing between the eyes and
/// 0.3 m above the mount anchor.
#[crate::probe::hit]
pub fn can_see_mount_anchor(world: &World, player: Entity, seat: Entity) -> bool {
    if world.get::<Station>(seat).is_none() {
        return true;
    }
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return true };
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let anchor = crate::vehicle::mount::anchor_position(world, seat) + rsf_physics::v3(0.0, 0.3, 0.0);
    !phys.game().check_capsule(eyes, anchor, 0.05, ANCHOR_MASK, None)
}

/// port: ComputerStation.PlayerServerInput — an unpowered IO child dismounts everyone; with full
/// control the camera takes the input.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    if world.get::<Station>(seat).is_none() {
        return;
    }
    link_io(world, seat);
    let io = world.get::<Station>(seat).map_or(0, |s| s.spawned_io);
    if let Some(io) = crate::building::vis::entity_of(world, io)
        && !crate::emit::live::getters::io_is_powered(world, io)
    {
        crate::vehicle::dismount::dismount_all_players(world, seat);
    }
    if ctx::has(world, seat, RESERVED2)
        && let Some(c) = controlling(world, seat)
        && let Some(p) = world.get::<crate::entity::player::Player>(player)
    {
        let (buttons, mouse) = (p.buttons, (p.mouse_delta.x, p.mouse_delta.y));
        cctv_view::user_input(world, c, buttons, mouse);
    }
}

/// port: ComputerStation.AddRemoteVoiceListeners — riders viewing a camera within `range` hear
/// voice there.
#[crate::probe::hit]
pub fn add_remote_voice_listeners(world: &mut World, to: &mut Vec<crate::net::ConnId>, pos: crate::math::Vec3, range: f32) {
    let seats: Vec<(Entity, Entity)> = world.query::<(Entity, &Station)>().iter(world).filter_map(|(e, s)| Some((e, s.controlling?))).collect();
    for (seat, cam) in seats {
        let Some(c) = crate::vehicle::mount::mounted_on(world, seat).and_then(|p| world.get::<crate::entity::player::Player>(p)?.owner) else { continue };
        let Some(at) = crate::entity::bounds::position(world, cam) else { continue };
        if crate::math::unity::sqr_magnitude(at - pos.into()) <= range * range && !to.contains(&c) {
            to.push(c);
        }
    }
}

/// `ComputerStationIO.ShouldDrainBattery` reads `parentComputer.IsOn()` live: the graph's copy.
fn sync_drain(world: &mut World, seat: Entity) {
    link_io(world, seat);
    let io = world.get::<Station>(seat).map_or(0, |s| s.spawned_io);
    let on = ctx::has(world, seat, ON);
    if let (true, Some(mut s)) = (io != 0, world.get_resource_mut::<crate::io::IoState>()) {
        let set = &mut s.io.world.stations_on;
        if on { set.insert(io) } else { set.remove(&io) };
    }
}

/// `spawnedIo`: the children.json IO child, once it exists (`children::spawn_for`, else the
/// first input).
pub fn link_io(world: &mut World, e: Entity) {
    if world.get::<Station>(e).is_none_or(|s| s.is_static || s.spawned_io != 0) {
        return;
    }
    let io = crate::children::children_of(world, e).into_iter().find(|&c| ctx::is(world, c, "IOEntity"));
    if let Some(io) = io {
        let id = ctx::net_id(world, io);
        if let Some(mut s) = world.get_mut::<Station>(e) {
            s.spawned_io = id;
        }
    }
}

/// port: ComputerStation.Save — `simpleUID` (not static), the viewed camera on the wire, the
/// bookmarks on disk.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<Station>(e) else { return };
    if !s.is_static {
        msg.simple_uid = Some(Box::new(SimpleUID { uid: NetworkableId(s.spawned_io) }));
    }
    if info.for_disk {
        msg.computer_station = Some(Box::new(ProtoStation { bookmarks: Some(s.bookmarks.join(";")) }));
    } else {
        let cam = s.controlling.map_or(0, |c| ctx::net_id(world, c));
        msg.io_entity = Some(Box::new(IoEntity { generic_ent_ref1: NetworkableId(cam), ..Default::default() }));
    }
}
