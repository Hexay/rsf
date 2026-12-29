//! `Effect.server` → `EffectNetwork.Send`: effects go to every subscriber of the attached
//! entity's group, or of the Medium-range group at a world position.

use bevy_ecs::prelude::*;
use rsf_net::Effect;
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::{EffectData, NetworkableId};

use super::effect_init_port::can_play_impact_effect;
use super::hit::HitInfo;
use super::{DamageTypes, damage};
use crate::entity::bounds::antihack_padding;
use crate::entity::groups::Groups;
use crate::entity::visibility::{NetworkRange, VisibilityGrid};
use crate::entity::{Networkable, Transform};
use crate::item_physics::live_water::under_still_water;
use crate::net::{Outbox, SendInfo, encode};
use crate::truth::{EffectDictionary, Prefabs, StringPool};
use crate::world::WorldInfo;
use crate::world::terrain_meta_maps::water_map;

fn proto(v: PVec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

/// port: EffectNetwork.Send(Effect,EntityNetworkRange) — unknown names are dropped.
#[crate::probe::hit]
fn send(world: &mut World, path: &str, fx: EffectData, attached: Option<Entity>) {
    crate::plugins::route::effect_send(world, path, fx, attached);
}

/// `send`'s body (Harmony routing: plugins/route.rs).
pub(crate) fn send_unrouted(world: &mut World, path: &str, mut fx: EffectData, attached: Option<Entity>) {
    fx.pooledstringid = world.resource::<StringPool>().get(path);
    if fx.pooledstringid == 0 {
        tracing::debug!("String ID is 0 - unknown effect {path}");
        return;
    }
    let group = match attached {
        Some(e) => world.get::<Networkable>(e).and_then(|n| n.group),
        None => {
            let p = fx.origin.clone();
            let terrain = world.resource::<WorldInfo>().height.height(p.x, p.z);
            let pos = crate::math::Vec3::new(p.x, p.y, p.z);
            Some(
                world
                    .resource::<VisibilityGrid>()
                    .group_id(pos, terrain, NetworkRange::Medium),
            )
        }
    };
    let Some(g) = group else { return };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = encode(&Effect(fx)) {
        world
            .resource_mut::<Outbox>()
            .broadcast(subs, &data, SendInfo::RELIABLE);
    }
}

/// port: EffectNetwork.Send(Effect,Connection)
#[crate::probe::hit]
pub fn send_to_player(world: &mut World, path: &str, mut fx: EffectData, player: Entity) {
    fx.pooledstringid = world.resource::<StringPool>().get(path);
    let conn = world.get::<crate::entity::player::Player>(player).and_then(|p| p.owner);
    if fx.pooledstringid != 0
        && let (Some(conn), Some(data)) = (conn, encode(&Effect(fx)))
    {
        world.resource_mut::<Outbox>().send(conn, data, SendInfo::RELIABLE);
    }
}

/// port: Effect.server.Run(string,Vector3,Vector3,Connection,bool,List,int,Type)
#[crate::probe::hit]
pub fn run_at(world: &mut World, path: &str, pos: PVec3, normal: PVec3, source: u64) {
    if path.is_empty() {
        return;
    }
    let fx = EffectData {
        origin: proto(pos),
        normal: proto(normal),
        source,
        ..Default::default()
    };
    send(world, path, fx, None);
}

/// port: Effect.server.Run(string,BaseEntity,uint,Vector3,Vector3,Connection,bool,List,int,Type)
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
pub fn run_on(
    world: &mut World,
    path: &str,
    entity: Entity,
    bone: u32,
    local_pos: PVec3,
    local_normal: PVec3,
    source: u64,
    number: i32,
) {
    let Some(id) = world.get::<Networkable>(entity).map(|n| n.id) else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let fx = EffectData {
        origin: proto(local_pos),
        normal: proto(local_normal),
        entity: NetworkableId(id.0),
        bone,
        source,
        number,
        ..Default::default()
    };
    send(world, path, fx, Some(entity));
}

/// port: EffectDictionary.GetParticle(DamageType,string)
#[crate::probe::hit]
pub fn get_particle(world: &mut World, damage_type: usize, material_name: &str) -> String {
    lookup(world, "impacts", impact_type(damage_type), material_name)
}

/// port: EffectDictionary.GetDecal(DamageType,string)
#[crate::probe::hit]
pub fn get_decal(world: &mut World, damage_type: usize, material_name: &str) -> String {
    lookup(world, "decals", impact_type(damage_type), material_name)
}

/// `GetParticle` / `GetDecal`'s `DamageType` switch.
fn impact_type(damage_type: usize) -> &'static str {
    match damage_type {
        damage::BULLET | damage::ARROW => "bullet",
        damage::SLASH => "slash",
        damage::STAB => "stab",
        damage::PAINTBALL => "paintball",
        _ => "blunt",
    }
}

/// port: EffectDictionary.LookupEffect — the material's folder, else `generic`; a random member of it.
#[crate::probe::hit]
fn lookup(world: &mut World, category: &str, effect: &str, material: &str) -> String {
    let dict = world.resource::<EffectDictionary>();
    let key = |m: &str| format!("assets/bundled/prefabs/fx/{category}/{effect}/{m}");
    let Some(list) = dict
        .0
        .get(&key(material))
        .or_else(|| dict.0.get(&key("generic")))
    else {
        return String::new();
    };
    let list = list.clone();
    if let Some(name) = pinned_lookup(world, &list) {
        return name;
    }
    let i = crate::rand::range_int(world, LOOKUP_SITE, 0, list.len() as i32) as usize;
    list.get(i).cloned().unwrap_or_default()
}

