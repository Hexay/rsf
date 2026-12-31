//! The colliders of entities nested in a prefab (an engine's `fuel_storage`): the library lists them under the root, vanilla's
//! `Collider.ToBaseEntity` names the nested entity, and they go with it.
//! TODO(exact): these keep the root's name: a nested entity with trigger colliders only (the library marks solids), one whose
//! GameObject no children.json child fits, and the colliders a detached one has beyond its own prefab's (a city's water barrel).
//! A detached one with an overridden collider (deepsea_floatingcity4's DoorManipulator, 2 cm) has its own prefab's shape.
//! One restored from a save stands at its prefab pose.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Nested, Part, Trs};
use rsf_physics::{Collider, Owner, Vec3};

use super::colliders::{EntityColliders, EntityTriggers, owner};
use super::networkable_port::NetChildren;
use super::{Networkable, Transform};
use crate::children::templates::{Attach, ChildDef, ChildTemplates};
use crate::physics::Physics;
use crate::weapons::world_object::Parented;

/// Whose a nested GameObject's colliders are.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Child(Owner),
    /// Its entity left the hierarchy (it has its own colliders) or is dead.
    Gone,
}

/// Two places in a prefab are one GameObject's: children.json has some through the world and back.
const SAME_PLACE: f32 = 0.01;

/// Whether `n`'s collider `p` is `own`, its own prefab's, there.
fn same(n: &Nested, p: &Part, own: &Part) -> bool {
    p.chain[n.chain.len()..] == own.chain[..] && p.shape == own.shape
}

/// Whether `n` can be `child`: as many solid parts as its own prefab (their poses may be overridden), or those and more.
fn holds(lib: &ColliderLibrary, prefab: u32, n: &Nested, child: u32) -> bool {
    let (Some(all), Some(own)) = (lib.prefab(prefab), lib.prefab(child).filter(|p| !p.is_empty())) else { return false };
    let parts = n.parts.iter().filter_map(|&i| all.get(i as usize));
    own.len() == n.parts.len() || own.iter().all(|o| parts.clone().any(|p| same(n, p, o)))
}

/// The ones of `n`'s colliders `list` (into `all`) that `child`'s own prefab (`own`) brings too.
fn brought(n: &Nested, list: &[u32], all: &[Part], own: &[Part]) -> Vec<u32> {
    let known = |i: &&u32| own.len() == list.len() || all.get(**i as usize).is_some_and(|p| own.iter().any(|o| same(n, p, o)));
    list.iter().filter(known).copied().collect()
}

/// `items`' closest still free one to `pos`, taken.
fn take_closest<T>(items: &mut Vec<(T, f32)>) -> Option<T> {
    let i = items.iter().enumerate().min_by(|a, b| a.1.1.total_cmp(&b.1.1))?.0;
    Some(items.swap_remove(i).0)
}

/// The `localScale` each GameObject among `defs` with one of its own keeps when its entity leaves `root`
/// (`EntityParentSettings.TryDetachChildren`), by index into `defs`. A tree has one: the islands' `TreeEntity`s have
/// `skipDecorComponents` set (all of them, read from the bundle), their own prefabs don't.
pub fn detached_scales(world: &World, root: Entity, defs: &[ChildDef]) -> std::collections::HashMap<usize, Vec3> {
    let mut out = std::collections::HashMap::new();
    let (Some(phys), Some(prefab)) = (world.get_resource::<Physics>(), world.get::<Networkable>(root).map(|n| n.prefab_id)) else { return out };
    if !defs.iter().any(|d| d.embedded && matches!(d.attach, Attach::Loose)) {
        return out;
    }
    let at = Trs { position: Vec3::ZERO, rotation: super::bounds::instantiate_rotation(world, root), scale: super::bounds::scale_of(world, root) };
    for (n, d) in templates(&phys.library, prefab, defs).into_iter().filter(|(_, d)| matches!(d.attach, Attach::Loose)) {
        let scale = phys.library.detached(&n, &at).scale;
        let decor = world.get_resource::<crate::truth::Prefabs>().and_then(|p| p.get(d.prefab)).is_some_and(crate::populate::has_decor_scale);
        if let Some(i) = defs.iter().position(|x| std::ptr::eq(x, d)).filter(|_| decor || n.chain.iter().any(|t| t.scale != Vec3::ONE)) {
            out.insert(i, scale);
        }
    }
    out
}

