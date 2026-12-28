//! The loading RPCs around a join: StartLoading and ReceiveCargoPatrolPath (PlayerInit), OnRespawnInformation (ClientReady)
//! and EnterGame's FinishLoading → fog of war → pet link → ForceViewAnglesTo, in vanilla order
//! (BasePlayer.EnterGame).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{Missions, RespawnInformation};

use super::groups::Subscriber;
use super::player::{Player, flags};
use super::{NetId, Networkable, rpc};
use crate::net::{ConnId, Outbox};

/// `BasePlayer.FogImagesCount`: per fog mode (mainland, deep sea).
const FOG_IMAGES: usize = 16;

/// `BasePlayer.hasSentFogOfWar`: set by EnterGame, cleared by `OnDisconnected`.
#[derive(Component, Debug)]
pub struct FogSent;

fn owner(world: &World, e: Entity) -> Option<(ConnId, NetId)> {
    Some((
        world.get::<Subscriber>(e)?.conn,
        world.get::<Networkable>(e)?.id,
    ))
}

pub fn start_loading(world: &mut World, e: Entity) {
    if let Some((conn, id)) = owner(world, e) {
        let mut out = world.resource_mut::<Outbox>();
        rpc::client_rpc(&mut out, conn, id, rpc::START_LOADING, Vec::new());
    }
}

/// port: BasePlayer.SendCargoPatrolPath — rebuilt per join (vanilla caches it). Nothing without
/// the world's cargo dump. TODO(exact): `baseboat.generate_paths false` (ours has no such convar).
#[crate::probe::hit(vector = crate::notify::mission_vectors::send_cargo_patrol_path)]
pub fn send_cargo_patrol_path(world: &mut World, e: Entity) {
    let Some((conn, id)) = owner(world, e) else { return };
    let Some(paths) = crate::events::cargo::ocean_paths(world) else { return };
    match paths.to_bytes() {
        Ok(args) => rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, rpc::RECEIVE_CARGO_PATROL_PATH, args),
        Err(err) => tracing::error!("encoding OceanPaths: {err}"),
    }
}

/// port: BasePlayer.SendRespawnOptions — no bags, shelters or Nexus: alive, an empty
/// `RespawnInformation` (no bytes); dead, the previous life (`combat::respawn`).
#[crate::probe::hit]
pub fn send_respawn_options(world: &mut World, e: Entity) {
    let Some((conn, id)) = owner(world, e) else {
        return;
    };
    let msg: RespawnInformation = crate::combat::respawn::respawn_information(world, e);
    let args = match msg.to_bytes() {
        Ok(b) => b,
        Err(err) => return tracing::error!("encoding RespawnInformation: {err}"),
    };
    let mut out = world.resource_mut::<Outbox>();
    rpc::client_rpc(&mut out, conn, id, rpc::ON_RESPAWN_INFORMATION, args);
}

/// port: BasePlayer.EnterGame — once the snapshot queue is empty (EAC is always authenticated on
/// an insecure server). Player state is always stale in M1 (no saved PlayerState), so missions
/// are wiped (`active_mission` -1 from now on) and the fog lists reset to zeros
/// (`OnFogOfWarStale`); `server.deepseafogofwar` is on by default, so they are sent — once per
/// connection (`hasSentFogOfWar`: a respawn's EnterGame sends none). Then the mission valid
/// states (`notify::missions`). No pet: `CLIENT_SetPetPrefabID(0, 0)`. Runs at the player's
/// update (`admission`); the flag change goes out with its viewers' next updates.
#[crate::probe::hit]
pub fn enter_game_of(world: &mut World, e: Entity) {
    {
        let ready = matches!(
            (world.get::<Player>(e), world.get::<Subscriber>(e)),
            (Some(p), Some(s)) if p.has(flags::RECEIVING_SNAPSHOT) && s.snapshot_queue.is_empty()
        );
        let Some((conn, id)) = owner(world, e).filter(|_| ready) else {
            return;
        };
        let Some(mut p) = world.get_mut::<Player>(e) else {
            return;
        };
        p.set(flags::RECEIVING_SNAPSHOT, false);
        // TODO(exact): LoadMissions of a `PlayerState` read from disk; a returning sleeper keeps its own.
        p.missions.saved.get_or_insert_with(|| Box::new(Missions { active_mission: -1, ..Default::default() }));
        let fwd = p.transform_forward();
        let send_fog = world.get::<FogSent>(e).is_none();
        world.entity_mut(e).insert((super::NetworkDirty, FogSent));
        let mut out = world.resource_mut::<Outbox>();
        rpc::client_rpc(&mut out, conn, id, rpc::FINISH_LOADING, Vec::new());
        if send_fog {
            let fog = rpc::u32_list_arg(&[0; FOG_IMAGES * 2]);
            rpc::client_rpc(&mut out, conn, id, rpc::RECEIVE_FOG_OF_WAR_IMAGES, fog);
        }
        crate::modifiers::reset_ticking(world, e);
        crate::teams::update::on_enter_game(world, e);
        crate::populate::rejoin::on_enter_game(world, e);
        crate::metabolism::pins::take_sent(world, e);
        crate::notify::missions::player_requested_update(world, e);
        crate::combat::state::send_hostile_on_enter_game(world, e);
        let mut out = world.resource_mut::<Outbox>();
        let pet = [0u8; 12].to_vec();
        rpc::client_rpc(&mut out, conn, id, rpc::CLIENT_SET_PET_PREFAB_ID, pet);
        let forward = rpc::vector_arg(fwd.into());
        rpc::client_rpc(&mut out, conn, id, rpc::FORCE_VIEW_ANGLES_TO, forward);
        crate::animal::puppet::on_enter_game(world);
        crate::weapons::body_pins::on_enter_game(world);
        tracing::info!(
            "{conn:?} join: EnterGame — FinishLoading sent, player {} has spawned",
            id.0
        );
    }
}
