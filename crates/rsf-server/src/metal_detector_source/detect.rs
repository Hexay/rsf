//! What a metal detector asks of a source (`IMetalDetectable`) and does to it, on
//! `small::metal_detector_port`'s functions. A source killed since has no spots left.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::MetalDetectorSource;
use crate::deployable::small::metal_detector_port::{self as port, MetalSource, SourceEffect};
use crate::entity::{Networkable, Transform, kill, network, spawn};
use crate::math::unity::{add_v, scale_v};
use crate::truth::StringPool;

/// `Detected`'s default `maxRange`.
const MAX_RANGE: f32 = 0.2;
const DEEPSEA_SOURCE: u32 = 1_791_061_997;
const FLAG: &str = "assets/prefabs/tools/metaldetector/metal_detector_flag.entity.prefab";
const FLAG_DEEPSEA: &str = "assets/prefabs/tools/metaldetector/metal_detector_flag_deepsea.entity.prefab";
const FLAG_EFFECT: &str = "assets/prefabs/tools/metaldetector/effects/metaldetectorplaceflag.prefab";

fn source(world: &World, e: Entity) -> MetalSource {
    let s = world.get::<MetalDetectorSource>(e).cloned().unwrap_or_default();
    MetalSource {
        position: world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into()),
        min_sources: super::MIN_SOURCES,
        max_sources: super::MAX_SOURCES,
        spawn_radius_min: super::RADIUS.0,
        spawn_radius_max: super::RADIUS.1,
        spawn_radius_buffer: super::RADIUS_BUFFER,
        spawn_radius: s.radius,
        spawn_locations: s.locations.into_iter().map(Into::into).collect(),
    }
}

/// `IsValidSource`. TODO(exact): `MetalDetectorMissionSource`'s, valid only for a player on its mission.
pub fn is_valid_source(world: &World, e: Entity) -> bool {
    world.get::<MetalDetectorSource>(e).is_some() && port::is_valid_source()
}

/// `GetScanLocations`.
pub fn locations(world: &World, e: Entity) -> Vec<Vec3> {
    port::spawn_locations(&source(world, e)).to_vec()
}

/// `GetRadius`.
pub fn radius(world: &World, e: Entity) -> f32 {
    port::spawn_radius(&source(world, e))
}

/// `GetNearestPosition`.
pub fn nearest_position(world: &World, e: Entity, to: Vec3) -> Vec3 {
    port::find_nearest_sub_source(&source(world, e), to)
}

/// `VerifyScanPosition`: the spot, when `pos` is at one the player stands next to.
pub fn verify_scan_position(world: &World, e: Entity, player: Vec3, pos: Vec3) -> Option<Vec3> {
    let (ok, spot) = port::verify_sweet_spot_position(&source(world, e), player, pos);
    ok.then_some(spot)
}

/// `Detected`: the spot gives way to a flag; the last one kills the source.
pub fn detected(world: &mut World, e: Entity, spot: Vec3) {
    let flag = if world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == DEEPSEA_SOURCE) { FLAG_DEEPSEA } else { FLAG };
    let mut s = source(world, e);
    let effects = port::remove_sweet_spot_and_create_flag(&mut s, spot, MAX_RANGE);
    if let Some(mut c) = world.get_mut::<MetalDetectorSource>(e) {
        c.locations = s.spawn_locations.into_iter().map(Into::into).collect();
    }
    for fx in effects {
        match fx {
            SourceEffect::Kill => kill::kill(world, e),
            SourceEffect::CreateFlag(at) => create_flag(world, flag, at),
            SourceEffect::SendNetworkUpdateImmediate if world.get_entity(e).is_ok() => network::send_network_update_immediate(world, e),
            _ => {}
        }
    }
}

/// port: MetalDetectorSource.CreateFlag
#[crate::probe::hit]
fn create_flag(world: &mut World, flag: &str, at: Vec3) {
    let yaw = crate::rand::range_int(world, "MetalDetectorSource.CreateFlag", 0, 360) as f32;
    let prefab = world.resource::<StringPool>().get(flag);
    spawn::create_entity(world, prefab, at.into(), crate::math::Vec3::new(0.0, yaw, 0.0));
    let up = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
    crate::combat::effects::run_at(world, FLAG_EFFECT, add_v(at, scale_v(up, 0.1)), up, 0);
}
