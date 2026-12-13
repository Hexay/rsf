//! The generated table (`generated/table.rs`) as vector invokers: arguments decoded
//! as the hand ports' invokers decode them (`vector::Dec`), `this` as an [`H::Ent`], the emitted body
//! run on [`EcsCx`], its return encoded as theirs (`vector::ret_json`).

use std::collections::HashSet;

use bevy_ecs::prelude::{Entity, World};

use super::bind::{open_record, EcsCx, H};
use super::emitted::*;
use crate::probe::{RecArg as _, RecEnt as _, SkipArg as _, V};
use crate::vector::{Json, Vector};

/// A vector call of an emitted body (`vector::Invoker::call`'s shape).
pub type Call = fn(&mut World, &Vector) -> Result<Option<Json>, String>;

/// An emitted fn's return as the hand port's probe records it (`#[hit]`'s `Arg(&ret).probe_arg()`).
pub trait Ret {
    fn v(&self, world: &World) -> Option<V>;

    fn json(&self, world: &World) -> Option<Json> {
        crate::vector::ret_json(world, self.v(world))
    }
}

impl Ret for () {
    fn v(&self, _: &World) -> Option<V> {
        None
    }
}

macro_rules! probed_ret {
    ($($t:ty),*) => {$(
        impl Ret for $t {
            fn v(&self, _: &World) -> Option<V> {
                (&crate::probe::Arg(self)).probe_arg()
            }
        }
    )*};
}
probed_ret!(bool, i8, u8, i16, u16, i32, u32, i64, u64, f32, f64, rsf_physics::Vec3, rsf_physics::Quat);

/// As the hand port typed it: an entity `Option<Entity>`, `GetSubscribers` its `Option<Vec<ConnId>>`,
/// a `Connection` an `Option<ConnId>`; a Transform or Networkable handle no port returns.
impl Ret for H {
    fn v(&self, world: &World) -> Option<V> {
        let e: Option<Entity> = match *self {
            H::Ent(e) => Some(e),
            H::Null => None,
            H::Str(s) => return Some(V::Str(s.to_string())),
            H::Subs(e) => return (&crate::probe::Arg(&super::bind::subscribers(world, e))).probe_arg(),
            H::Conn(c) => return (&crate::probe::Arg(&Some(c))).probe_arg(),
            H::Tf(_) | H::Net(_) | H::Group(_) | H::Hit(_) | H::Msg(_) | H::Save | H::Scope(_) | H::Part(..) | H::Obj | H::Obb(_) | H::Server | H::Visibility | H::Item(_) | H::Def(_) | H::DefCond(_) | H::TurretQueue(_) => return None,
        };
        (&crate::probe::Arg(&e)).probe_arg().or_else(|| crate::probe::EntOf(&e).probe_ent())
    }
}

/// A decoded argument as the emitted fn takes it (`table.rs` kinds, `rsre emit`'s `Rt`); a value
/// reference (`Hit`) is held by the cx and passed as its handle.
pub trait Adopt<D> {
    type Out;
    fn adopt(&mut self, d: D) -> Self::Out;
}

/// A reference arg: an entity's net id, or a recorded item / definition (`vector::items`).
pub enum RefArg {
    Ent(Option<Entity>),
    Item(u32),
    Def(i32),
}

impl crate::vector::FromProbe for RefArg {
    fn from_probe(cx: &mut crate::vector::Cx, name: &str) -> Result<Self, String> {
        use crate::vector::items;
        let a = cx.v.args.get(name);
        if a.is_some_and(|a| a.get("itemid").is_some()) {
            return items::itemid_arg(cx, name).map(RefArg::Def);
        }
        if a.is_some_and(|a| a.get("item").is_some()) {
            let k = items::index(cx, name, items::ITEM, "item")?.ok_or_else(|| format!("arg {name}: null"))?;
            return u32::try_from(k).map(RefArg::Item).map_err(|_| format!("arg {name}: index"));
        }
        <Option<Entity> as crate::vector::FromProbe>::from_probe(cx, name).map(RefArg::Ent)
    }
}

impl Adopt<RefArg> for EcsCx<'_> {
    type Out = H;
    fn adopt(&mut self, d: RefArg) -> H {
        match d {
            RefArg::Ent(e) => H::of(e),
            RefArg::Item(k) => H::Item(k),
            RefArg::Def(id) => H::Def(id),
        }
    }
}

impl Adopt<crate::combat::hit::HitInfo> for EcsCx<'_> {
    type Out = H;
    fn adopt(&mut self, d: crate::combat::hit::HitInfo) -> H {
        self.hold_hit(d)
    }
}

impl Adopt<super::bind::SaveArg> for EcsCx<'_> {
    type Out = H;
    fn adopt(&mut self, d: super::bind::SaveArg) -> H {
        self.hold_save(d)
    }
}

macro_rules! same_dec {
    ($($t:ty),*) => {$(
        impl Adopt<$t> for EcsCx<'_> {
            type Out = $t;
            fn adopt(&mut self, d: $t) -> $t {
                d
            }
        }
    )*};
}
same_dec!(bool, i8, u8, i16, u16, i32, u32, i64, u64, f32, Option<f32>, rsf_physics::Vec3, rsf_physics::Quat);

