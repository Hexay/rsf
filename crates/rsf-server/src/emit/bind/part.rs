//! A field of a class the hand binding has no impl for, through the vector harness's member paths
//! (`watch::Field`: the paths a vector's `pre` restores and its `post` reads), for the generated
//! `field_bind.rs`. `this` is an entity (the path is the field) or a component of one
//! ([`H::Part`]: `at.field`, as `myAI.destination`).
//! Gotcha: the harness restores and reads state through these same paths, so a wrong path mapping
//! cancels out here; a run that used one is marked ([`EcsCx::via_registry`], research/emit/CORE.md).

use bevy_ecs::prelude::{Entity, World};
use rsf_emit::unbound;
use serde_json::Value;

use super::{EcsCx, H};
use crate::probe::{RecArg as _, V, inventory};
use crate::vector::FromValue;
use crate::watch::Field;

fn path(this: H, name: &str) -> (Entity, String) {
    match this {
        H::Ent(e) => (e, name.to_string()),
        H::Part(e, at) => (e, format!("{at}.{name}")),
        _ => unbound(&format!("field {name} of {this:?}")),
    }
}

fn fields(p: &str) -> impl Iterator<Item = &'static Field> + '_ {
    inventory::iter::<Field>().filter(move |f| f.path == p)
}

fn read(world: &World, e: Entity, p: &str) -> Option<V> {
    crate::vector::fields::read_v(world, e, p).map(|v| v.resolved(world))
}

/// A field's value as emitted code types it.
pub(super) trait PartVal: Sized {
    fn from_part(cx: &EcsCx, e: Entity, p: &str) -> Self;
    /// From a recorded value: an [`H::Obj`] field (`obj.rs`).
    fn from_json(cx: &EcsCx, v: &Value, p: &str) -> Self;
    fn to_json(&self, cx: &EcsCx) -> Value;
}

macro_rules! value_parts {
    ($($t:ty),*) => {$(
        impl PartVal for $t {
            fn from_part(cx: &EcsCx, e: Entity, p: &str) -> Self {
                let v = read(&cx.world, e, p).unwrap_or_else(|| unbound(&format!("member path {p}")));
                Self::from_json(cx, &v.json(), p)
            }
            fn from_json(_: &EcsCx, v: &Value, p: &str) -> Self {
                <$t>::from_value(v).unwrap_or_else(|| unbound(&format!("member path {p}: {v}")))
            }
            fn to_json(&self, cx: &EcsCx) -> Value {
                (&crate::probe::Arg(self)).probe_arg().map_or(Value::Null, |v| v.resolved(&cx.world).json())
            }
        }
    )*};
}
value_parts!(bool, u8, i32, u32, i64, u64, f32, f64, rsf_physics::Vec3, rsf_physics::Quat);

macro_rules! unbound_parts {
    ($($t:ty),*) => {$(
        impl PartVal for $t {
            fn from_part(_: &EcsCx, _: Entity, p: &str) -> Self {
                unbound(&format!("member path {p}: {} value", stringify!($t)))
            }
            fn from_json(_: &EcsCx, _: &Value, p: &str) -> Self {
                unbound(&format!("member path {p}: {} value", stringify!($t)))
            }
            fn to_json(&self, _: &EcsCx) -> Value {
                unbound(concat!("member path value: ", stringify!($t)))
            }
        }
    )*};
}
unbound_parts!(rsf_unity::unity::Vec2, rsf_unity::unity::Ray, rsf_unity::unity::Bounds, rsf_unity::unity::Matrix4x4);

/// A nullable (`Vector3?`): null is `None`.
impl<T: PartVal> PartVal for Option<T> {
    fn from_part(cx: &EcsCx, e: Entity, p: &str) -> Self {
        match read(&cx.world, e, p) {
            Some(V::Null) => None,
            _ => Some(T::from_part(cx, e, p)),
        }
    }
    fn from_json(cx: &EcsCx, v: &Value, p: &str) -> Self {
        (!v.is_null()).then(|| T::from_json(cx, v, p))
    }
    fn to_json(&self, cx: &EcsCx) -> Value {
        self.as_ref().map_or(Value::Null, |v| v.to_json(cx))
    }
}

