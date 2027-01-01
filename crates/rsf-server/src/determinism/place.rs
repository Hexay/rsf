//! tools/tap InvokeOrder.Where: an invoke sender's GameObject hierarchy and position bits, the
//! start list's sort and phase key.

use bevy_ecs::prelude::*;

use crate::entity::bounds::{WorldTransform, rotation_of, scale_of};
use crate::entity::map_spawn::SceneFields;
use crate::entity::{Networkable, Transform};
use crate::math::unity::transform::{Local, world_position};
use crate::truth::bones::{BoneTree, Bones};
use crate::truth::{Prefabs, StringPool};

/// Parent links followed at most: a parent cycle can't recurse forever.
const MAX_DEPTH: u8 = 16;

/// The place of `e`'s invoke of `method`: a vehicle's `#<net id>` (it settles during vanilla's boot),
/// else [`sender_where`]. Parented senders need `truth::bones::get` loaded.
pub(crate) fn entity_place(world: &World, e: Entity, method: &str) -> Option<String> {
    let net = world.get::<Networkable>(e)?;
    world.get::<Transform>(e)?;
    if world.resource::<Prefabs>().get(net.prefab_id)?.is("BaseVehicle") {
        return Some(format!("#{}", net.id.0));
    }
    sender_where(world, e, method)
}

/// tools/tap InvokeOrder.Where itself, vehicles too: the sender's [`hierarchy`] and `transform.position`
/// bits; a child Buoyancy's sleep check is sent from that child's GameObject.
pub(crate) fn sender_where(world: &World, e: Entity, method: &str) -> Option<String> {
    let t = world.get::<Transform>(e)?;
    // vanilla's sender is the InvokeHandler singleton (determinism/start_list.rs blackboard_rows)
    if method == crate::animal::brain::CLEAN_EXPIRED_FACTS {
        return Some(place_bits("/InvokeHandler", rsf_physics::Vec3::ZERO));
    }
    let up = hierarchy(world, e, 0)?;
    if let Some((path, nodes)) = (method == crate::item_physics::buoyant::CHECK_SLEEP).then(|| crate::item_physics::buoyant::child(world, e)).flatten() {
        let mut c = chain(world, e, 0);
        c.extend_from_slice(nodes);
        return Some(place_bits(&format!("{up}/{path}"), world_position(&c)));
    }
    let pos = match crate::children::parent_bone_of(world, e) {
        Some(_) => world_position(&chain(world, e, 0)),
        None => t.position.into(),
    };
    if method == crate::io::no_players_reset::CHECK {
        return Some(place_bits(&format!("{up}/{}", crate::io::no_players_reset::OBJECT), pos));
    }
    Some(place_bits(&up, pos))
}

/// `e`'s GameObject path: a world item's `<shortname> (world)` (WorldItem.InitializeItem renames
/// its GameObject), a map entity's scene name, else its prefab path, under its parent's bone when
/// parented (`SetParent` moves the GameObject there).
fn hierarchy(world: &World, e: Entity, depth: u8) -> Option<String> {
    let net = world.get::<Networkable>(e)?;
    let item = world.get::<crate::entity::world_item::WorldItem>(e);
    if let Some(def) = item.and_then(|w| world.resource::<crate::truth::ItemDefinitions>().get(w.0.itemid)) {
        return Some(format!("/{} (world)", def.shortname));
    }
    if let Some(go) = world.get::<SceneFields>(e).and_then(|s| s.go_path.as_deref()) {
        return Some(go.to_owned());
    }
    let name = world.resource::<StringPool>().name(net.prefab_id);
    let up = crate::children::parent_bone_of(world, e).filter(|_| depth < MAX_DEPTH);
    match up.and_then(|(p, bone)| Some((hierarchy(world, p, depth + 1)?, bone_nodes(world, p, bone)))) {
        Some((up, bones)) => Some(format!("{up}{}/{name}", bones.iter().map(|(n, _)| format!("/{n}")).collect::<String>())),
        None => Some(format!("/{name}")),
    }
}

/// [`chain`] of `e` itself, for `Transform`'s direction and point functions.
pub(crate) fn world_chain(world: &World, e: Entity) -> Vec<Local> {
    chain(world, e, 0)
}

