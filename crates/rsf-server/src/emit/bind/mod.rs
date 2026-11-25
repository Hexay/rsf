//! The hand-written binding: vanilla objects as [`H`] handles over the ECS [`World`]; each `impl T_X`
//! binds one vanilla type once (`rsre emit --bind` gives the rest empty impls: unbound). Fields go
//! to the same component accessors the hand ports use, and calls to the hand ports, so a vector run
//! checks one emitted body at a time (research/emit/CORE.md § Handles).

mod combat;
mod entity;
mod net;
mod player;
mod transform;

use bevy_ecs::prelude::{Entity, World};
use rsf_emit::{Core, unbound};

pub use net::subscribers;

/// A vanilla reference as emitted code holds it: an entity is its ECS id, whatever its class
/// (BaseNetworkable … BasePlayer); classes are checked against truth's type chain. The other
/// handles name an engine object by the entity that owns it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum H {
    Null,
    Ent(Entity),
    Str(&'static str),
    /// Its `transform` / `_transformHandle`.
    Tf(Entity),
    /// Its `net` (`Network.Networkable`).
    Net(Entity),
    /// Its `net.group`.
    Group(Entity),
    /// Its `net.group.subscribers`.
    Subs(Entity),
    Conn(crate::net::ConnId),
}

impl H {
    pub fn of(e: Option<Entity>) -> Self {
        e.map_or(Self::Null, Self::Ent)
    }
}

pub struct EcsCx<'w> {
    pub world: &'w mut World,
}

/// Classes every entity is an instance of, above the truth chain's `BaseNetworkable`.
const ROOTS: &[&str] = &["BaseNetworkable", "BaseMonoBehaviour", "FacepunchBehaviour", "UnityEngine.MonoBehaviour", "UnityEngine.Behaviour", "UnityEngine.Component", "UnityEngine.Object", "System.Object"];

impl<'w> EcsCx<'w> {
    pub fn new(world: &'w mut World) -> Self {
        Self { world }
    }

    /// The live entity a handle names; anything else is a binding gap.
    pub fn e(&self, h: H) -> Entity {
        match h {
            H::Ent(e) if self.world.get_entity(e).is_ok() => e,
            _ => unbound(&format!("entity handle {h:?}")),
        }
    }

    /// Unity's `obj != null`: a despawned entity compares equal to null.
    pub fn alive(&self, h: H) -> bool {
        match h {
            H::Null => false,
            H::Ent(e) | H::Tf(e) | H::Net(e) | H::Group(e) | H::Subs(e) => self.world.get_entity(e).is_ok(),
            H::Str(_) | H::Conn(_) => true,
        }
    }

    fn is_a(&self, e: Entity, ty: &str) -> bool {
        ROOTS.contains(&ty) || crate::deployable::ctx::is(self.world, e, ty)
    }
}

impl Core for EcsCx<'_> {
    type R = H;

    fn null() -> H {
        H::Null
    }

    fn isinst(&mut self, x: H, ty: &'static str) -> H {
        match x {
            H::Null => H::Null,
            H::Ent(e) if self.world.get::<crate::entity::Networkable>(e).is_some() => if self.is_a(e, ty) { x } else { H::Null },
            _ => unbound(&format!("isinst {ty} ({x:?})")),
        }
    }

    fn str(&mut self, s: &'static str) -> H {
        H::Str(s)
    }
}
