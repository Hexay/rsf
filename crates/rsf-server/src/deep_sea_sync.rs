//! `DeepSeaManager`'s weaver sync-var family and small getters (DeepSeaManager.cs:164-200,
//! 253-280, 394-410, 513, 1321, 1492, 1765, 1889-1935, 1999-2219). Vars live in the restored
//! record's `syncVars` bytes (`deep_sea::var`). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::protobuf::{DeepSeaManager as ProtoManager, Entity as ProtoEntity};

use crate::entity::save::SaveInfo;

/// `ConVar.DeepSea.wipeEndPhaseDuration` (default).
pub const WIPE_END_PHASE_DURATION: f32 = 1800.0;

/// `foodTollPaid`: user ids.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct FoodToll(pub Vec<u64>);

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "foodTollPaid",
        read: |w, e| {
            let paid = || w.get::<FoodToll>(e).map(|t| t.0.clone()).unwrap_or_default();
            crate::deployable::ctx::is(w, e, "DeepSeaManager").then(|| crate::probe::V::Json(paid().into()))
        },
        set: Some(|w, e, v| {
            let paid = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
            w.entity_mut(e).insert(FoodToll(paid));
            Ok(())
        }),
    }
}

/// `foodTollPaid.Clear()`: the field and the record a disk save writes it from.
pub fn clear_toll(world: &mut World, e: Entity) {
    if let Some(mut t) = world.get_mut::<FoodToll>(e) {
        t.0.clear();
    }
    let record = world.get_mut::<crate::entity::saved::Restored>(e);
    if let Some(d) = record.and_then(|r| r.into_inner().0.deep_sea_manager.as_deref_mut()) {
        d.food_paid.clear();
    }
}

/// port: DeepSeaManager.__GetWeaverID
#[crate::probe::hit]
pub fn weaver_id(name: &str) -> u8 {
    match name {
        "TimeToWipe" => 0,
        "TimeToNextOpening" => 1,
        "CurrentEntrancePortalDirection" => 2,
        _ => u8::MAX,
    }
}

/// port: DeepSeaManager.WriteSyncVar — false for an id it doesn't own (`BaseEntity`'s: none).
#[crate::probe::hit]
pub fn write_sync_var(world: &World, e: Entity, id: u8, out: &mut Vec<u8>) -> bool {
    if id > 2 {
        return false;
    }
    out.extend_from_slice(&crate::deep_sea::var(world, e, id).unwrap_or([0; 4]));
    true
}

/// port: DeepSeaManager.OnSyncVar — the raw field write (no queue); a short read throws, is
/// logged and leaves the var.
#[crate::probe::hit]
pub fn on_sync_var(world: &mut World, e: Entity, id: u8, reader: &mut &[u8]) -> bool {
    if id > 2 {
        return false;
    }
    let Some((v, rest)) = reader.split_first_chunk::<4>() else {
        tracing::error!("DeepSeaManager.OnSyncVar: read past end");
        return true;
    };
    let v = *v;
    *reader = rest;
    let at = usize::from(id) * 4;
    if let Some(b) = crate::entity::sync_vars::bytes_mut(world, e).filter(|b| b.len() >= at + 4) {
        b[at..at + 4].copy_from_slice(&v);
    }
    true
}

/// port: DeepSeaManager.WriteAutoSaveSyncVars — ids 0, 1, 2.
#[crate::probe::hit]
pub fn write_auto_save_sync_vars(world: &World, e: Entity, out: &mut Vec<u8>) {
    for id in 0..3 {
        write_sync_var(world, e, id, out);
    }
}

/// port: DeepSeaManager.ReadAutoSaveSyncVars
#[crate::probe::hit]
pub fn read_auto_save_sync_vars(world: &mut World, e: Entity, mut reader: &[u8]) {
    for id in 0..3 {
        on_sync_var(world, e, id, &mut reader);
    }
}

/// port: DeepSeaManager.AutoSaveSyncVars — `_autosaveBuffer` (grown, never shrunk) becomes
/// `baseEntity.syncVars` whole.
#[crate::probe::hit]
pub fn auto_save_sync_vars(world: &World, e: Entity, buffer: &mut Vec<u8>, msg: &mut ProtoEntity) -> bool {
    let mut w = Vec::new();
    write_auto_save_sync_vars(world, e, &mut w);
    if buffer.len() < w.len() {
        *buffer = vec![0; w.len()];
    }
    buffer[..w.len()].copy_from_slice(&w);
    if let Some(b) = msg.base_entity.as_deref_mut() {
        b.sync_vars = Some(buffer.clone());
    }
    true
}

