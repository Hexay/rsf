//! The generated table (`out/emit/rsf-io/table.rs`) as vector [`Call`]s: arguments from the vector,
//! `this` as an [`H::Node`], the emitted body run under the same trace record as its hand port.

use rsf_physics::Vec3;
use serde_json::{Map, Value};

use super::bind::{H, IoCx};
use super::emitted::*;
use crate::graph::Io;
use crate::trace::{ToVal, traced};
use crate::vector::Call;

type Args<'a> = &'a Map<String, Value>;

/// A vector argument as the emitted fn takes it (kinds as `rsre emit` names them: its `Rt`).
pub trait Arg: Sized {
    fn get(a: Args, k: &str) -> Result<Self, String>;
}

macro_rules! num_arg {
    ($($t:ty),*) => {$(
        impl Arg for $t {
            fn get(a: Args, k: &str) -> Result<Self, String> {
                a.get(k).and_then(Value::as_i64).map(|x| x as $t).ok_or(format!("arg {k}"))
            }
        }
    )*};
}
num_arg!(i8, u8, i16, u16, i32, u32, i64, u64);

impl Arg for bool {
    fn get(a: Args, k: &str) -> Result<Self, String> {
        a.get(k).and_then(Value::as_bool).ok_or(format!("arg {k}"))
    }
}

impl Arg for f32 {
    fn get(a: Args, k: &str) -> Result<Self, String> {
        a.get(k).and_then(rsf_vectors::format::f32_of).ok_or(format!("arg {k}"))
    }
}

impl Arg for H {
    fn get(a: Args, k: &str) -> Result<Self, String> {
        match a.get(k) {
            Some(Value::Null) => Ok(H::Null),
            Some(v) => v.as_u64().map(H::Node).ok_or(format!("arg {k}: not an entity")),
            None => Err(format!("arg {k}")),
        }
    }
}

/// An argument kind the emitter gave no Rust type: the row can't run.
pub enum Unrunnable {}

impl Arg for Unrunnable {
    fn get(_: Args, k: &str) -> Result<Self, String> {
        Err(format!("emit: arg {k} has no Rust type"))
    }
}

/// `table.rs` kind names → Rust types.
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
    pub type Ref = super::H;
    pub type F64 = super::Unrunnable;
    pub type Wide = super::Unrunnable;
    pub type Vec3 = super::Unrunnable;
    pub type Quat = super::Unrunnable;
    pub type ByRef = super::Unrunnable;
    pub type Unsupported = super::Unrunnable;
    pub type Unit = super::Unrunnable;
    pub type Never = super::Unrunnable;
}

macro_rules! int_val {
    ($($t:ty),*) => {$(
        impl ToVal for $t {
            fn to_val(&self) -> Option<Value> {
                Some(Value::from(*self))
            }
        }
    )*};
}
int_val!(i8, u8, i16, u16, u32, i64, u64);

impl ToVal for f64 {
    fn to_val(&self) -> Option<Value> {
        Some(Value::from(*self))
    }
}

impl ToVal for rsf_physics::Quat {
    fn to_val(&self) -> Option<Value> {
        Some(Value::from(vec![self.x, self.y, self.z, self.w]))
    }
}

impl ToVal for H {
    fn to_val(&self) -> Option<Value> {
        Some(match self {
            H::Node(id) => Value::from(*id),
            _ => Value::Null,
        })
    }
}

impl ToVal for Vec3 {
    fn to_val(&self) -> Option<Value> {
        [self.x, self.y, self.z].to_val()
    }
}

/// Runs `body` as vanilla's `f` on `ent`, traced as the hand port would be.
pub fn run<R: ToVal>(io: &mut Io, f: &'static str, ent: Option<u64>, a: Args, names: &[&'static str], body: impl FnOnce(&mut IoCx) -> R) -> Option<Value> {
    let args = || names.iter().map(|n| (*n, a.get(*n).cloned().unwrap_or(Value::Null))).collect();
    traced(io, f, ent, args, |io| body(&mut IoCx::new(io))).to_val()
}

macro_rules! invoke {
    (unrunnable, $f:ident, $cx:ident, $this:expr, $($a:expr),*) => { () };
    (this, $f:ident, $cx:ident, $this:expr, $($a:expr),*) => { $f($cx, $this, $($a),*) };
    (static, $f:ident, $cx:ident, $this:expr, $($a:expr),*) => { $f($cx, $($a),*) };
}

macro_rules! emit_table {
    ($($name:literal => $f:ident, $kind:ident, ($($v:ident $p:literal : $t:ident),*);)*) => {
        /// The emitted fn for vanilla `f`, as a vector [`Call`].
        #[allow(unreachable_patterns, unused_variables)]
        pub fn get(f: &str) -> Option<Call> {
            Some(match f {
                $($name => {
                    fn call(io: &mut Io, ent: Option<u64>, a: Args) -> Result<Option<Value>, String> {
                        if stringify!($kind) == "unrunnable" {
                            return Err("emit: a parameter or return has no Rust type".into());
                        }
                        let this = if stringify!($kind) == "this" { H::Node(ent.filter(|e| io.nodes.contains_key(e)).ok_or("no `this` node")?) } else { H::Null };
                        $(let $v = <kinds::$t as Arg>::get(a, $p)?;)*
                        let names: &[&'static str] = &[$($p),*];
                        Ok(run(io, $name, ent, a, names, |cx| invoke!($kind, $f, cx, this, $($v),*)))
                    }
                    call as Call
                })*
                _ => return None,
            })
        }
    };
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-io/table.rs"));