/// `e`'s transform chain, root first: a restored child's `Transform` is local to its parent's
/// bone; a root's, or a `Parented`/`WorldTransform` one's, is already world.
fn chain(world: &World, e: Entity, depth: u8) -> Vec<Local> {
    let own = Local {
        position: world.get::<Transform>(e).map_or(Default::default(), |t| t.position.into()),
        rotation: rotation_of(world, e),
        scale: scale_of(world, e),
    };
    let world_pose = world.get::<crate::weapons::world_object::Parented>(e).is_some() || world.get::<WorldTransform>(e).is_some();
    let Some((p, bone)) = crate::children::parent_bone_of(world, e).filter(|_| !world_pose && depth < MAX_DEPTH) else { return vec![own] };
    let mut out = chain(world, p, depth + 1);
    // gotcha: a top transform bones.json doesn't list (cave_lift's lift_shaft_mine) counts as identity
    out.extend(bone_nodes(world, p, bone).into_iter().filter_map(|(_, l)| l));
    out.push(own);
    out
}

/// The transforms from `parent`'s root GameObject down to its bone `bone` (`Model.FindBone`'s
/// target; bones.json's transform parents), root first, each with its local pose when dumped;
/// empty for the root or a bone bones.json lacks.
pub(crate) fn bone_nodes(world: &World, parent: Entity, bone: u32) -> Vec<(&str, Option<Local>)> {
    let (Some(net), Some(bones), Some(tree)) = (world.get::<Networkable>(parent), world.get_resource::<Bones>(), world.get_resource::<BoneTree>()) else {
        return Vec::new();
    };
    let (Some(model), Some(tree)) = (bones.0.get(&net.prefab_id), tree.0.get(&net.prefab_id)) else { return Vec::new() };
    let pool = world.resource::<StringPool>();
    let target = pool.name(model.find(bone).0);
    let Some(mut at) = tree.0.iter().find(|(n, _)| !target.is_empty() && n.eq_ignore_ascii_case(target)) else { return Vec::new() };
    let root = pool.name(net.prefab_id).rsplit('/').next().unwrap_or("").trim_end_matches(".prefab");
    let local = |n: &crate::truth::bones::Node| n.local.map(|l| Local { position: l.pos, rotation: l.rot, scale: n.scale });
    let mut out = vec![(at.0.as_str(), local(at.1))];
    while let Some(p) = at.1.parent.as_deref() {
        match tree.0.get_key_value(p) {
            Some(next) if !out.iter().any(|(n, _)| *n == next.0.as_str()) => {
                at = next;
                out.push((at.0.as_str(), local(at.1)));
            }
            // the topmost parent: the root GameObject itself (named for its prefab) or an unlisted transform
            _ => {
                if !p.eq_ignore_ascii_case(root) {
                    out.push((p, None));
                }
                break;
            }
        }
    }
    out.reverse();
    out
}

/// Components whose invokes ours files under their entity; their GameObject is the entity's or, for
/// a child Buoyancy, below it (`census::log_lines` keys vanilla's by that entity).
pub(crate) const COMPONENTS: &[&str] = &["Buoyancy", "PlayerInventory", "RootMotionPlayer", "BlackboardComponent", "PersistentTimer", "DestroyOutsideMonument", "NoPlayersIOReset"];

/// InvokeOrder's sender type: a component invoke's (`Buoyancy.CheckSleepState`,
/// `PlayerInventory.UpdatedVisibleHolsteredItems`) is the component's, not its entity's `type_name`.
/// `RootMotionPlayer.PlayServer` invokes on its `baseEntity`, `PersistentTimer.Start` on its `owner`:
/// the entity's type.
pub(crate) fn sender_type<'a>(type_name: &'a str, method: &str) -> &'a str {
    match log_type(type_name, method) {
        "RootMotionPlayer" | "PersistentTimer" => type_name,
        t => t,
    }
}

/// InvokeLog's type column (det-invokes.txt): the delegate's target, a component's for every [`COMPONENTS`] method.
pub(crate) fn log_type<'a>(type_name: &'a str, method: &str) -> &'a str {
    let declaring = method.split_once('.').map_or("", |(t, _)| t);
    COMPONENTS.iter().find(|&&c| c == declaring).copied().unwrap_or(type_name)
}

/// The place of a root entity: its GameObject (the prefab path) and position bits.
pub(crate) fn place(path: &str, t: &Transform) -> String {
    place_bits(&format!("/{path}"), t.position.into())
}

/// A GameObject hierarchy path (`/`-led) and a position's bits.
pub(crate) fn place_bits(hierarchy: &str, p: rsf_physics::Vec3) -> String {
    let b = |v: f32| format!("{:08x}", v.to_bits());
    format!("{hierarchy}@{},{},{}", b(p.x), b(p.y), b(p.z))
}
