//! Probe-shaped call records for the vector harness: each ported fn reports itself under vanilla's
//! `Type.Method` and parameter names (rsf_vectors::Trace keeps the direct callees of the checked call).

use serde_json::Value;

use crate::graph::Io;

pub trait ToVal {
    fn to_val(&self) -> Option<Value>;
}

impl ToVal for () {
    fn to_val(&self) -> Option<Value> {
        None
    }
}

impl ToVal for String {
    fn to_val(&self) -> Option<Value> {
        Some(Value::String(self.clone()))
    }
}

impl ToVal for i32 {
    fn to_val(&self) -> Option<Value> {
        Some(Value::from(*self))
    }
}

impl ToVal for bool {
    fn to_val(&self) -> Option<Value> {
        Some(Value::Bool(*self))
    }
}

impl ToVal for f32 {
    fn to_val(&self) -> Option<Value> {
        Some(rsf_vectors::format::f32_val(*self))
    }
}

/// An entity return: its net id, or null.
impl ToVal for Option<u64> {
    fn to_val(&self) -> Option<Value> {
        Some(self.map_or(Value::Null, Value::from))
    }
}

impl ToVal for [f32; 3] {
    fn to_val(&self) -> Option<Value> {
        Some(vec3(*self))
    }
}

/// A host's recorder of traced calls (the server's probes): `enter`/`exit` pair per call `wants`.
pub trait Sink: std::fmt::Debug + Send + Sync {
    fn wants(&self, f: &str) -> bool;
    fn enter(&mut self, f: &str, ent: Option<u64>, args: &[(&'static str, Value)]);
    fn exit(&mut self, ret: Option<Value>);
    /// Whether a record of `f` reads `this`'s fields (watch paths).
    fn wants_this(&self, _f: &str) -> bool {
        false
    }
    /// [`Sink::enter`] with `this`'s modelled fields (`vector::fields::fields`, vanilla names).
    fn enter_this(&mut self, f: &str, ent: Option<u64>, args: &[(&'static str, Value)], _this: Option<&serde_json::Map<String, Value>>) {
        self.enter(f, ent, args);
    }
}

impl Io {
    /// Whether a `traced` call may record (callers skip building names otherwise).
    pub fn recording(&self) -> bool {
        self.trace.is_some() || self.probe.is_some()
    }
}

mod generated {
    include!(concat!(env!("OUT_DIR"), "/traced.rs"));
}

/// Names of the `traced` sites that compute theirs (build.rs counts the sites; a new one fails
/// `computed_sites_listed` until its names are here).
const COMPUTED: &[&str] = &[
    "ANDSwitch.UpdateHasPower",
    "ORSwitch.UpdateHasPower",
    "XORSwitch.UpdateHasPower",
    "ElectricalCombiner.UpdateHasPower",
    "ElectricalBlocker.UpdateHasPower",
    "ORSwitch.IOStateChanged",
    "XORSwitch.IOStateChanged",
    "ElectricalBlocker.IOStateChanged",
    "ANDSwitch.WantsPower",
    "ORSwitch.WantsPower",
    "XORSwitch.WantsPower",
    "ElectricalBlocker.WantsPower",
    "ANDSwitch.GetPassthroughAmount",
    "ORSwitch.GetPassthroughAmount",
    "XORSwitch.GetPassthroughAmount",
    "ElectricalCombiner.GetPassthroughAmount",
    "ElectricalBlocker.GetPassthroughAmount",
    "SimpleLight.ResetIOState",
    "ComputerStationIO.ResetIOState",
    "SimpleLight.IOStateChanged",
    "ComputerStationIO.IOStateChanged",
    "CeilingLight.RefreshGrowables",
    "BaseDetector.OnObjects",
    "BaseDetector.OnEmpty",
    "DummySwitch.ResetIOState",
    "RFReceiver.ResetIOState",
    "ElectricSwitch.ResetIOState",
    "PowerCounter.UpdateHasPower",
    "ElectricalDFlipFlop.UpdateHasPower",
    "RFReceiver.SetFrequency",
    "RFBroadcaster.SetFrequency",
    "Climate.GetFog",
    "Climate.GetRain",
    "Climate.GetSnow",
    "RespawnableLootFridge.CloseAllLooters",
    "ElectricSwitch.GetPassthroughAmount",
    "SmartSwitch.GetPassthroughAmount",
    "ElectricSwitch.CalculateCurrentEnergy",
    "SmartSwitch.CalculateCurrentEnergy",
    "ElectricSwitch.UpdateHasPower",
    "SmartSwitch.UpdateHasPower",
];

/// Every fn name `traced` can report, except liquid splash targets' `<class>.WantsSplash` / `DoSplash`.
pub fn names() -> impl Iterator<Item = &'static str> {
    generated::LITERAL.iter().chain(COMPUTED).copied()
}

/// A port fn without a graph to trace on: its coverage bit only (call it as `crate::trace::mark("T.M")`;
/// build.rs lists the literal).
#[inline]
pub fn mark(f: &'static str) {
    crate::cover::hit(f);
}

/// Runs `body` as vanilla's `f` on `this` (`ent`), recording it when a trace or sink is on.
pub fn traced<R: ToVal>(io: &mut Io, f: &str, ent: Option<u64>, args: impl FnOnce() -> Vec<(&'static str, Value)>, body: impl FnOnce(&mut Io) -> R) -> R {
    crate::cover::hit(f);
    let sunk = io.probe.as_ref().is_some_and(|s| s.wants(f));
    if io.trace.is_none() && !sunk {
        return body(io);
    }
    let a = args();
    if let Some(t) = io.trace.as_mut() {
        t.enter(f, ent, &a);
    }
    if sunk {
        let this = io.probe.as_ref().is_some_and(|s| s.wants_this(f)).then(|| ent.and_then(|id| io.nodes.get(&id)).map(crate::vector::fields::fields)).flatten();
        if let Some(s) = io.probe.as_mut() {
            s.enter_this(f, ent, &a, this.as_ref());
        }
    }
    let r = body(io);
    let ret = r.to_val();
    if let Some(t) = io.trace.as_mut() {
        t.exit(ret.clone());
    }
    if sunk && let Some(s) = io.probe.as_mut() {
        s.exit(ret);
    }
    r
}

pub fn int(v: i32) -> Value {
    Value::from(v)
}

pub fn flag(v: bool) -> Value {
    Value::Bool(v)
}

pub fn float(v: f32) -> Value {
    rsf_vectors::format::f32_val(v)
}

/// A `Vector3` as the probe writes it.
pub fn vec3(v: [f32; 3]) -> Value {
    Value::Array(v.iter().map(|&x| float(x)).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn computed_sites_listed() {
        assert_eq!(super::generated::COMPUTED_SITES, 19, "a traced site computes its name: list its names in trace::COMPUTED, then bump this");
        assert!(super::names().any(|n| n == "TeslaCoil.UpdateFromInput"));
    }
}
