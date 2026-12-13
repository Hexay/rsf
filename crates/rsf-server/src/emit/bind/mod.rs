//! The hand-written binding: vanilla objects as [`H`] handles over the ECS [`World`]; each `impl T_X`
//! binds one vanilla type once (`rsre emit --bind` gives the rest empty impls: unbound). Fields go
//! to the same component accessors the hand ports use, and calls to the hand ports, so a vector run
//! checks one emitted body at a time (research/emit/CORE.md § Handles).

// first: the hand impls below invoke its `T_X_generated!()` macros (textual scope)
#[macro_use]
#[allow(non_snake_case, clippy::all)]
mod hand_fields {
    include!("../generated/hand_fields.rs");
}

mod combat;
mod deep_sea;
mod entity;
mod flags;
mod fridge;
mod hit;
mod item;
mod msg;
mod net;
mod obj;
mod part;
mod player;
mod rc;
mod save;
mod senses;
mod statics;
mod transform;
mod turret;
mod vehicle;

#[allow(non_snake_case, clippy::all)]
mod proto {
    #[allow(unused_imports)]
    use super::{EcsCx, H};
    use crate::emit::traits::*;
    use rsf_proto::generated::protobuf as P;
    #[allow(unused_imports)]
    use rsf_physics::{Quat, Vec3};
    #[allow(unused_imports)]
    use rsf_unity::unity::Vec4;
    include!("../generated/proto_bind.rs");
}

#[allow(non_snake_case, clippy::all)]
mod fields {
    #[allow(unused_imports)]
    use super::{EcsCx, H};
    use crate::emit::traits::*;
    #[allow(unused_imports)]
    use rsf_physics::{Quat, Vec3};
    #[allow(unused_imports)]
    use rsf_unity::unity::{Bounds, Color, Matrix4x4, Ray, Vec2, Vec4};
    include!("../generated/field_bind.rs");
}

pub use save::SaveArg;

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
    /// A `HitInfo` the cx holds (`EcsCx::hold_hit`).
    Hit(u32),
    /// A ProtoBuf message the cx holds, or a field of one (`msg.rs`).
    Msg(u32),
    /// The `SaveInfo` the cx holds (`EcsCx::hold_save`).
    Save,
    /// A `FlagsUpdateScope` the cx holds (`flags.rs`).
    Scope(u32),
    /// A component of an entity at its member path (`myAI`, `~AIHelicopterAnimation`; `part.rs`).
    Part(Entity, &'static str),
    /// The vector's by-value `this`, a plain class with no host (`AStarNode`; `obj.rs`).
    Obj,
    /// An `OBB` value the cx holds (`deep_sea.rs`).
    Obb(u32),
    /// `Network.Net.sv`, and its `visibility` manager (`net.rs`).
    Server,
    Visibility,
    /// A recorded by-value `Item`: its index among the vector's item nodes (`item.rs`).
    Item(u32),
    /// An `ItemDefinition` by itemid, and its `condition`.
    Def(i32),
    DefCond(i32),
    /// A static `ObjectWorkQueue<AutoTurret>` (`turret.rs`).
    TurretQueue(crate::autoturret::schedule::WorkQueue),
}

impl H {
    pub fn of(e: Option<Entity>) -> Self {
        e.map_or(Self::Null, Self::Ent)
    }
}

/// The world an [`EcsCx`] binds: a `&World` caller's cx ([`EcsCx::shared`]) runs only members that
/// read; one that writes is a binding gap there (`unbound`), never a silent no-op.
pub enum Wa<'w> {
    Mut(&'w mut World),
    Ref(&'w World),
}

impl std::ops::Deref for Wa<'_> {
    type Target = World;
    fn deref(&self) -> &World {
        match self {
            Wa::Mut(w) => w,
            Wa::Ref(w) => w,
        }
    }
}

impl std::ops::DerefMut for Wa<'_> {
    fn deref_mut(&mut self) -> &mut World {
        match self {
            Wa::Mut(w) => w,
            Wa::Ref(_) => unbound("a member that writes the world, from a shared-world cx"),
        }
    }
}

pub struct EcsCx<'w> {
    pub world: Wa<'w>,
    /// `transform.hasChanged`, which ours holds no flag for: vanilla's pre value, then what the body set.
    has_changed: std::collections::HashMap<Entity, bool>,
    hits: Vec<crate::combat::hit::HitInfo>,
    obbs: Vec<rsf_physics::vanilla::Obb>,
    msgs: Vec<msg::Place>,
    save: Option<(crate::entity::save::SaveInfo, H)>,
    scopes: Vec<crate::entity::flags_port::FlagsUpdateScope>,
    /// [`H::Obj`]'s fields: the vector's `pre` values.
    obj: Option<serde_json::Map<String, serde_json::Value>>,
    /// [`H::Item`]s' fields, likewise.
    items: Vec<serde_json::Map<String, serde_json::Value>>,
    /// A field went through the harness's member paths (`part.rs`): the run isn't independent.
    pub via_registry: bool,
    /// The vanilla method whose emitted body runs: its `Random` draws' site (`crate::rand`).
    pub site: &'static str,
}

