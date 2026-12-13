//! Recorded values to ours and back. The generated files implement [`Dec`] for each struct and enum.

use rsf_physics::{Quat, Vec3};
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::reason;
use serde_json::Value;

use crate::run::{At, Cx, Need, Out, kind};

pub trait Dec: Sized {
    const NAME: &'static str;
    /// Its fields are recorded one by one, not as one value.
    const STRUCT: bool = false;
    fn dec(cx: &Cx, at: &At, need: Need) -> Result<Self, String>;
    /// Report it at the place it was read from.
    fn put(&self, cx: &Cx, at: &At, need: Need, out: &mut Out) -> Result<(), String> {
        let v = self.value().ok_or_else(|| reason::no_encoder(Self::NAME))?;
        let same = Self::dec(cx, at, need).is_ok_and(|old| old.value().as_ref() == Some(&v));
        write(at, Self::NAME, same, v, out)
    }
    /// Its recorded form, when it has one value.
    fn value(&self) -> Option<Value> {
        None
    }
}

/// `v` at the place it was read from; `same` = ours still holds what it decoded there, so the record's
/// own spelling stands (a null reference is ours' 0). A change the vector has no place for is an error.
fn write(at: &At, name: &str, same: bool, v: Value, out: &mut Out) -> Result<(), String> {
    match at {
        At::Val { node: Some((n, k)), v: old } => _ = out.entry(*n).or_default().insert(k.clone(), if same { old.clone() } else { v }),
        _ if same => {}
        _ => return Err(reason::detail(reason::no_encoder(name), "changed where the vector records no after")),
    }
    Ok(())
}

fn bad<T>(name: &str, v: &Value) -> Result<T, String> {
    Err(format!("no-decoder: {name} | from {}", kind(v)))
}

macro_rules! leaf {
    ($($t:ty, $n:literal, $d:expr, $e:expr;)*) => {$(
        impl Dec for $t {
            const NAME: &'static str = $n;
            fn dec(_: &Cx, at: &At, _: Need) -> Result<Self, String> {
                let At::Val { v, .. } = at else { return Err(concat!("no-decoder: ", $n, " | the record has only fields below it").into()) };
                let d: fn(&Value) -> Option<$t> = $d;
                d(v).map_or_else(|| bad($n, v), Ok)
            }
            fn value(&self) -> Option<Value> {
                let e: fn(&$t) -> Value = $e;
                Some(e(self))
            }
        }
    )*};
}

fn int<T: TryFrom<i64>>(v: &Value) -> Option<T> {
    v.as_i64().and_then(|n| T::try_from(n).ok())
}

leaf! {
    bool, "bool", Value::as_bool, |b| Value::Bool(*b);
    i8, "i8", int, |n| (*n).into();
    i16, "i16", int, |n| (*n).into();
    i32, "i32", int, |n| (*n).into();
    i64, "i64", Value::as_i64, |n| (*n).into();
    u8, "u8", int, |n| (*n).into();
    u16, "u16", int, |n| (*n).into();
    u32, "u32", int, |n| (*n).into();
    // a reference ours holds as an id: null is 0
    u64, "u64", |v| if v.is_null() { Some(0) } else { v.as_u64() }, |n| (*n).into();
    usize, "usize", |v| v.as_u64().and_then(|n| usize::try_from(n).ok()), |n| (*n as u64).into();
    String, "String", |v| v.as_str().map(str::to_owned), |s| s.as_str().into();
    f32, "f32", f32_of, |x| f32_val(*x);
    // 16 digits: an f32's 8 would read as a denormal
    f64, "f64", |v| v.as_str()?.strip_prefix("0x").filter(|h| h.len() == 16).and_then(|h| u64::from_str_radix(h, 16).ok()).map(f64::from_bits),
        |x| format!("0x{:016x}", x.to_bits()).into();
}

impl<T: Dec> Dec for Option<T> {
    const NAME: &'static str = T::NAME;
    const STRUCT: bool = T::STRUCT;
    fn dec(cx: &Cx, at: &At, need: Need) -> Result<Self, String> {
        if let At::Val { v: Value::Null, .. } = at {
            return Ok(None);
        }
        T::dec(cx, at, need).map(Some)
    }
    fn put(&self, cx: &Cx, at: &At, need: Need, out: &mut Out) -> Result<(), String> {
        match self {
            Some(t) => t.put(cx, at, need, out),
            None => write(at, T::NAME, matches!(at, At::Val { v: Value::Null, .. }), Value::Null, out),
        }
    }
    fn value(&self) -> Option<Value> {
        self.as_ref().map_or(Some(Value::Null), Dec::value)
    }
}

macro_rules! list {
    ($($t:ident $n:literal [$($f:ident),*];)*) => {$(
        impl Dec for $t {
            const NAME: &'static str = concat!("rsf_physics::", stringify!($t));
            fn dec(cx: &Cx, at: &At, need: Need) -> Result<Self, String> {
                let [$($f),*] = <[f32; $n]>::dec(cx, at, need)?;
                Ok(Self { $($f),* })
            }
            fn value(&self) -> Option<Value> {
                [$(self.$f),*].value()
            }
        }
    )*};
}

list! {
    Vec3 3 [x, y, z];
    Quat 4 [x, y, z, w];
}

fn items<T: Dec>(cx: &Cx, at: &At) -> Result<Vec<T>, String> {
    match at {
        At::Val { v: Value::Array(a), .. } => a.iter().map(|v| T::dec(cx, &At::Val { v: v.clone(), node: None }, Need::All)).collect(),
        At::Val { v, .. } => bad(T::NAME, v),
        At::Fields { .. } => Err(format!("no-decoder: list of {} | recorded per member", T::NAME)),
    }
}

impl<T: Dec> Dec for Vec<T> {
    const NAME: &'static str = T::NAME;
    fn dec(cx: &Cx, at: &At, _: Need) -> Result<Self, String> {
        items(cx, at)
    }
    fn value(&self) -> Option<Value> {
        self.iter().map(Dec::value).collect::<Option<Vec<_>>>().map(Value::Array)
    }
}

impl<T: Dec, const N: usize> Dec for [T; N] {
    const NAME: &'static str = T::NAME;
    fn dec(cx: &Cx, at: &At, _: Need) -> Result<Self, String> {
        let v: Vec<T> = items(cx, at)?;
        let n = v.len();
        v.try_into().map_err(|_| format!("no-decoder: [{}; {N}] | {n} recorded", T::NAME))
    }
    fn value(&self) -> Option<Value> {
        self.iter().map(Dec::value).collect::<Option<Vec<_>>>().map(Value::Array)
    }
}
