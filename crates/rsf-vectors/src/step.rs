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

/// A value's exact bytes, little-endian, as vanilla's step log has them.
pub trait StepVal {
    fn step_bytes(&self) -> Vec<u8>;
}

macro_rules! le {
    ($($t:ty),*) => {$(impl StepVal for $t { fn step_bytes(&self) -> Vec<u8> { self.to_le_bytes().to_vec() } })*};
}
le!(i8, u8, i16, u16, i32, u32, i64, u64);

/// A port's index or count is C#'s `int`: 4 bytes (a `let r = 0` later inferred usize needs an impl, or a
/// `RSF_TRACE_LOCALS='*'` build fails: autoref picks StepVal before inference settles).
impl StepVal for usize {
    fn step_bytes(&self) -> Vec<u8> {
        (*self as u32).to_le_bytes().to_vec()
    }
}

impl StepVal for isize {
    fn step_bytes(&self) -> Vec<u8> {
        (*self as i32).to_le_bytes().to_vec()
    }
}

impl StepVal for f32 {
    fn step_bytes(&self) -> Vec<u8> {
        self.to_bits().to_le_bytes().to_vec()
    }
}

impl StepVal for f64 {
    fn step_bytes(&self) -> Vec<u8> {
        self.to_bits().to_le_bytes().to_vec()
    }
}

/// C#'s bool is logged as an int32 (stloc of a bool widens on the stack).
impl StepVal for bool {
    fn step_bytes(&self) -> Vec<u8> {
        i32::from(*self).to_le_bytes().to_vec()
    }
}

impl<T: StepVal, const N: usize> StepVal for [T; N] {
    fn step_bytes(&self) -> Vec<u8> {
        self.iter().flat_map(StepVal::step_bytes).collect()
    }
}

/// Autoref specialization: `(&Probe(&x)).step()` is `Some(bytes)` for a [`StepVal`] and `None`
/// for any other type, so `#[trace_locals]` compiles over every `let`.
pub struct Probe<'a, T: ?Sized>(pub &'a T);

pub trait ViaVal {
    fn step(&self) -> Option<Vec<u8>>;
}

impl<T: StepVal + ?Sized> ViaVal for Probe<'_, T> {
    fn step(&self) -> Option<Vec<u8>> {
        Some(self.0.step_bytes())
    }
}

pub trait ViaNone {
    fn step(&self) -> Option<Vec<u8>>;
}

impl<T: ?Sized> ViaNone for &Probe<'_, T> {
    fn step(&self) -> Option<Vec<u8>> {
        None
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
