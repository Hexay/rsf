//! tools/tap InvokeOrder.Where: an invoke sender's GameObject hierarchy and position bits, the
//! start list's sort and phase key.

use bevy_ecs::prelude::*;

use crate::entity::map_spawn::SceneFields;
use crate::entity::{Networkable, Transform};
use crate::truth::{Prefabs, StringPool};

/// A networked entity's place: a world item's `<shortname> (world)` (WorldItem.InitializeItem
/// renames its GameObject), a map entity's scene name, a vehicle's `#<net id>` (it settles during
/// vanilla's boot), else its prefab path.
pub(crate) fn entity_place(world: &World, e: Entity) -> Option<String> {
    let net = world.get::<Networkable>(e)?;
    let t = world.get::<Transform>(e)?;
    let info = world.resource::<Prefabs>().get(net.prefab_id)?;
    let item = world.get::<crate::entity::world_item::WorldItem>(e);
    if let Some(def) = item.and_then(|w| world.resource::<crate::truth::ItemDefinitions>().get(w.0.itemid)) {
        return Some(place_at(&format!("/{} (world)", def.shortname), t));
    }
    Some(match world.get::<SceneFields>(e).and_then(|s| s.go_path.as_deref()) {
        _ if info.is("BaseVehicle") => format!("#{}", net.id.0),
        Some(go) => place_at(go, t),
        None => place(world.resource::<StringPool>().name(net.prefab_id), t),
    })
}

/// InvokeOrder's sender type: a component invoke's (`Buoyancy.CheckSleepState`) is the
/// component's, not its entity's `type_name`.
pub(crate) fn sender_type<'a>(type_name: &'a str, method: &str) -> &'a str {
    if method.starts_with("Buoyancy.") { "Buoyancy" } else { type_name }
}

/// The place of a root entity: its GameObject (the prefab path) and position bits.
pub(crate) fn place(path: &str, t: &Transform) -> String {
    place_at(&format!("/{path}"), t)
}

/// [`place`] for a GameObject hierarchy path (`/`-led): a map entity's scene name.
fn place_at(hierarchy: &str, t: &Transform) -> String {
    let b = |v: f32| format!("{:08x}", v.to_bits());
    format!("{hierarchy}@{},{},{}", b(t.position.x), b(t.position.y), b(t.position.z))
}