/// Classes every entity is an instance of, above the truth chain's `BaseNetworkable`.
const ROOTS: &[&str] = &["BaseNetworkable", "BaseMonoBehaviour", "FacepunchBehaviour", "UnityEngine.MonoBehaviour", "UnityEngine.Behaviour", "UnityEngine.Component", "UnityEngine.Object", "System.Object"];

impl<'w> EcsCx<'w> {
    pub fn new(world: &'w mut World) -> Self {
        Self::on(Wa::Mut(world))
    }

    pub fn shared(world: &'w World) -> Self {
        Self::on(Wa::Ref(world))
    }

    fn on(world: Wa<'w>) -> Self {
        Self { world, has_changed: Default::default(), hits: Vec::new(), obbs: Vec::new(), msgs: Vec::new(), save: None, scopes: Vec::new(), obj: None, items: Vec::new(), via_registry: false, site: "" }
    }

    pub fn hold_hit(&mut self, h: crate::combat::hit::HitInfo) -> H {
        self.hits.push(h);
        H::Hit(u32::try_from(self.hits.len() - 1).unwrap_or_else(|_| unbound("hit count")))
    }

    /// The vector's pre values of the engine state ours doesn't model (as the hand invokers read them).
    pub fn seed(&mut self, v: &crate::vector::Vector) {
        for n in &v.pre.nodes {
            let (Some(id), Some(c)) = (n.id, n.v.get("transform.hasChanged").and_then(serde_json::Value::as_bool)) else { continue };
            if let Some(&e) = self.world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)) {
                self.has_changed.insert(e, c);
            }
        }
        self.obj = v.this().filter(|n| n.id.is_none() && n.at.is_none()).map(|n| n.v.clone());
        self.items = crate::vector::items::nodes(v, crate::vector::items::ITEM).map(|n| n.v.clone()).collect();
    }

    /// The live entity a handle names (a part's host: one GameObject); anything else is a binding gap.
    pub fn e(&self, h: H) -> Entity {
        match h {
            H::Ent(e) | H::Part(e, _) if self.world.get_entity(e).is_ok() => e,
            _ => unbound(&format!("entity handle {h:?}")),
        }
    }

    /// Unity's `obj != null`: a despawned entity compares equal to null.
    pub fn alive(&self, h: H) -> bool {
        match h {
            H::Null => false,
            H::Ent(e) | H::Tf(e) | H::Net(e) | H::Group(e) | H::Subs(e) | H::Part(e, _) => self.world.get_entity(e).is_ok(),
            H::Str(_) | H::Conn(_) | H::Hit(_) | H::Msg(_) | H::Save | H::Scope(_) | H::Obj | H::Obb(_) | H::Server | H::Visibility | H::Item(_) | H::Def(_) | H::DefCond(_) | H::TurretQueue(_) => true,
        }
    }

    /// A virtual call's target: the index in `types` (the classes with a body of it) of the first class in
    /// `this`'s chain, most derived first; `usize::MAX` when none is (the generated arm leaves it unbound).
    pub(super) fn dispatch(&self, this: H, types: &[&str]) -> usize {
        let H::Ent(_) = this else { unbound(&format!("virtual call on {this:?}")) };
        let e = self.e(this);
        let p = crate::deployable::ctx::prefab(&self.world, e).unwrap_or_else(|| unbound("virtual call on an entity with no prefab"));
        p.chain.iter().map(String::as_str).chain(ROOTS.iter().copied()).find_map(|c| types.iter().position(|t| *t == c)).unwrap_or(usize::MAX)
    }

    fn is_a(&self, e: Entity, ty: &str) -> bool {
        ROOTS.contains(&ty) || crate::deployable::ctx::is(&self.world, e, ty)
    }
}

/// The `+rsf.trace` record `#[port(this = …)]` opens for `tag`, so the emitted body's callees
/// nest under it as the hand port's do (`rsf_vectors::check::Trace`).
pub(crate) fn open_record(world: &World, tag: &'static str, this: H) -> Option<crate::probe::Call> {
    let e = match this {
        H::Ent(e) | H::Part(e, _) => Some(e),
        _ => None,
    };
    crate::probe::open(tag, true, e.is_none(), || None, |s| {
        if let Some(e) = e {
            s.ent = crate::probe::ent(world, e);
            s.user = crate::probe::user(world, e);
        }
    })
}

impl Core for EcsCx<'_> {
    type R = H;

    fn null() -> H {
        H::Null
    }

    // the callee's `+rsf.trace` record, as its hand port's `#[hit]` opens one (the vector check nests
    // callees by it). TODO(emit): its args and return, as `#[hit]` records them
    fn routed<T>(&mut self, tag: &'static str, this: Option<H>, f: impl FnOnce(&mut Self) -> T) -> T {
        let _call = open_record(&self.world, tag, this.unwrap_or(H::Null));
        f(self)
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
