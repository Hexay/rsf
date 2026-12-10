//! `#[trace_locals]`'s sink (rsf-port): each traced `let`, assignment and return as (file, line,
//! name, value bytes). Off unless `RSF_STEP_OUT=<file>` is set: then [`around`] arms it per vector
//! and appends that vector's steps to the file (docs/oracle/STEPDIFF.md). Off, a traced statement
//! costs one thread-local read.

use std::cell::RefCell;
use std::io::Write as _;

use serde_json::json;

use crate::Vector;

#[derive(Debug, Clone)]
pub struct OurStep {
    pub file: &'static str,
    pub line: u32,
    pub name: &'static str,
    pub bytes: Vec<u8>,
}

thread_local! {
    static SINK: RefCell<Option<Vec<OurStep>>> = const { RefCell::new(None) };
}

/// `#[trace_locals]`'s probe: `x`'s bytes as vanilla's step log has them, `None` for a type it doesn't log.
/// Logged: integers and floats (little-endian), bool (C#'s int32: stloc widens it), arrays of those, and
/// rsf-physics' Vec3 (x,y,z) and Quat (x,y,z,w), Unity's field order. Picked by type name with no trait bound:
/// a bound (the old autoref probe) steered inference (`let r = 0` later a usize, `Vec::new()`), which broke
/// `RSF_TRACE_LOCALS='*'` builds. The host is little-endian (x86_64), so raw memory is the LE bytes.
pub fn val<T: ?Sized>(x: &T) -> Option<Vec<u8>> {
    let kind = kind(std::any::type_name::<T>())?;
    // Safety: `kind` admits only types whose every byte is initialized (no padding, no pointers)
    let raw = unsafe { std::slice::from_raw_parts((x as *const T).cast::<u8>(), std::mem::size_of_val(x)) };
    Some(match kind {
        Kind::Raw => raw.to_vec(),
        Kind::Bools => raw.iter().flat_map(|&b| i32::from(b != 0).to_le_bytes()).collect(),
    })
}

enum Kind {
    Raw,
    Bools,
}

fn kind(name: &str) -> Option<Kind> {
    if let Some(inner) = name.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return kind(inner.rsplit_once("; ")?.0);
    }
    match name {
        "bool" => Some(Kind::Bools),
        "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "f32" | "f64" => Some(Kind::Raw),
        // repr(C), all f32 (crates/rsf-physics/src/math/vec.rs; its test pins these names)
        "rsf_physics::math::vec::Vec3" | "rsf_physics::math::vec::Quat" => Some(Kind::Raw),
        _ => None,
    }
}

/// Whether a traced statement should log: one thread-local read.
#[inline]
pub fn armed() -> bool {
    SINK.with(|s| s.borrow().is_some())
}

/// Appends one step (`#[trace_locals]` calls this only when [`armed`]).
pub fn record(file: &'static str, line: u32, name: &'static str, bytes: Option<Vec<u8>>) {
    let Some(bytes) = bytes else { return };
    SINK.with(|s| {
        if let Some(v) = s.borrow_mut().as_mut() {
            v.push(OurStep { file, line, name, bytes });
        }
    });
}

/// Starts logging on this thread (an empty log).
pub fn arm() {
    SINK.with(|s| *s.borrow_mut() = Some(Vec::new()));
}

/// Drops the steps logged so far (a port's world setup) if armed: the call under test starts here.
pub fn restart() {
    SINK.with(|s| {
        if let Some(v) = s.borrow_mut().as_mut() {
            v.clear();
        }
    });
}

/// The steps since [`arm`], and stops logging.
pub fn take() -> Vec<OurStep> {
    SINK.with(|s| s.borrow_mut().take()).unwrap_or_default()
}

/// Runs `f` (one vector's check); with `RSF_STEP_OUT` set, its steps are appended there as
/// `{"f", "src", "outcome", "steps": [{"file", "line", "name", "hex"}]}` (`outcome`: the check's, as Debug).
pub fn around<R: std::fmt::Debug>(v: &Vector, f: impl FnOnce() -> R) -> R {
    let Some(out) = std::env::var_os("RSF_STEP_OUT") else { return f() };
    arm();
    let r = f();
    let steps = take();
    let rows: Vec<_> = steps.iter().map(|s| json!({"file": s.file, "line": s.line, "name": s.name, "hex": hex(&s.bytes)})).collect();
    let outcome: String = format!("{r:?}").chars().take(400).collect();
    let line = json!({"f": v.f, "src": v.src, "outcome": outcome, "steps": rows});
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(out) {
        let _ = writeln!(file, "{line}");
    }
    r
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