/// An entity by net id, else a part when the path only prefixes others (`myAI.leftGun`).
impl PartVal for H {
    fn from_part(cx: &EcsCx, e: Entity, p: &str) -> Self {
        match read(&cx.world, e, p) {
            Some(V::Null) => H::Null,
            Some(V::Id(id)) => H::of(cx.world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied()),
            Some(v) => unbound(&format!("member path {p}: {v:?} is not a reference")),
            None if inventory::iter::<Field>().any(|f| f.path.strip_prefix(p).is_some_and(|r| r.starts_with('.'))) => {
                H::Part(e, Box::leak(p.to_string().into_boxed_str()))
            }
            None => unbound(&format!("member path {p}")),
        }
    }
    fn from_json(cx: &EcsCx, v: &Value, p: &str) -> Self {
        match v {
            Value::Null => H::Null,
            v => match v.as_u64() {
                Some(id) => H::of(cx.world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied()),
                None => unbound(&format!("member path {p}: {v} is not a reference")),
            },
        }
    }
    fn to_json(&self, cx: &EcsCx) -> Value {
        match *self {
            H::Null => Value::Null,
            H::Ent(e) => V::ent(&cx.world, e).resolved(&cx.world).json(),
            h => unbound(&format!("member path value {h:?}")),
        }
    }
}

/// A brain owner's by-name accessors (`animal::brain::vector`, `npc::brain::vector`).
struct BrainOwner {
    read: BrainRead,
    set: BrainSet,
}

type BrainRead = fn(&mut World, Entity, &str, &[&str]) -> serde_json::Map<String, Value>;
type BrainSet = fn(&mut World, Entity, &str, &str, &Value) -> Option<Result<(), String>>;

const ANIMAL: BrainOwner = BrainOwner { read: crate::animal::brain::vector::read, set: crate::animal::brain::vector::set };
const NPC: BrainOwner = BrainOwner { read: crate::npc::brain::vector::read, set: crate::npc::brain::vector::set };

/// `this`'s entity and owner when `ty` is a Gen2 or Gen1 brain part: its state lives on the brain, so
/// its owner reads and writes it, not the registry (research/emit/FIELDS.md § Entry).
fn brain_part(this: H, ty: &str) -> Option<(Entity, BrainOwner)> {
    let e = match this {
        H::Ent(e) | H::Part(e, _) => e,
        _ => return None,
    };
    if crate::animal::brain::vector::PARTS.contains(&ty) {
        Some((e, ANIMAL))
    } else if crate::npc::brain::vector::PARTS.contains(&ty) {
        Some((e, NPC))
    } else {
        None
    }
}

impl EcsCx<'_> {
    /// [`Self::part_get`] of a field declared on vanilla type `ty` (short name).
    pub(super) fn part_get_of<T: PartVal>(&mut self, this: H, ty: &str, name: &str) -> T {
        if let Some((e, o)) = brain_part(this, ty)
            && let Some(v) = (o.read)(&mut self.world, e, ty, &[name]).remove(name)
        {
            return T::from_json(self, &v, name);
        }
        self.part_get(this, name)
    }

    /// [`Self::part_set`] of a field declared on vanilla type `ty` (short name).
    pub(super) fn part_set_of<T: PartVal>(&mut self, this: H, ty: &str, name: &str, v: T) {
        if let Some((e, o)) = brain_part(this, ty) {
            let json = v.to_json(self);
            match (o.set)(&mut self.world, e, ty, name, &json) {
                Some(r) => return r.unwrap_or_else(|err| unbound(&format!("brain field {ty}.{name}: {err}"))),
                None => return self.part_set(this, name, T::from_json(self, &json, name)),
            }
        }
        self.part_set(this, name, v)
    }

    pub(super) fn part_get<T: PartVal>(&mut self, this: H, name: &str) -> T {
        if matches!(this, H::Obj | H::Item(_)) {
            return self.obj_get(this, name);
        }
        self.via_registry = true;
        let (e, p) = path(this, name);
        T::from_part(self, e, &p)
    }

    pub(super) fn part_set<T: PartVal>(&mut self, this: H, name: &str, v: T) {
        if matches!(this, H::Obj | H::Item(_)) {
            return self.obj_set(this, name, v);
        }
        self.via_registry = true;
        let (e, p) = path(this, name);
        let json = v.to_json(self);
        let set = fields(&p).filter(|f| (f.read)(&self.world, e).is_some()).find_map(|f| f.set).unwrap_or_else(|| unbound(&format!("member path {p}: no setter")));
        // a setter may restore through a probed port (`disabled` → SetEnabled): a field store records nothing
        let _untraced = crate::probe::muted();
        set(&mut self.world, e, &json).unwrap_or_else(|err| unbound(&format!("member path {p}: {err}")));
    }
}
