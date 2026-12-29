//! ProtoBuf messages as [`H::Msg`] handles over rsf-proto's structs, for the generated
//! `proto_bind.rs` (`rsre emit --bind`: one [`Slot`] get/set per field). A `Pool.Get` is a new
//! message; a sub-message read is a path into its parent, so a write through it lands there, and a
//! message assigned to a field moves into it (its handle then names that field).

use std::any::Any;
use std::rc::Rc;

use bevy_ecs::prelude::Entity;
use rsf_emit::unbound;
use rsf_proto::generated::global::{ItemId, NetworkableId};
use rsf_proto::generated::unityengine::{Vector3, Vector4};
use rsf_physics::Vec3;
use rsf_unity::unity::{Vec4, color::vec4};

use super::{EcsCx, H};
use crate::entity::NetId;

type Step = Rc<dyn Fn(&mut dyn Any) -> Option<&mut dyn Any>>;

pub(super) enum Place {
    Own(Box<dyn Any>),
    /// A field of the message handle `.0` names (`None` while unset).
    In(u32, Step),
}

/// A field of a ProtoBuf message as emitted code reads and writes it (`V`).
pub(super) trait Slot: Sized + 'static {
    type V;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> Self::V;
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: Self::V);
}

impl EcsCx<'_> {
    pub(super) fn new_msg<M: Any + Default>(&mut self) -> H {
        self.own(Box::new(M::default()))
    }

    pub(super) fn own(&mut self, m: Box<dyn Any>) -> H {
        self.msgs.push(Place::Own(m));
        H::Msg(self.msgs.len() as u32 - 1)
    }

    pub(super) fn slot_get<M: Any, S: Slot>(&mut self, this: H, f: fn(&mut M) -> &mut S) -> S::V {
        S::read(self, this, f)
    }

    pub(super) fn slot_set<M: Any, S: Slot>(&mut self, this: H, f: fn(&mut M) -> &mut S, v: S::V) {
        S::write(self, this, f, v)
    }

    fn place(&mut self, i: u32) -> Option<&mut dyn Any> {
        let step = match &self.msgs[i as usize] {
            Place::Own(_) => None,
            Place::In(_, s) => Some(s.clone()),
        };
        match step {
            None => match &mut self.msgs[i as usize] {
                Place::Own(b) => Some(&mut **b),
                Place::In(..) => None,
            },
            Some(s) => {
                let Place::In(p, _) = self.msgs[i as usize] else { return None };
                s(self.place(p)?)
            }
        }
    }

    /// Message `h` as an `M`; vanilla would throw on a null or a missing sub-message.
    pub(super) fn with_msg<M: Any, R>(&mut self, h: H, f: impl FnOnce(&mut M) -> R) -> R {
        let H::Msg(i) = h else { unbound(&format!("msg: {h:?} is not a {}", std::any::type_name::<M>())) };
        match self.place(i).and_then(|a| a.downcast_mut::<M>()) {
            Some(m) => f(m),
            None => unbound(&format!("msg: no {} at {h:?}", std::any::type_name::<M>())),
        }
    }

    /// Message `h` taken out to move into a field; `None` when it already sits in one.
    fn take_own(&mut self, h: H) -> Option<Box<dyn Any>> {
        let H::Msg(i) = h else { return None };
        let slot = &mut self.msgs[i as usize];
        match std::mem::replace(slot, Place::In(u32::MAX, Rc::new(|_| None))) {
            Place::Own(b) => Some(b),
            p => {
                *slot = p;
                None
            }
        }
    }
}

macro_rules! copy_slots {
    ($($t:ty),*) => {$(
        impl Slot for $t {
            type V = $t;
            fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> $t {
                cx.with_msg(this, |m| *f(m))
            }
            fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: $t) {
                cx.with_msg(this, |m| *f(m) = v)
            }
        }
    )*};
}
copy_slots!(bool, i32, u32, i64, u64, f32, f64);

impl Slot for Vector3 {
    type V = Vec3;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> Vec3 {
        cx.with_msg(this, |m| {
            let v = f(m);
            rsf_physics::v3(v.x, v.y, v.z)
        })
    }
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: Vec3) {
        cx.with_msg(this, |m| *f(m) = Vector3 { x: v.x, y: v.y, z: v.z })
    }
}

impl Slot for Vector4 {
    type V = Vec4;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> Vec4 {
        cx.with_msg(this, |m| {
            let v = f(m);
            vec4(v.x, v.y, v.z, v.w)
        })
    }
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: Vec4) {
        cx.with_msg(this, |m| *f(m) = Vector4 { x: v.x, y: v.y, z: v.z, w: v.w })
    }
}

