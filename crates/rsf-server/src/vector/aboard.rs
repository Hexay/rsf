//! What a boat's vectors record that no restore takes from a save: the parent of a player aboard, and the time the
//! boat was made.

use bevy_ecs::prelude::World;
use rsf_vectors::Vector;
use serde_json::Value;

use super::FromValue;
use crate::entity::player::Player;
use crate::math::unity::{builtins::euler3, euler_angles};
use crate::parent::Parent;
use crate::vehicle::{Mounted, Vehicle};

/// Parents each recorded player whose save names a node as its parent, at the saved local pose. A seated one keeps the
/// pose its seat gives it (`vehicle::mount::rider_pose`).
pub fn parent(world: &mut World, v: &Vector) -> Result<(), String> {
    for n in v.pre.nodes.iter().filter(|n| n.ty == "BasePlayer") {
        let (Some(id), Some(save)) = (n.id, n.save.as_deref()) else { continue };
        let r = super::scope::decode(save)?;
        let (Some(uid), Some(pose)) = (r.parent.as_deref().map(|p| p.uid.0).filter(|&p| p != 0), r.base_entity.as_deref()) else { continue };
        if !v.pre.nodes.iter().any(|n| n.id == Some(uid)) {
            continue;
        }
        let player = super::net_entity(world, &id.into())?.ok_or("no player")?;
        let entity = super::net_entity(world, &uid.into())?.ok_or("no parent")?;
        if world.get::<Mounted>(player).is_some() {
            continue;
        }
        let (local, rot) = (crate::math::Vec3::from_proto(&pose.pos), crate::math::Vec3::from_proto(&pose.rot));
        let facing = n.v.get("transform.rotation").and_then(<rsf_physics::Quat as FromValue>::from_value);
        let Some(mut p) = world.get_mut::<Player>(player) else { continue };
        p.parent = Some(Parent { entity, uid, local: local.into(), turn: euler3(rot.x, rot.y, rot.z) });
        if let Some(q) = facing {
            p.transform_yaw = euler_angles(q).y;
        }
    }
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "boatSpawnTime",
        read: |w, e| {
            let boat = w.get::<Vehicle>(e).filter(|_| crate::deployable::ctx::is(w, e, "PlayerBoat"))?;
            Some(boat.boat_spawn_time.unwrap_or(0.0).into())
        },
        set: Some(|w, e, j: &Value| {
            let t = <f32 as FromValue>::from_value(j).ok_or_else(|| format!("can't decode {j}"))?;
            w.get_mut::<Vehicle>(e).ok_or("no Vehicle")?.boat_spawn_time = Some(t);
            Ok(())
        }),
    }
}
