//! `BasePortal.LinkPortal` and the portal and dungeon state the entities' records hold (`Restored`):
//! `targetID` / `dungeonInstance` / `timeAlive` in `ioEntity`, `baseseed` / `exitPortal` / `mapOffset`
//! in `proceduralDungeon`, with their vector fields.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{IOEntity, ProceduralDungeon};
use serde_json::Value;

use crate::deployable::ctx::is;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, FromValue, ToWorld, Vector};

/// A `BasePortal`'s link: `targetPortal` and `targetID`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PortalLink {
    pub target_portal: Option<Entity>,
    pub target_id: Option<NetId>,
}

/// port: BasePortal.LinkPortal — `targetID` from a set target; else the target from a valid id.
#[crate::probe::hit]
pub fn link_portal(world: &World, _portal: Entity, link: &mut PortalLink) {
    if let Some(t) = link.target_portal {
        link.target_id = world.get::<Networkable>(t).map(|n| n.id);
    }
    if link.target_portal.is_none()
        && let Some(id) = link.target_id
    {
        link.target_portal = world.resource::<NetIndex>().0.get(&id).copied().filter(|&e| is(world, e, "BasePortal"));
    }
}

/// `targetPortal = target; LinkPortal()`, kept in the portal's record.
pub fn link(world: &mut World, portal: Entity, target: Entity) {
    let mut l = PortalLink { target_portal: Some(target), ..stored(world, portal) };
    link_portal(world, portal, &mut l);
    store(world, portal, &l);
}

/// `HalloweenDungeon.secondsUsed`.
pub fn seconds_used(world: &World, e: Entity) -> f32 {
    io(world, e).map_or(0.0, |io| io.generic_float1)
}

pub(super) fn stored(world: &World, e: Entity) -> PortalLink {
    let id = io(world, e).map_or(0, |io| io.generic_ent_ref1.0);
    PortalLink { target_portal: None, target_id: (id != 0).then_some(NetId(id)) }
}

fn target_portal(w: &World, e: Entity) -> V {
    let _quiet = crate::probe::muted();
    let mut l = stored(w, e);
    link_portal(w, e, &mut l);
    l.target_portal.map_or(V::Null, |t| V::ent(w, t))
}

fn store(world: &mut World, e: Entity, l: &PortalLink) {
    set_io(world, e, |io| io.generic_ent_ref1 = NetworkableId(l.target_id.map_or(0, |t| t.0)));
}

fn io(world: &World, e: Entity) -> Option<&IOEntity> {
    world.get::<Restored>(e)?.0.io_entity.as_deref()
}

/// Writes a portal's fields in its record.
pub fn set_io(world: &mut World, e: Entity, set: impl FnOnce(&mut IOEntity)) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        set(r.0.io_entity.get_or_insert_with(Default::default));
    }
}

/// Writes a `ProceduralDynamicDungeon`'s fields in its record.
pub fn set_dungeon(world: &mut World, e: Entity, set: impl FnOnce(&mut ProceduralDungeon)) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        set(r.0.procedural_dungeon.get_or_insert_with(Default::default));
    }
}

impl FromProbe for PortalLink {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let this = cx.v.this().ok_or("no this")?;
        let e = cx.host()?;
        let target = this.v.get("targetPortal").ok_or("targetPortal not recorded")?;
        let target_portal = match target.as_u64() {
            Some(id) => Some(cx.world.resource::<NetIndex>().0.get(&NetId(id)).copied().ok_or("targetPortal: not built")?),
            None => None,
        };
        Ok(PortalLink { target_portal, ..stored(cx.world, e) })
    }
}

impl ToWorld for PortalLink {
    fn put(self, world: &mut World, v: &Vector) -> Result<(), String> {
        let e = crate::vector::host(world, v)?;
        store(world, e, &self);
        Ok(())
    }
}

fn of<'w, T>(w: &'w World, e: Entity, class: &str, read: impl FnOnce(&'w World) -> T) -> Option<T> {
    is(w, e, class).then(|| read(w))
}

fn dungeon<T: Default>(w: &World, e: Entity, read: impl Fn(&ProceduralDungeon) -> T) -> T {
    w.get::<Restored>(e).and_then(|r| r.0.procedural_dungeon.as_deref()).map_or_else(T::default, read)
}

inventory::submit! {
    crate::watch::Field {
        path: "baseseed",
        read: |w, e| of(w, e, "ProceduralDynamicDungeon", |w| V::Int(dungeon(w, e, |d| d.seed).into())),
        set: Some(|w, e, v| {
            let seed = u32::from_value(v).ok_or_else(|| format!("not a seed: {v}"))?;
            set_dungeon(w, e, |d| d.seed = seed);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "exitPortal",
        read: |w, e| of(w, e, "ProceduralDynamicDungeon", |w| V::Id(dungeon(w, e, |d| d.exit_portal_id.0))),
        set: Some(|w, e, v| {
            let x = id(v)?;
            set_dungeon(w, e, |d| d.exit_portal_id = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "mapOffset",
        read: |w, e| of(w, e, "ProceduralDynamicDungeon", |w| V::Floats(dungeon(w, e, |d| [d.map_offset.x, d.map_offset.y, d.map_offset.z]).to_vec())),
        set: Some(|w, e, v| {
            let p = crate::math::Vec3::from_value(v).ok_or_else(|| format!("not a Vector3: {v}"))?;
            set_dungeon(w, e, |d| d.map_offset = rsf_proto::generated::unityengine::Vector3 { x: p.x, y: p.y, z: p.z });
            Ok(())
        }),
    }
}

fn id(v: &Value) -> Result<NetworkableId, String> {
    u64::from_value(v).map(NetworkableId).ok_or_else(|| format!("not a net id: {v}"))
}

inventory::submit! {
    crate::watch::Field {
        path: "targetID",
        read: |w, e| of(w, e, "BasePortal", |w| V::Id(io(w, e).map_or(0, |io| io.generic_ent_ref1.0))),
        set: Some(|w, e, v| {
            let t = id(v)?;
            set_io(w, e, |io| io.generic_ent_ref1 = t);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "targetPortal",
        read: |w, e| of(w, e, "BasePortal", |w| stored(w, e).target_id.map(|_| target_portal(w, e)))?,
        // ours derives it from `targetID`: a target without its id (LinkPortal's pre) only `PortalLink` holds
        set: Some(|w, e, v| (target_portal(w, e).json() == *v).then_some(()).ok_or_else(|| crate::vector::fields::UNMODELLED.into())),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "dungeonInstance",
        read: |w, e| of(w, e, "HalloweenDungeon", |w| V::Id(io(w, e).map_or(0, |io| io.generic_ent_ref3.0))),
        set: Some(|w, e, v| {
            let d = id(v)?;
            set_io(w, e, |io| io.generic_ent_ref3 = d);
            Ok(())
        }),
    }
}
