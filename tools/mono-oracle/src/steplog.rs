//! `RsfStep::*` InternalCalls: what a `rsre steptrace` rewrite logs as the traced code runs, one
//! [`Step`] per executed store or return (docs/oracle/STEPDIFF.md).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

use crate::engine::with_mono;
use crate::mono::{Mono, P};

/// A logged value: little-endian bytes of a primitive or a boxed struct's payload; a reference
/// logs its class name (`null` for null).
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Bits(Vec<u8>),
    Ref(String),
}

#[derive(Debug, Clone)]
pub struct Step {
    pub site: u32,
    pub val: Val,
}

thread_local! {
    static LOG: RefCell<Vec<Step>> = const { RefCell::new(Vec::new()) };
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

/// The steps since the last take.
pub fn take() -> Vec<Step> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// `f`'s steps, `UnityEngine.Random` draws included (only logged in here: vfuzz draws millions).
pub fn traced<R>(f: impl FnOnce() -> R) -> (R, Vec<Step>) {
    take();
    ARMED.set(true);
    let r = f();
    ARMED.set(false);
    (r, take())
}

/// Reserved site ids for draws: `DRAW + k` is [`DRAWS`]`[k]`, so a draw pairs like a store.
pub const DRAW: u32 = 0xFFFF_0000;

/// `UnityEngine.Random` members whose icalls log their result (vport), with the result's type.
pub const DRAWS: [(&str, &str); 7] = [
    ("value", "System.Single"),
    ("Range", "System.Single"),
    ("RandomRangeInt", "System.Int32"),
    ("insideUnitCircle", "UnityEngine.Vector2"),
    ("onUnitSphere", "UnityEngine.Vector3"),
    ("insideUnitSphere", "UnityEngine.Vector3"),
    ("rotation", "UnityEngine.Quaternion"),
];

/// Logs draw `name` (one of [`DRAWS`]) as its f32/i32 words, while [`traced`] runs.
pub fn draw(name: &str, words: &[u32]) {
    let Some(k) = DRAWS.iter().position(|(n, _)| *n == name) else { return };
    if ARMED.get() {
        LOG.with(|l| l.borrow_mut().push(Step { site: DRAW + k as u32, val: Val::Bits(words.iter().flat_map(|w| w.to_le_bytes()).collect()) }));
    }
}

fn push(site: i32, val: Val) {
    LOG.with(|l| l.borrow_mut().push(Step { site: site as u32, val })); // as-ok: site ids are small and non-negative
}

extern "C" fn i4(v: i32, site: i32) {
    push(site, Val::Bits(v.to_le_bytes().to_vec()));
}

extern "C" fn i8(v: i64, site: i32) {
    push(site, Val::Bits(v.to_le_bytes().to_vec()));
}

extern "C" fn r4(v: f32, site: i32) {
    push(site, Val::Bits(v.to_bits().to_le_bytes().to_vec()));
}

extern "C" fn r8(v: f64, site: i32) {
    push(site, Val::Bits(v.to_bits().to_le_bytes().to_vec()));
}

extern "C" fn reference(o: P, site: i32) {
    let name = if o.is_null() { "null".to_owned() } else { with_mono(|m| m.class_name(m.class_of(o))).unwrap_or_default() };
    push(site, Val::Ref(name));
}

extern "C" fn boxed(o: P, site: i32) {
    let bytes = with_mono(|m| payload(m, o)).unwrap_or_default();
    push(site, Val::Bits(bytes));
}

/// A boxed value's payload bytes.
fn payload(m: &Mono, o: P) -> Vec<u8> {
    let k = m.class_of(o);
    let mut align = 0u32;
    // SAFETY: o is a boxed value type; its payload is the class's value size.
    unsafe {
        let n = (m.api.mono_class_value_size)(k.0, &mut align) as usize;
        std::slice::from_raw_parts(m.unbox(o), n).to_vec()
    }
}

/// Routes `RsfStep::{I4,I8,R4,R8,Ref,Box}` here; before any traced method runs.
pub fn install(m: &Mono) {
    let calls: [(&str, *const c_void); 6] = [
        ("RsfStep::I4", i4 as *const c_void),
        ("RsfStep::I8", i8 as *const c_void),
        ("RsfStep::R4", r4 as *const c_void),
        ("RsfStep::R8", r8 as *const c_void),
        ("RsfStep::Ref", reference as *const c_void),
        ("RsfStep::Box", boxed as *const c_void),
    ];
    for (name, f) in calls {
        m.icall(name, f);
    }
}