/// `prefab`'s nested GameObjects, each with the template child that is its entity.
fn templates<'d>(lib: &ColliderLibrary, prefab: u32, defs: &'d [ChildDef]) -> Vec<(Nested, &'d ChildDef)> {
    let mut free: Vec<Option<Nested>> = lib.nested(prefab).into_iter().map(Some).collect();
    let mut out = Vec::new();
    for d in defs.iter().filter(|d|d.embedded && matches!(d.attach, Attach::Loose | Attach::Parent { index: 0, .. })) {
        let stands = d.prefab_pos();
        let fits = |(i, n): (usize, &Option<Nested>)| {
            let n = n.as_ref()?;
            let off = (Trs::chain_pose(&n.chain).0 - stands).length();
            (off < SAME_PLACE && holds(lib, prefab, n, d.prefab)).then_some((i, off))
        };
        let mut fitting = free.iter().enumerate().filter_map(fits).collect();
        if let Some(n) = take_closest(&mut fitting).and_then(|i: usize| free[i].take()) {
            out.push((n, d));
        }
    }
    out
}

fn fates(world: &World, e: Entity, lib: &ColliderLibrary, prefab: u32) -> Vec<(Nested, Fate)> {
    if !lib.has_nested(prefab) {
        return Vec::new();
    }
    let Some(defs) = world.get_resource::<ChildTemplates>().and_then(|t| t.get(prefab)) else { return Vec::new() };
    let mut live: Vec<(Entity, u32, Owner, Vec3)> = world.get::<NetChildren>(e).map_or(&[][..], |c| c.0.as_slice()).iter().filter_map(|&c| {
        let own = world.get::<EntityColliders>(c).is_some();
        let net = world.get::<Networkable>(c).filter(|_| !own)?;
        let pos = world.get::<Parented>(c).map(|p| p.local_pos).or_else(|| Some(world.get::<Transform>(c)?.position.into()))?;
        Some((c, net.prefab_id, owner(net.id), pos))
    }).collect();
    let fate = |(mut n, d): (Nested, &ChildDef)| {
        if matches!(d.attach, Attach::Loose) {
            n.parts = brought(&n, &n.parts, lib.prefab(prefab).unwrap_or_default(), lib.prefab(d.prefab).unwrap_or_default());
            n.triggers = brought(&n, &n.triggers, lib.triggers(prefab), lib.triggers(d.prefab));
            return (n, Fate::Gone);
        }
        let mut same = live.iter().filter(|l| l.1 == d.prefab).map(|l| (l.0, (l.3 - d.pos).length())).collect();
        let child = take_closest(&mut same).and_then(|c| live.iter().position(|l| l.0 == c)).map(|i| live.swap_remove(i).2);
        (n, child.map_or(Fate::Gone, Fate::Child))
    };
    templates(lib, prefab, &defs).into_iter().map(fate).collect()
}

/// `e`'s prefab colliders (trigger, index) whose nested entity detached or died.
pub fn gone(world: &World, e: Entity) -> Vec<(bool, u32)> {
    let (Some(phys), Some(prefab)) = (world.get_resource::<Physics>(), world.get::<Networkable>(e).map(|n| n.prefab_id)) else { return Vec::new() };
    let left = fates(world, e, &phys.library, prefab).into_iter().filter(|(_, f)| *f == Fate::Gone);
    left.flat_map(|(n, _)| n.parts.into_iter().map(|i| (false, i)).chain(n.triggers.into_iter().map(|i| (true, i)))).collect()
}

/// How many colliders `e` holds, which changes with [`gone`]; `None` when no entity is nested in its prefab.
pub fn held(world: &World, e: Entity) -> Option<usize> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.get_resource::<Physics>().filter(|p| p.library.has_nested(prefab))?;
    Some(world.get::<EntityColliders>(e).map_or(0, |c| c.0.len()) + world.get::<EntityTriggers>(e).map_or(0, |t| t.0.len()))
}

fn fate_of(fates: &[(Nested, Fate)], trigger: bool, i: usize) -> Option<Fate> {
    let has = |n: &Nested| if trigger { &n.triggers } else { &n.parts }.iter().any(|&k| k as usize == i);
    fates.iter().find(|(n, _)| has(n)).map(|f| f.1)
}

fn assign(fates: &[(Nested, Fate)], trigger: bool, out: &mut Vec<Collider>) {
    let mut i = 0;
    out.retain_mut(|c| {
        let fate = fate_of(fates, trigger, i);
        i += 1;
        if let Some(Fate::Child(o)) = fate {
            c.owner = o;
        }
        fate != Some(Fate::Gone)
    });
}

/// [`assign`] for solids that are only some of the library's parts (a shop's shutter shut or open): a nested one is the
/// collider its part places at `root`, to the bit.
fn assign_placed(fates: &[(Nested, Fate)], lib: &ColliderLibrary, parts: &[Part], root: &Trs, out: &mut Vec<Collider>) {
    for (n, fate) in fates {
        for part in n.parts.iter().filter_map(|&i| parts.get(i as usize)) {
            let Some(c) = lib.place_collider(part, root, None, 0) else { continue };
            let bounds = c.geom.aabb();
            let same = |o: &Collider| {
                let b = o.geom.aabb();
                o.layer == c.layer && b.min == bounds.min && b.max == bounds.max
            };
            let Some(at) = out.iter().position(same) else { continue };
            match fate {
                Fate::Child(o) => out[at].owner = *o,
                Fate::Gone => drop(out.remove(at)),
            }
        }
    }
}

