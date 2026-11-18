//! The Bradley's `rsf.dumpev` tokens: tools/tap ScenarioBradley.cs's list, same names and order
//! (floats/vectors as bits, entities as net ids, the current path's points and the interest nodes
//! `;`-joined, targets as `netid:lastSeen:damage:lastSeenPos`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::Bradley;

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

fn id(world: &World, e: Option<Entity>) -> String {
    e.and_then(|e| world.get::<crate::entity::Networkable>(e)).map_or_else(|| "0".into(), |n| n.id.0.to_string())
}

fn points(ps: &[PVec3]) -> String {
    if ps.is_empty() { "-".into() } else { ps.iter().map(|&p| v(p)).collect::<Vec<_>>().join(";") }
}

/// `crew=mounting,deployed,deploying,active,mounted,spawnedGroups`, once any of it is set.
fn crew(world: &World, c: &super::scientists::Crew) -> Option<String> {
    let active = super::scientists::active_scientist_count(world, c);
    let spawned: String = c.spawned.iter().map(|&s| if s { '1' } else { '0' }).collect();
    let any = c.mounting || c.deployed || c.deploying || active > 0 || !c.mounted.is_empty() || spawned.contains('1');
    any.then(|| format!("crew={},{},{},{active},{},{spawned}", b(c.mounting), b(c.deployed), b(c.deploying), c.mounted.len()))
}

/// The tokens after the common `ev` fields.
pub fn tokens(world: &World, e: Entity, h: &Bradley) -> String {
    let fields: [(&str, String); 23] = [
        ("currentPathIndex", h.index.to_string()),
        ("pathLooping", b(h.looping)),
        ("destination", v(h.destination)),
        ("finalDestination", v(h.final_destination)),
        ("throttle", f(h.throttle)),
        ("turning", f(h.turning)),
        ("leftThrottle", f(h.left)),
        ("rightThrottle", f(h.right)),
        ("brake", b(h.brake)),
        ("nextPatrolTime", f(h.next_patrol_time)),
        ("nextEngagementPathTime", f(h.next_engagement_path_time)),
        ("currentSpeedZoneLimit", f(h.speed_zone_limit)),
        ("turretAimVector", v(h.aim)),
        ("desiredAimVector", v(h.desired_aim)),
        ("topTurretAimVector", v(h.top_aim)),
        ("desiredTopTurretAimVector", v(h.desired_top_aim)),
        ("mainGunTarget", id(world, h.main_gun_target)),
        ("nextFireTime", f(h.next_fire_time)),
        ("numBursted", h.num_bursted.to_string()),
        ("nextCoaxTime", f(h.next_coax_time)),
        ("numCoaxBursted", h.num_coax_bursted.to_string()),
        ("nextTopTurretTime", f(h.next_top_turret_time)),
        ("numberOfScientistsToSpawn", h.scientists_to_spawn.to_string()),
    ];
    let mut t: Vec<String> = fields.iter().map(|(k, x)| format!("{k}={x}")).collect();
    t.push(format!("vel={} health={}", v(h.vel), f(crate::combat::state::health(world, e))));
    t.push(format!("path={}", points(&h.path)));
    // the tap reads RuntimePath's `interestNodes` field: a BasePath (launch site) lists none
    t.push(format!("interest={}", points(h.patrol.as_ref().filter(|p| !p.base).map_or(&[][..], |p| &p.interest))));
    let targets: Vec<String> = h.targets.iter().map(|x| format!("{}:{}:{}:{}", id(world, Some(x.entity)), f(x.last_seen_time), f(x.damage), v(x.last_seen_position))).collect();
    t.push(format!("targets={}", if targets.is_empty() { "-".into() } else { targets.join(";") }));
    let p = &h.parts;
    t.push(format!("turret={} cannon={} coax={} topyaw={} toppitch={}", q(p[0]), q(p[1]), q(p[2]), q(p[3]), q(p[4])));
    t.extend(world.get::<super::scientists::Crew>(e).and_then(|c| crew(world, c)));
    t.join(" ")
}