/// An id as the entity it names (`Networkable.ID` binds the same way); 0 or unknown is null.
impl Slot for NetworkableId {
    type V = H;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> H {
        let id = cx.with_msg(this, |m| f(m).0);
        H::of(cx.world.resource::<crate::entity::NetIndex>().0.get(&NetId(id)).copied())
    }
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: H) {
        let id = match v {
            H::Null => 0,
            H::Ent(e) => net_id(cx, e),
            _ => unbound(&format!("NetworkableId from {v:?}")),
        };
        cx.with_msg(this, |m| f(m).0 = id)
    }
}

pub(super) fn net_id(cx: &EcsCx, e: Entity) -> u64 {
    cx.world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0)
}

impl Slot for String {
    type V = H;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> H {
        H::Str(Box::leak(cx.with_msg(this, |m| f(m).clone()).into_boxed_str()))
    }
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: H) {
        let s = match v {
            H::Null => String::new(),
            H::Str(s) => s.to_string(),
            _ => unbound(&format!("string from {v:?}")),
        };
        cx.with_msg(this, |m| *f(m) = s)
    }
}

impl Slot for Option<String> {
    type V = H;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> H {
        cx.with_msg(this, |m| f(m).clone()).map_or(H::Null, |s| H::Str(Box::leak(s.into_boxed_str())))
    }
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: H) {
        let s = match v {
            H::Null => None,
            H::Str(s) => Some(s.to_string()),
            _ => unbound(&format!("string from {v:?}")),
        };
        cx.with_msg(this, |m| *f(m) = s)
    }
}

/// An item uid: no Item handle yet.
impl Slot for ItemId {
    type V = H;
    fn read<M: Any>(_: &mut EcsCx, _: H, _: fn(&mut M) -> &mut Self) -> H {
        unbound("ProtoBuf ItemId field")
    }
    fn write<M: Any>(_: &mut EcsCx, _: H, _: fn(&mut M) -> &mut Self, _: H) {
        unbound("ProtoBuf ItemId field")
    }
}

/// A `bytes` field: no `ArraySegment<byte>` handle yet.
impl Slot for Option<Vec<u8>> {
    type V = H;
    fn read<M: Any>(_: &mut EcsCx, _: H, _: fn(&mut M) -> &mut Self) -> H {
        unbound("ProtoBuf bytes field (ArraySegment)")
    }
    fn write<M: Any>(_: &mut EcsCx, _: H, _: fn(&mut M) -> &mut Self, _: H) {
        unbound("ProtoBuf bytes field (ArraySegment)")
    }
}

impl<C: Any> Slot for Option<Box<C>> {
    type V = H;
    fn read<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self) -> H {
        if !cx.with_msg(this, |m| f(m).is_some()) {
            return H::Null;
        }
        let H::Msg(p) = this else { unreachable!() };
        cx.msgs.push(Place::In(p, field_step(f)));
        H::Msg(cx.msgs.len() as u32 - 1)
    }
    fn write<M: Any>(cx: &mut EcsCx, this: H, f: fn(&mut M) -> &mut Self, v: H) {
        if v == H::Null {
            return cx.with_msg(this, |m| *f(m) = None);
        }
        let Some(b) = cx.take_own(v) else { unbound(&format!("msg: {v:?} already sits in a field")) };
        let Ok(c) = b.downcast::<C>() else { unbound(&format!("msg: {v:?} is not a {}", std::any::type_name::<C>())) };
        cx.with_msg(this, |m| *f(m) = Some(c));
        let (H::Msg(p), H::Msg(i)) = (this, v) else { unreachable!() };
        cx.msgs[i as usize] = Place::In(p, field_step(f));
    }
}

fn field_step<M: Any, C: Any>(f: fn(&mut M) -> &mut Option<Box<C>>) -> Step {
    Rc::new(move |a: &mut dyn Any| a.downcast_mut::<M>().and_then(|m| f(m).as_deref_mut()).map(|c| c as &mut dyn Any))
}

/// A repeated field: no List binding yet.
impl<T: 'static> Slot for Vec<T> {
    type V = H;
    fn read<M: Any>(_: &mut EcsCx, _: H, _: fn(&mut M) -> &mut Self) -> H {
        unbound("ProtoBuf repeated field (List)")
    }
    fn write<M: Any>(_: &mut EcsCx, _: H, _: fn(&mut M) -> &mut Self, _: H) {
        unbound("ProtoBuf repeated field (List)")
    }
}