/// port: DeepSeaManager.AutoLoadSyncVars
#[crate::probe::hit]
pub fn auto_load_sync_vars(world: &mut World, e: Entity, msg: &ProtoEntity) -> bool {
    if let Some(v) = msg.base_entity.as_deref().and_then(|b| b.sync_vars.clone()) {
        read_auto_save_sync_vars(world, e, &v);
    }
    true
}

/// port: DeepSeaManager.ShouldInvalidateCache — its three vars do. TODO(exact): base ids.
#[crate::probe::hit]
pub fn should_invalidate_cache(id: u8) -> bool {
    id <= 2
}

/// port: DeepSeaManager.CanUseNetworkCache
#[crate::probe::hit]
pub fn can_use_network_cache() -> bool {
    false
}

/// port: DeepSeaManager.get_TimeToWipe
#[crate::probe::hit]
pub fn time_to_wipe(world: &World, e: Entity) -> f32 {
    crate::deep_sea::var(world, e, 0).map_or(0.0, f32::from_le_bytes)
}

/// port: DeepSeaManager.GetWipeEndProgress
#[crate::probe::hit]
pub fn wipe_end_progress(world: &World, e: Entity) -> f32 {
    let t = time_to_wipe(world, e);
    if t == 0.0 || t > WIPE_END_PHASE_DURATION {
        return 0.0;
    }
    1.0 - (t / WIPE_END_PHASE_DURATION).clamp(0.0, 1.0)
}

/// port: DeepSeaManager.GetWipeWeatherLerp — `EndWipeProgressToWeatherLerp.Evaluate(progress)`.
#[crate::probe::hit]
pub fn wipe_weather_lerp(world: &World, e: Entity) -> f32 {
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let keys = prefab.and_then(|p| prefabs.get(p)).and_then(|i| i.fields.base.deep_sea_weather_lerp.as_deref()).unwrap_or_default();
    crate::math::curve::evaluate(keys, wipe_end_progress(world, e))
}

/// port: DeepSeaManager.GetEntrancePortalDirection — `CardinalDirection.None` (0) without a manager.
#[crate::probe::hit]
pub fn get_entrance_portal_direction(world: &World, manager: Option<Entity>) -> i32 {
    manager.map_or(0, |m| crate::deep_sea::entrance_direction(world, m))
}

/// port: CardinalDirectionEx.ToVectorDirection
#[crate::probe::hit]
pub fn to_vector_direction(direction: i32) -> Vec3 {
    match direction {
        1 => v3(0.0, 0.0, 1.0),
        2 => v3(1.0, 0.0, 0.0),
        3 => v3(0.0, 0.0, -1.0),
        4 => v3(-1.0, 0.0, 0.0),
        _ => Vec3::ZERO,
    }
}

/// port: DeepSeaManager.GetPortalDirection — `LookRotation(direction, up)`.
#[crate::probe::hit]
pub fn get_portal_direction(direction: i32) -> Quat {
    rsf_unity::rot::look_rotation(to_vector_direction(direction), Vec3::UP)
}

/// port: DeepSeaManager.KillAllPortals — every server portal, in spawn order.
#[crate::probe::hit]
pub fn kill_all_portals(world: &mut World) {
    let mut q = world.query_filtered::<(Entity, &crate::entity::Networkable), With<crate::deep_sea_portals::Portal>>();
    let mut all: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
    all.sort_unstable();
    for (_, e) in all {
        crate::entity::kill::kill(world, e);
    }
}

/// port: DeepSeaManager.Log — `DeepSea: ` + message when `deepsea.logs`.
#[crate::probe::hit]
pub fn log(logs: bool, message: &str) {
    if logs {
        tracing::info!("DeepSea: {message}");
    }
}

/// port: DeepSeaManager.Save — disk: the paid list; network: whether the receiver paid.
// TODO(exact): base.Save chain is the caller's (entity::save).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, receiver_userid: Option<u64>, msg: &mut ProtoEntity) {
    let paid = world.get::<FoodToll>(e).map_or(&[][..], |f| &f.0[..]);
    let mut m = ProtoManager::default();
    if info.for_disk {
        m.food_paid = paid.to_vec();
    } else if receiver_userid.is_some_and(|u| paid.contains(&u)) {
        m.local_player_paid_food_toll = true;
    }
    msg.deep_sea_manager = Some(Box::new(m));
}
