//! `rsf.dumptrain` and `rsf.trainspeed`: the tap's (tools/tap/src/ScenarioTrain.cs), on our trains.

use bevy_ecs::prelude::*;
use rsf_vehicle::train_collide::StaticCollision;

use super::scenario::Find;
use super::train_move::Contents;
use super::train_sets::{car, set_of};
use super::train_signal::TrackUser;
use super::train_tick::set_mut;
use crate::base::flags;
use crate::entity::bounds::world_frame;

pub fn run(world: &mut World, args: &[String], find: Find) -> Option<String> {
    let a = |i: usize| args.get(i).map_or("", String::as_str);
    Some(match a(0) {
        "rsf.dumptrain" => {
            let lines = dump(world);
            for l in &lines {
                tracing::info!("[rsf-tap] train {l}");
            }
            let n = lines.len();
            if let Some(mut d) = world.get_resource_mut::<super::scenario::Dumps>() {
                d.0.push(lines);
            }
            format!("rsf.dumptrain {n}")
        }
        "rsf.trainspeed" => {
            let set = find(world, a(1)).and_then(|e| set_mut(world, e));
            match (set, a(2).parse()) {
                (Some(s), Ok(v)) => {
                    s.track_speed = v;
                    format!("rsf.trainspeed {}", a(1))
                }
                _ => format!("rsf.trainspeed: no car {}", a(1)),
            }
        }
        _ => return None,
    })
}

/// `RPC_WantsUncouple` with `<player>|b:<front>`.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String]) -> bool {
    let Some((player, body)) = args.first().and_then(|a| crate::scenario::rpc_arg::parse(world, a)) else { return false };
    let name_id = world.resource::<crate::truth::StringPool>().get(method);
    let msg = rsf_net::RpcMessage { entity: crate::deployable::ctx::net_id(world, e), name_id, args: body };
    super::train_couple::on_rpc(world, player, e, &msg).unwrap_or(false)
}

/// Every tagged train car's line, by tag.
pub fn dump(world: &World) -> Vec<String> {
    let Some(s) = world.get_resource::<crate::scenario::Scenario>() else { return Vec::new() };
    let mut tags: Vec<(&String, Entity)> = s.tags().0.iter().map(|(k, &e)| (k, e)).collect();
    tags.sort();
    // a car the scene spawned and something destroyed: its entity is gone, its tag stays
    tags.into_iter().filter_map(|(tag, e)| if world.get_entity(e).is_err() { Some(format!("{tag} gone")) } else { Some(format!("{tag} {}", line(world, e)?)) }).collect()
}

fn b(f: f32) -> String {
    format!("{:#010x}", f.to_bits())
}

fn bits(v: &[f32]) -> String {
    v.iter().map(|&f| b(f)).collect::<Vec<_>>().join(":")
}

fn state(s: StaticCollision) -> u8 {
    match s {
        StaticCollision::Free => 0,
        StaticCollision::StaticColliding => 1,
        StaticCollision::StayingStill => 2,
    }
}

fn held(c: &Contents) -> String {
    format!("{}:{}:{}", c.trains.len(), c.statics.len(), c.bodies.len())
}

fn line(world: &World, e: Entity) -> Option<String> {
    let (c, s, at) = (car(world, e)?, set_of(world, e)?, world.get::<TrackUser>(e)?);
    let (p, q) = world_frame(world, e);
    let index = s.cars.iter().position(|&o| o == e)?;
    Some(format!(
        "{}:{index}:{} {} {} {} {} {} {} {} {}:{} f={} r={}",
        s.cars.len(),
        u8::from(c.backwards),
        flags::get(world, e),
        b(crate::combat::state::health(world, e)),
        bits(&[s.track_speed, s.prev_track_speed, s.forces, s.mass]),
        bits(&[p.x, p.y, p.z]),
        bits(&[q.x, q.y, q.z, q.w]),
        b(at.dist),
        u8::from(c.asleep),
        state(s.front.state),
        state(s.rear.state),
        held(&c.contents[0]),
        held(&c.contents[1]),
    ))
}
