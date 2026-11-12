//! The heli's `rsf.dumpev` tokens: tools/tap ScenarioHeli.cs's `name=value` list, same names and
//! order (floats/vectors as bits, lists as counts, entities as net ids; the target list as
//! `netid:lastSeen:visibleFor:nextLOS`). Fields of parts not ported yet print vanilla's initial values.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::PatrolHeli;

fn f(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn v(p: PVec3) -> String {
    format!("{},{},{}", f(p.x), f(p.y), f(p.z))
}

fn q(r: Quat) -> String {
    format!("{},{},{},{}", f(r.x), f(r.y), f(r.z), f(r.w))
}

fn b(x: bool) -> String {
    if x { "True" } else { "False" }.into()
}

/// The tokens after the common `ev` fields.
pub fn tokens(world: &World, e: Entity, h: &PatrolHeli) -> String {
    let ai: [(&str, String); 48] = [
        ("_currentState", (h.state as i32).to_string()),
        ("destination", v(h.destination)),
        ("interestZoneOrigin", v(h.interest_zone_origin)),
        ("throttleSpeed", f(h.throttle_speed)),
        ("targetThrottleSpeed", f(h.target_throttle_speed)),
        ("moveSpeed", f(h.move_speed)),
        ("rotationSpeed", f(h.rotation_speed)),
        ("maxRotationSpeed", f(h.max_rotation_speed)),
        ("targetRotation", q(h.target_rotation)),
        ("_lastMoveDir", v(h.last_move_dir)),
        ("pushVec", v(h.push_vec)),
        ("targetWindVec", v(h.target_wind_vec)),
        ("destination_min_dist", f(h.destination_min_dist)),
        ("hasInterestZone", b(h.has_interest_zone)),
        ("isRetiring", b(h.is_retiring)),
        ("isDead", b(h.is_dead)),
        ("hasAimTarget", b(h.has_aim_target)),
        ("_aimTarget", v(h.aim_target)),
        ("aimDoorSide", b(h.aim_door_side)),
        ("movementLockingAiming", b(h.movement_locking_aiming)),
        ("currentOrbitDistance", f(h.current_orbit_distance)),
        ("currentOrbitTime", f(h.current_orbit_time)),
        ("orbitPointsReached", h.orbit_points_reached.to_string()),
        ("hasEnteredOrbit", b(h.has_entered_orbit)),
        ("breakingOrbit", b(h.breaking_orbit)),
        ("orbitStartTime", f(h.orbit_start_time)),
        ("maxOrbitDuration", f(h.max_orbit_duration)),
        ("arrivalTime", f(h.arrival_time)),
        ("_visitedMonuments", h.visited.len().to_string()),
        ("restrictedPatrolSize", b(h.restricted_patrol_size)),
        ("numRocketsLeft", h.num_rockets_left.to_string()),
        ("lastRocketTime", f(h.last_rocket_time)),
        ("useNapalm", b(h.use_napalm)),
        ("puttingDistance", b(h.putting_distance)),
        ("strafe_target_position", v(h.strafe_target_position)),
        ("get_out_of_strafe_distance", f(h.get_out_of_strafe_distance)),
        ("lastStrafeTime", f(h.last_strafe_time)),
        ("lastNapalmTime", f(h.last_napalm_time)),
        ("lastDamageTime", f(h.last_damage_time)),
        ("spawnTime", f(h.spawn_time)),
        ("_targetList", h.targets.len().to_string()),
        ("dangerZones", "0".into()),
        ("noGoZones", "0".into()),
        ("reachedSpinoutLocation", b(h.reached_spinout_location)),
        ("deathTimeout", f(h.death_timeout)),
        ("didImpact", b(h.did_impact)),
        ("forceTerrainPushback", b(h.force_terrain_pushback)),
        ("leftTubeFiredLast", b(h.left_tube_fired_last)),
    ];
    let health = crate::combat::state::health(world, e);
    let weak = crate::events::raw_field(world, e, "weakspots")
        .and_then(|w| w.as_array().map(|a| a.iter().filter_map(|s| s.get("health")?.as_f64()).map(|x| f(x as f32)).collect::<Vec<_>>().join(",")))
        .unwrap_or_default();
    let id = |e: Option<Entity>| e.and_then(|e| world.get::<crate::entity::Networkable>(e)).map_or(0, |n| n.id.0);
    let gun = |p: &str, g: &super::guns::Gun| {
        format!(
            "{p}._target={} {p}.lastBurstTime={} {p}.lastFireTime={} {p}.lastSeenTargetTime={} {p}.targetVisible={}",
            id(g.target), f(g.last_burst), f(g.last_fire), f(g.last_seen), b(g.visible)
        )
    };
    let targets: Vec<String> = h.targets.iter().map(|t| format!("{}:{}:{}:{}", id(Some(t.ply)), f(t.last_seen), f(t.visible_for), f(t.next_los))).collect();
    let targets = if targets.is_empty() { "-".into() } else { targets.join(",") };
    let ai: Vec<String> = ai.iter().map(|(k, x)| format!("{k}={x}")).collect();
    format!("{} health={} weakspots={weak} targets={targets} {} {}", ai.join(" "), f(health), gun("L", &h.guns[0]), gun("R", &h.guns[1]))
}
