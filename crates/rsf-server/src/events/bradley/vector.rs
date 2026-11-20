//! The vector harness's view of the Bradley (crate::vector): `BradleyAPC.TargetInfo` is a pooled
//! plain class with no host to locate it from, so its vectors carry it by value (the `this` node's
//! fields) and [`Target`] decodes from them (docs/net/PROBES.md § Vectors, component nodes).

use bevy_ecs::prelude::World;

use super::Target;
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector};

/// Fields the probe did not record are ones the fn's closure never reads (its packet): they get
/// placeholders.
impl FromProbe for Target {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let n = cx.this_node().ok_or("this: no TargetInfo node")?;
        fn get<T: FromValue>(n: &rsf_vectors::Node, k: &str, unread: T) -> Result<T, String> {
            n.v.get(k).map_or(Ok(unread), |x| T::from_value(x).ok_or_else(|| format!("this.{k}: {x}")))
        }
        let entity = match n.v.get("entity").and_then(|x| x.as_u64()) {
            Some(id) => cx.world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied().ok_or_else(|| format!("net id {id} not built"))?,
            None if n.v.contains_key("entity") => return Err("this.entity: null".into()),
            None => bevy_ecs::entity::Entity::PLACEHOLDER,
        };
        Ok(Target {
            entity,
            last_seen_time: get(n, "lastSeenTime", 0.0)?,
            last_seen_position: get(n, "lastSeenPosition", rsf_physics::Vec3::ZERO)?,
            damage: get(n, "damageReceivedFrom", 0.0)?,
        })
    }
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "BradleyAPC.sightUpdateRate", read: |_| crate::probe::V::F32(super::targets::SIGHT_UPDATE_RATE), set: None }
}

/// `TargetInfo.IsVisible`'s invoker: `now` is `Time.time`.
pub fn is_visible(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let t = Target::from_probe(&mut Cx::new(world, v), "this")?;
    let now = crate::determinism::start::time(world);
    Ok(Some(Json::Bool(super::targets::is_visible(&t, now))))
}