/// `e`'s freshly placed prefab colliders, in the library's order: the nested ones named or left out. In the frame
/// `e` is created its nested entities aren't there yet: [`settle`] does it then.
pub(super) fn name(world: &World, e: Entity, lib: &ColliderLibrary, root: &Trs, solids: &mut Vec<Collider>, triggers: &mut Vec<Collider>) {
    let Some(net) = world.get::<Networkable>(e) else { return };
    let new = world.get_resource::<crate::sim::SimTime>().is_none_or(|t| t.frame == net.creation_frame);
    if new && world.get::<NetChildren>(e).is_none_or(|c| c.0.is_empty()) {
        return;
    }
    let fates = fates(world, e, lib, net.prefab_id);
    if fates.is_empty() {
        return;
    }
    let parts = lib.prefab(net.prefab_id).unwrap_or_default();
    if solids.len() == parts.len() {
        assign(&fates, false, solids);
    } else {
        assign_placed(&fates, lib, parts, root, solids);
    }
    if triggers.len() == lib.triggers(net.prefab_id).len() {
        assign(&fates, true, triggers);
    }
}

/// `e`'s nested entities are spawned (or, after a load, back from the save): their colliders take their names where they stand.
pub fn settle(world: &mut World, e: Entity) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let fates = fates(world, e, &phys.library, prefab);
    if fates.is_empty() {
        return;
    }
    if world.get::<EntityColliders>(e).is_some_and(|c| c.0.len() < phys.library.prefab(prefab).map_or(0, <[_]>::len)) {
        // placed since it was created: `name` left the missing entities' out
        return super::colliders::rebuild_colliders(world, e);
    }
    if let Some(mut c) = world.get_mut::<EntityColliders>(e).filter(|c| c.0.len() == phys.library.prefab(prefab).map_or(0, <[_]>::len)) {
        let mut i = 0;
        c.0.retain(|&h| {
            i += 1;
            match fate_of(&fates, false, i - 1) {
                Some(Fate::Child(o)) => phys.world.set_dynamic_owner(h, o),
                Some(Fate::Gone) => phys.world.remove_dynamic(h).is_none(),
                None => true,
            }
        });
    }
    if let Some(mut c) = world.get_mut::<EntityTriggers>(e).filter(|c| c.0.len() == phys.library.triggers(prefab).len()) {
        let mut i = 0;
        c.0.retain(|&h| {
            i += 1;
            match fate_of(&fates, true, i - 1) {
                Some(Fate::Child(o)) => phys.world.set_trigger_owner(h, o),
                Some(Fate::Gone) => phys.world.remove_trigger(h).is_none(),
                None => true,
            }
        });
    }
}

/// [`settle`] for a save's records once their children are linked: `BaseEntity.OnParentSpawning` destroyed each nested GameObject
/// (`isLoadingSave`), only its saved entity came back.
pub fn settle_restored(world: &mut World) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let mut q = world.query_filtered::<(Entity, &Networkable), (With<super::saved::Restored>, With<EntityColliders>)>();
    let mut es: Vec<(u64, Entity)> = q.iter(world).filter(|(_, n)| phys.library.has_nested(n.prefab_id)).map(|(e, n)| (n.id.0, e)).collect();
    es.sort_unstable();
    for (_, e) in es {
        settle(world, e);
    }
}

/// Nested entity `child` lost its colliders: the ones its parent holds for it go.
pub(super) fn remove(world: &mut World, child: Entity) {
    let Some(id) = world.get::<Networkable>(child).map(|n| owner(n.id)) else { return };
    let Some(parent) = crate::children::parent_of(world, child) else { return };
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let Some(prefab) = world.get::<Networkable>(parent).map(|n| n.prefab_id) else { return };
    if !phys.library.has_nested(prefab) {
        return;
    }
    if let Some(mut c) = world.get_mut::<EntityColliders>(parent) {
        c.0.retain(|&h| phys.world.dynamic(h).is_none_or(|c| c.owner != id) || phys.world.remove_dynamic(h).is_none());
    }
    if let Some(mut c) = world.get_mut::<EntityTriggers>(parent) {
        c.0.retain(|&h| phys.world.trigger(rsf_physics::TriggerRef::Dynamic(h)).is_none_or(|c| c.owner != id) || phys.world.remove_trigger(h).is_none());
    }
}