const LOOKUP_SITE: &str = "EffectDictionary.LookupEffect";
/// How far (seconds) a recorded effect may lie from ours on the pins' clock.
const LOOKUP_WINDOW: f64 = 0.1;

/// A recording without `draws` pins the variant off vanilla's effect stream (`gather::pins`
/// `lookups`). A one-member list needs no pin.
fn pinned_lookup(world: &mut World, list: &[String]) -> Option<String> {
    if list.len() < 2 || crate::rand::recorded(world, LOOKUP_SITE) {
        return None;
    }
    crate::populate::pinned::lookup(world, LOOKUP_WINDOW, list)
}

/// `antihack.impact_effect_distance_forgiveness`.
const IMPACT_EFFECT_DISTANCE_FORGIVENESS: f32 = 0.45;

/// port: Effect.server.IsLegalPlacement — the local hit point inside the entity's bounds grown
/// by its AntiHack padding; only a player initiator past the forgiveness is logged.
#[crate::probe::hit]
fn is_legal_placement(world: &World, info: &HitInfo, e: Entity) -> bool {
    let Some(b) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.bounds)
    else {
        return true;
    };
    let pad = antihack_padding(world, e);
    let p = info.hit_position_local - b.center;
    let ext = b.extents + rsf_physics::v3(pad, pad, pad);
    let out = |d: f32, e: f32| (d.abs() - e).max(0.0);
    let dist = (out(p.x, ext.x).powi(2) + out(p.y, ext.y).powi(2) + out(p.z, ext.z).powi(2)).sqrt();
    let inside = dist == 0.0;
    if !inside
        && dist > IMPACT_EFFECT_DISTANCE_FORGIVENESS
        && info.initiator.is_some_and(|i| world.get::<crate::entity::player::Player>(i).is_some())
    {
        let name = crate::guns::verify::short_name(world, e);
        crate::guns::verify::log(
            "EffectHack",
            &format!("Tried to run an impact effect outside of entity '{name}' bounds by {dist}m"),
        );
    }
    inside
}

/// port: Effect.server.ImpactEffect(HitInfo,string) — particle and decal from the effect
/// dictionary (the weapon's majority damage type and the hit material), the weapon's strike
/// effect, the additive explosion/fire ones.
#[crate::probe::hit]
pub fn impact_effect(world: &mut World, info: &HitInfo, strike_fx: Option<&str>) {
    let under_water = || under_still_water(world, info.hit_position_world);
    let has_water_map = water_map(world).is_some();
    if !info.do_hit_effects || !can_play_impact_effect(world.resource::<StringPool>(), has_water_map, info.hit_material, under_water) {
        return;
    }
    let material = world
        .resource::<StringPool>()
        .name(info.hit_material)
        .to_owned();
    let dt = info.damage_types.majority();
    let hit = info.hit_entity.and_then(|e| world.get::<Networkable>(e)).map(|n| n.id.0);
    let (particle, decal) = crate::rand::with_scope(world, hit, |w| (get_particle(w, dt, &material), get_decal(w, dt, &material)));
    let target = info
        .hit_entity
        .filter(|&e| world.get::<Transform>(e).is_some());
    let (pos, nrm) = (info.hit_position_local, info.hit_normal_local);
    match target {
        Some(e) => {
            // BaseEntity.GetImpactEffect: the entity's own particle wins (trees).
            let own = world
                .get::<Networkable>(e)
                .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
                .and_then(|p| p.impact_effect.clone());
            let particle = own.unwrap_or(particle);
            if !is_legal_placement(world, info, e) {
                return;
            }
            run_on(world, &particle, e, info.hit_bone, pos, nrm, info.source, 0);
            // `DoDecals` gates the decal on an entity only.
            if info.do_decals {
                run_on(world, &decal, e, info.hit_bone, pos, nrm, info.source, 0);
            }
        }
        None => {
            let (wp, wn) = (info.hit_position_world, info.hit_normal_world);
            run_at(world, &particle, wp, wn, info.source);
            run_at(world, &decal, wp, wn, info.source);
        }
    }
    if let Some(strike) = strike_fx {
        match target {
            Some(e) => run_on(world, strike, e, info.hit_bone, pos, nrm, info.source, 0),
            None => run_at(
                world,
                strike,
                info.hit_position_world,
                info.hit_normal_world,
                info.source,
            ),
        }
    }
    additive(world, info, &info.damage_types);
}

/// port: Effect.server.HandleAdditiveEffects
#[crate::probe::hit]
fn additive(world: &mut World, info: &HitInfo, d: &DamageTypes) {
    let fx = [
        (
            damage::EXPLOSION,
            "assets/bundled/prefabs/fx/impacts/additive/explosion.prefab",
        ),
        (
            damage::HEAT,
            "assets/bundled/prefabs/fx/impacts/additive/fire.prefab",
        ),
    ];
    let target = info
        .hit_entity
        .filter(|&e| world.get::<Networkable>(e).is_some());
    for (t, path) in fx {
        if !d.has(t) {
            continue;
        }
        match target {
            Some(e) => run_on(
                world,
                path,
                e,
                info.hit_bone,
                info.hit_position_local,
                info.hit_normal_local,
                info.source,
                0,
            ),
            None => run_at(
                world,
                path,
                info.hit_position_world,
                info.hit_normal_world,
                info.source,
            ),
        }
    }
}
