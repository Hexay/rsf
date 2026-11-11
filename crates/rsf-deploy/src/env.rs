//! What a port asks the engine, and the vector harness's call trace (`rsf_vectors::Trace`).

use rsf_vectors::Trace;
use serde_json::Value;

pub trait Env {
    /// `BasePlayer.CanBuild()` of the player with net id `player` (privilege, blocking volumes).
    fn can_build(&mut self, player: u64) -> bool;

    fn trace(&mut self) -> Option<&mut Trace> {
        None
    }

    /// The vector harness's recorded return of probed callee `f` (its next call), so a checked
    /// fn needs no leaf nested under it; `None`: compute it.
    fn answer(&mut self, _f: &str) -> Option<Value> {
        None
    }
}

/// A port fn's return as the probe records it (`None`: void).
pub trait Ret {
    fn ret(&self) -> Option<Value>;
}

impl Ret for () {
    fn ret(&self) -> Option<Value> {
        None
    }
}

impl Ret for bool {
    fn ret(&self) -> Option<Value> {
        Some(Value::Bool(*self))
    }
}

/// `body` as vanilla's `f` on `ent`, entered and left in the trace.
pub fn traced<E: Env + ?Sized, T: Ret>(env: &mut E, f: &str, ent: u64, args: &[(&str, Value)], body: impl FnOnce(&mut E) -> T) -> T {
    if let Some(t) = env.trace() {
        t.enter(f, Some(ent), args);
    }
    let r = body(env);
    if let Some(t) = env.trace() {
        t.exit(r.ret());
    }
    r
}

/// port: BasePlayer.CanBuild — the engine's answer, traced.
pub fn can_build(env: &mut dyn Env, player: u64) -> bool {
    traced(env, "BasePlayer.CanBuild", player, &[], |env| env.can_build(player))
}
