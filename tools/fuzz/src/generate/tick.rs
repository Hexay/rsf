//! Junk ticks: the server's `lastReceivedTick` with adversarial fields, delta-encoded against it
//! so exactly the mutated fields travel.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::{InputMessage, ItemId, ModelState, NetworkableId, PlayerTick};
use rsf_proto::generated::unityengine::Vector3;
use rsf_server::entity::Transform;
use rsf_server::entity::player::Player;

use crate::probe::{encode, player};
use crate::rng::{FLOATS, Rng};
use crate::view::View;

fn edge_vec(rng: &mut Rng, around: &Vector3) -> Vector3 {
    let mut f = |base: f32| {
        if rng.chance(0.5) {
            *rng.pick(&FLOATS).unwrap_or(&f32::NAN)
        } else {
            base + (rng.below(2001) as f32 - 1000.0) * if rng.chance(0.2) { 1000.0 } else { 0.01 }
        }
    };
    Vector3 { x: f(around.x), y: f(around.y), z: f(around.z) }
}

struct Standing {
    base: PlayerTick,
    first: bool,
    t: PlayerTick,
    here: Vector3,
}

/// The server's baseline and a copy standing at the player's server position.
fn standing(world: &World, conn: u64) -> Option<Standing> {
    let e = player(world, conn)?;
    let pos = world.get::<Transform>(e)?.position;
    let p = world.get::<Player>(e)?;
    let base = p.ticks.baseline.clone();
    let mut t = base.clone();
    let here = Vector3 { x: pos.x, y: pos.y, z: pos.z };
    t.position = here.clone();
    t.eye_pos = Vector3 { y: pos.y + 1.5, ..here.clone() };
    Some(Standing { base, first: p.last_tick_time.is_none(), t, here })
}

/// A valid tick that makes item `uid` the active one, so its held entity takes RPCs.
pub fn equip(world: &World, conn: u64, uid: u64) -> Option<Vec<u8>> {
    let mut s = standing(world, conn)?;
    s.t.active_item = ItemId(uid);
    encode(&s.t, &s.base, s.first)
}

/// `None` without a player.
pub fn junk(world: &mut World, conn: u64, view: &View, rng: &mut Rng) -> Option<(Vec<u8>, String)> {
    let Standing { base, first, mut t, here } = standing(world, conn)?;
    let mut fields = Vec::new();
    for _ in 0..rng.range(1, 4) {
        let f = rng.below(10);
        fields.push(f);
        match f {
            0 => t.position = edge_vec(rng, &here),
            1 => t.eye_pos = edge_vec(rng, &here),
            2 => {
                let input = t.input_state.get_or_insert_with(Default::default);
                input.aim_angles = edge_vec(rng, &Vector3::default());
                input.mouse_delta = edge_vec(rng, &Vector3::default());
            }
            3 => {
                let input = t.input_state.get_or_insert_with(|| Box::new(InputMessage::default()));
                input.buttons = rng.u64() as i32;
            }
            4 => {
                let ms = t.model_state.get_or_insert_with(|| Box::new(ModelState::default()));
                ms.flags = rng.u64() as i32;
                ms.pose_type = rng.u64() as i32;
                ms.ladder_type = rng.u64() as i32;
            }
            5 => {
                let ms = t.model_state.get_or_insert_with(|| Box::new(ModelState::default()));
                ms.water_level = *rng.pick(&FLOATS).unwrap_or(&f32::NAN);
                ms.look_dir = edge_vec(rng, &Vector3::default());
                ms.inherited_velocity = edge_vec(rng, &Vector3::default());
                ms.ducking = *rng.pick(&FLOATS).unwrap_or(&f32::NAN);
                ms.guide_position = edge_vec(rng, &here);
                ms.guide_prefab = rng.u64() as u32;
            }
            6 => {
                let id = match rng.below(3) {
                    0 => rng.pick(&view.items).copied().unwrap_or(0),
                    1 => rng.pick(&view.entities).copied().unwrap_or(0),
                    _ => rng.u64(),
                };
                t.active_item = ItemId(id);
            }
            7 => {
                let id = if rng.chance(0.7) { rng.pick(&view.entities).copied().unwrap_or(0) } else { rng.u64() };
                t.parent_id = NetworkableId(id);
            }
            8 => t.delta_ms = *rng.pick(&[0, 1, u32::MAX, 1 << 31, 100_000]).unwrap_or(&0),
            _ => {
                t.input_state = None;
                t.model_state = None;
            }
        }
    }
    let raw = encode(&t, &base, first)?;
    Some((raw, format!("tick:{fields:?}")))
}