/// `table.rs` kind names → (decoded type, emitted type).
#[allow(non_camel_case_types, dead_code)]
mod kinds {
    pub type I8 = i8;
    pub type U8 = u8;
    pub type I16 = i16;
    pub type U16 = u16;
    pub type I32 = i32;
    pub type U32 = u32;
    pub type I64 = i64;
    pub type U64 = u64;
    pub type Bool = bool;
    pub type F32 = f32;
    pub type OptF32 = Option<f32>;
    pub type Vec3 = rsf_physics::Vec3;
    pub type Quat = rsf_physics::Quat;
    pub type Ref = super::RefArg;
    pub type Hit = crate::combat::hit::HitInfo;
    pub type Save = crate::emit::bind::SaveArg;
    pub type ByRef = ();
    pub type Unsupported = ();
}

static VIA_REGISTRY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn mark_via_registry(v: &Vector) {
    VIA_REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{} {}", v.f, v.src));
}

/// The vectors (`run::Report` keys) whose emitted run bound a field through the harness's own
/// member paths (`bind/part.rs`), so a pass there isn't independent of the harness; drained.
pub fn via_registry() -> HashSet<String> {
    std::mem::take(&mut *VIA_REGISTRY.lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect()
}

/// Runs `body`; a binding gap or an emitter `todo!` comes back as a skip reason, not a failure.
fn guarded<R>(body: impl FnOnce() -> R) -> Result<R, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).map_err(|p| {
        let s = p.downcast_ref::<String>().map(String::as_str).or_else(|| p.downcast_ref::<&str>().copied()).unwrap_or("");
        if s.starts_with(rsf_emit::UNBOUND) || s.starts_with("not yet implemented: emit") {
            s.chars().take(120).collect()
        } else {
            std::panic::resume_unwind(p)
        }
    })
}

// an `unrunnable` row's arg kinds have no decoder, so its body must not mention them
macro_rules! call_body {
    (unrunnable, $f:ident, $name:literal, $w:ident, $vec:ident, $($v:ident $p:literal : $t:ident $($out:ident)?),*) => {{
        let _ = ($w, $vec);
        Err("emit: a parameter or return has no Rust type".into())
    }};
    // a `ref`/`out` param (`… out`) starts at its recorded entry value; what the body leaves in it isn't compared
    ($kind:ident, $f:ident, $name:literal, $w:ident, $vec:ident, $($v:ident $p:literal : $t:ident $($out:ident)?),*) => {{
        #[allow(unused_imports)]
        use crate::vector::{DecArg as _, DecSkip as _};
        let mut dcx = crate::vector::Cx::new(&*$w, $vec);
        let this = call_body!(@this $kind, dcx);
        $(let $v = (&crate::vector::Dec::<kinds::$t>::new()).dec(&mut dcx, $p)?;)*
        let rec = open_record($w, $name, this);
        let (r, msg, via, out) = guarded(|| {
            let cx = &mut EcsCx::new($w);
            cx.site = $name;
            cx.seed($vec);
            $(let mut $v = cx.adopt($v);)*
            let r = call_body!(@call $kind, $f, cx, this, $(call_body!(@pass $v $($out)?)),*);
            (r, cx.saved_msg(), cx.via_registry, cx.this_out(this))
        })?;
        if let Some(m) = msg {
            crate::vector::put_chain_msg(m);
        }
        if let Some(o) = out {
            crate::vector::items::put_this(o);
        }
        if via {
            mark_via_registry($vec);
        }
        crate::probe::exit(rec, || r.v($w));
        Ok(r.json($w))
    }};
    // a component `this` (no net id) is its host's part at the recorded member path; with no
    // `at` it is a plain class by value
    (@this this, $dcx:ident) => {
        match $dcx.this_at() {
            Ok(at) => H::Part($dcx.host()?, Box::leak(at.to_string().into_boxed_str())),
            Err(_) if crate::vector::items::this_is($dcx.v, crate::vector::items::ITEM) => H::Item(0),
            Err(_) if $dcx.this_node().is_some() => H::Obj,
            Err(_) => H::Ent((&crate::vector::Dec::<Entity>::new()).dec(&mut $dcx, "__this")?),
        }
    };
    (@this static, $dcx:ident) => { H::Null };
    (@pass $v:ident) => { $v };
    (@pass $v:ident out) => { &mut $v };
    (@call this, $f:ident, $cx:ident, $this:expr, $($a:expr),*) => { $f($cx, $this, $($a),*) };
    (@call static, $f:ident, $cx:ident, $this:expr, $($a:expr),*) => {{ let _ = $this; $f($cx, $($a),*) }};
}

macro_rules! emit_table {
    ($($name:literal => $f:ident, $kind:ident, ($($v:ident $p:literal : $t:ident $($out:ident)?),*);)*) => {
        /// The emitted fn for vanilla `f`, as a vector [`Call`].
        #[allow(unreachable_patterns, unused_variables, unused_mut, clippy::let_unit_value, clippy::unit_arg)]
        pub fn get(f: &str) -> Option<Call> {
            Some(match f {
                $($name => {
                    fn call(w: &mut World, v: &Vector) -> Result<Option<Json>, String> {
                        call_body!($kind, $f, $name, w, v, $($v $p : $t $($out)?),*)
                    }
                    call as Call
                })*
                _ => return None,
            })
        }

        /// Every vanilla method the table has an emitted fn for.
        pub fn tags() -> &'static [&'static str] {
            &[$($name),*]
        }
    };
}

include!("generated/table.rs");
