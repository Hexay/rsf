//! An entity past the probe's graph is a stand-in: its net id and nothing else that was recorded. To see whether a fn
//! reads more of one than that, the input runs again with every stand-in of another class and other field values
//! (keep.rs): an answer that moves read them. Null references stay null, so a null check on one isn't seen.

use std::cell::RefCell;
use std::collections::HashMap;

use rsf_vectors::Vector;
use serde_json::Value;

use crate::graph::field_addr;
use crate::mono::{Class, Mono, P};
use crate::reflect::{Field, Kind};
use crate::vfuzz::synth;
use crate::vport::{MonoPort, Replay};

/// What stand-ins hold: 0 = their constructor's values.
pub type Fill = usize;
const FILLS: [Fill; 2] = [1, 2];

/// Tried after the vector's own node types.
const CLASSES: &[&str] = &["ElectricSwitch", "Splitter", "ElectricBattery", "ScientistNPC", "StorageContainer", "SleepingBag", "BasePlayer"];

/// The class `fill`'s stand-in for a `want` has: one of `around` or [`CLASSES`] that is a `want`, else `want`.
pub fn class(m: &Mono, want: Class, fill: Fill, around: &[Class]) -> Class {
    if fill == 0 {
        return want;
    }
    let mut fit: Vec<Class> = Vec::new();
    for k in around.iter().copied().chain(CLASSES.iter().filter_map(|c| m.find_class(c))) {
        if k != want && m.is_subclass(k, want) && !fit.contains(&k) {
            fit.push(k);
        }
    }
    fit.get((fill - 1) % fit.len().max(1)).copied().unwrap_or(want)
}

/// Whether a struct holds no reference, so its bytes can be anything.
fn plain(m: &Mono, k: Class) -> bool {
    m.fields(k).iter().all(|(_, f)| match m.kind(f.ty) {
        Kind::Ref(_) | Kind::Str | Kind::Other(_) => false,
        Kind::Struct(s) => plain(m, s),
        _ => true,
    })
}

/// The fields a fill writes: not the net id, nor what the engine keeps in `UnityEngine.Object`.
fn fields(m: &Mono, k: Class) -> Vec<(Field, Kind)> {
    thread_local! {
        static SEEN: RefCell<HashMap<Class, Vec<(Field, Kind)>>> = RefCell::new(HashMap::new());
    }
    if let Some(f) = SEEN.with(|s| s.borrow().get(&k).cloned()) {
        return f;
    }
    let keep = |name: &str, f: &Field| name != "net" && m.class_name(f.owner) != "Object";
    let out: Vec<_> = m.fields(k).into_iter().filter(|(n, f)| keep(n, f)).map(|(_, f)| (f, m.kind(f.ty))).filter(|(_, k)| !matches!(k, Kind::Struct(s) if !plain(m, *s))).collect();
    SEEN.with(|s| s.borrow_mut().insert(k, out.clone()));
    out
}

pub fn fill(m: &Mono, o: P, fill: Fill) {
    if fill == 0 {
        return;
    }
    let (int, float) = if fill == 1 { (3i64, 1234.5f32) } else { (-7, -0.25) };
    for (f, kind) in fields(m, m.class_of(o)) {
        let at = field_addr(o, f.offset);
        // SAFETY: at is the instance field f of o; each write is the kind's size.
        unsafe {
            match kind {
                Kind::Bool => *at = u8::from(fill == 1),
                Kind::Int(w, _) => std::ptr::copy_nonoverlapping(int.to_le_bytes().as_ptr(), at, w),
                Kind::R4 => at.cast::<f32>().write_unaligned(float),
                Kind::R8 => at.cast::<f64>().write_unaligned(f64::from(float)),
                Kind::Struct(_) => {
                    let words = float.to_bits().to_le_bytes();
                    (0..m.type_size(f.ty)).for_each(|i| *at.add(i) = words[i % 4]);
                }
                Kind::Ref(k) if fill == 1 && m.isinst(o, k).is_some() => m.store_ref(o, at, o),
                _ => {}
            }
        }
    }
}

/// Vanilla's answer as the vector has it: what it changed and returned.
pub fn answer(s: &Vector) -> Value {
    serde_json::json!([s.post, s.ret])
}

/// Whether `v`'s answer, `first`, moves with what its stand-ins hold.
pub fn read(oracle: &MonoPort, v: &Vector, first: &Vector) -> bool {
    let want = answer(first);
    FILLS.iter().any(|f| match oracle.replay_as(v, *f) {
        Ok(Replay { before, after, .. }) => answer(&synth(v, &before, &after)) != want,
        Err(_) => true,
    })
}
