//! Weaver `[Sync]` vars of small deployable/IO classes, one table per class (ids in declaration
//! order, base class first). Encodings are `NetworkWriteEx.WriteObject`'s: byte 1, int/float 4 LE,
//! bool 1, ulong 8 LE, Color four f32 LE, string u32 LE byte length + UTF-8 (null and "" alike).
//! Breadth pass: unwired; the host queues the returned weaver ids (`QueueSyncVar`).

#[cfg(test)]
mod tests;

/// One sync var's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    U8(u8),
    I32(i32),
    F32(f32),
    Bool(bool),
    U64(u64),
    Color([f32; 4]),
    Str(Option<String>),
}

/// A var: name, `Autosave`, reset value (`ResetSyncVars` / the field initializer).
#[derive(Debug, Clone, Copy)]
pub struct Var {
    pub name: &'static str,
    pub autosave: bool,
    pub reset: fn() -> Val,
}

/// A class's var table, ids = index. `autosave_override`: the class's own `AutoSaveSyncVars` /
/// `AutoLoadSyncVars` return true without touching the record (it declares no autosaved var).
#[derive(Debug, Clone, Copy)]
pub struct Class {
    pub name: &'static str,
    pub vars: &'static [Var],
    pub autosave_override: bool,
}

const fn var(name: &'static str, autosave: bool, reset: fn() -> Val) -> Var {
    Var { name, autosave, reset }
}

fn u8_0() -> Val {
    Val::U8(0)
}
fn i32_0() -> Val {
    Val::I32(0)
}
fn f32_0() -> Val {
    Val::F32(0.0)
}
fn f32_1() -> Val {
    Val::F32(1.0)
}
fn bool_f() -> Val {
    Val::Bool(false)
}
fn u64_0() -> Val {
    Val::U64(0)
}
fn color_0() -> Val {
    Val::Color([0.0; 4])
}
fn str_null() -> Val {
    Val::Str(None)
}

pub const LIQUID_CONTAINER: Class =
    Class { name: "LiquidContainer", vars: &[var("WaterLevel", true, u8_0)], autosave_override: false };
pub const PARTY_BALLOON: Class = Class {
    name: "PartyBalloon",
    vars: &[var("BalloonText", true, str_null), var("BalloonColour", true, color_0), var("TextColour", true, color_0)],
    autosave_override: false,
};
pub const ITEM_BASED_FLOW_RESTRICTOR: Class =
    Class { name: "ItemBasedFlowRestrictor", vars: &[var("PassthroughItemId", true, i32_0)], autosave_override: false };
pub const ITEM_RESTRICTED_WHEEL_SWITCH: Class = Class {
    name: "ItemRestrictedWheelSwitch",
    vars: &[var("PassthroughItemId", true, i32_0), var("rotateProgress", false, f32_0), var("outputtedPower", false, f32_0)],
    autosave_override: true,
};
pub const DEPLOYABLE_BOOM_BOX: Class =
    Class { name: "DeployableBoomBox", vars: &[var("Volume", true, f32_1)], autosave_override: false };
pub const WATER_TREATMENT_WATER_TANK: Class =
    Class { name: "WaterTreatmentWaterTank", vars: &[var("Pressure", true, f32_0)], autosave_override: false };
pub const BIOFUEL_GENERATOR: Class = Class {
    name: "BiofuelGenerator",
    vars: &[var("StirCharge", true, f32_0), var("ProcessedFuel", true, f32_0)],
    autosave_override: false,
};
pub const CHANDELIER: Class = Class { name: "Chandelier", vars: &[var("ChandelierLength", true, f32_0)], autosave_override: false };
pub const MANNEQUIN: Class = Class { name: "Mannequin", vars: &[var("PoseIndex", true, i32_0)], autosave_override: false };
pub const DIGIT_SEND_CODE_LOCK: Class =
    Class { name: "DigitSendCodeLock", vars: &[var("digitsInputted", false, i32_0)], autosave_override: true };
/// `[Sync(Pack = false)]`: the same `WriteObject` encoding.
pub const VENDING_MACHINE: Class = Class { name: "VendingMachine", vars: &[var("PendingItemId", false, i32_0)], autosave_override: false };
/// PhotoFrame's `EaselId` (0), then `IsShutterOpen` (1).
pub const SHUTTER_FRAME: Class =
    Class { name: "ShutterFrame", vars: &[var("EaselId", true, u64_0), var("IsShutterOpen", true, bool_f)], autosave_override: false };

/// A class instance's values.
#[derive(Debug, Clone)]
pub struct Vars {
    pub class: &'static Class,
    pub values: Vec<Val>,
}

impl PartialEq for Vars {
    fn eq(&self, o: &Self) -> bool {
        self.class.name == o.class.name && self.values == o.values
    }
}

/// One `OnSyncVar` read failure (`Debug.LogException`; the var keeps its value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadPastEnd;

impl Vars {
    /// Field initializers (= the reset values).
    pub fn new(class: &'static Class) -> Self {
        Self { class, values: class.vars.iter().map(|v| (v.reset)()).collect() }
    }

    pub fn get(&self, id: u8) -> Option<&Val> {
        self.values.get(usize::from(id))
    }
}

/// port: PartyBalloon.__GetWeaverID
/// port: ItemRestrictedWheelSwitch.__GetWeaverID
/// port: DeployableBoomBox.__GetWeaverID
/// port: BiofuelGenerator.__GetWeaverID
/// port: Chandelier.__GetWeaverID
/// port: Mannequin.__GetWeaverID
/// port: DigitSendCodeLock.__GetWeaverID
/// port: VendingMachine.__GetWeaverID
/// — the class's own names (255 = none).
pub fn weaver_id(class: &Class, name: &str) -> u8 {
    class.vars.iter().position(|v| v.name == name).map_or(u8::MAX, |i| i as u8)
}

/// `IsSyncVarEqual` (`EqualityComparer<T>.Default`): float/Color `Equals` (NaN equals NaN, ±0 equal).
fn sync_equal(a: &Val, b: &Val) -> bool {
    let f = |x: f32, y: f32| x == y || (x.is_nan() && y.is_nan());
    match (a, b) {
        (Val::F32(x), Val::F32(y)) => f(*x, *y),
        (Val::Color(x), Val::Color(y)) => x.iter().zip(y).all(|(&p, &q)| f(p, q)),
        _ => a == b,
    }
}

/// port: PartyBalloon.set_BalloonText
/// port: PartyBalloon.set_BalloonColour
/// port: PartyBalloon.set_TextColour
/// port: ItemRestrictedWheelSwitch.set_outputtedPower
/// port: DeployableBoomBox.set_Volume
/// port: BiofuelGenerator.set_StirCharge
/// port: BiofuelGenerator.set_ProcessedFuel
/// port: Chandelier.set_ChandelierLength
/// port: Mannequin.set_PoseIndex
/// port: DigitSendCodeLock.set_digitsInputted
/// — store a changed value: the weaver id to `QueueSyncVar`.
pub fn set(v: &mut Vars, name: &str, value: Val) -> Option<u8> {
    let id = weaver_id(v.class, name);
    let slot = v.values.get_mut(usize::from(id))?;
    if sync_equal(slot, &value) {
        return None;
    }
    *slot = value;
    Some(id)
}

/// port: PartyBalloon.get_BalloonText
/// port: PartyBalloon.get_BalloonColour
/// port: PartyBalloon.get_TextColour
/// port: DeployableBoomBox.get_Volume
/// port: BiofuelGenerator.get_StirCharge
/// port: BiofuelGenerator.get_ProcessedFuel
/// port: Chandelier.get_ChandelierLength
/// port: Mannequin.get_PoseIndex
/// port: VendingMachine.get_PendingItemId
pub fn get<'a>(v: &'a Vars, name: &str) -> Option<&'a Val> {
    v.get(weaver_id(v.class, name))
}

fn write_val(out: &mut Vec<u8>, v: &Val) {
    match v {
        Val::U8(x) => out.push(*x),
        Val::I32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Val::F32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Val::Bool(x) => out.push(u8::from(*x)),
        Val::U64(x) => out.extend_from_slice(&x.to_le_bytes()),
        Val::Color(c) => c.iter().for_each(|x| out.extend_from_slice(&x.to_le_bytes())),
        Val::Str(s) => {
            let b = s.as_deref().unwrap_or_default().as_bytes();
            out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            out.extend_from_slice(b);
        }
    }
}

fn take<const N: usize>(r: &mut &[u8]) -> Result<[u8; N], ReadPastEnd> {
    let (h, rest) = r.split_first_chunk::<N>().ok_or(ReadPastEnd)?;
    let h = *h;
    *r = rest;
    Ok(h)
}

fn f32_at(b: &[u8], i: usize) -> f32 {
    f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// The `NetRead` call matching `like`'s type.
fn read_val(like: &Val, r: &mut &[u8]) -> Result<Val, ReadPastEnd> {
    Ok(match like {
        Val::U8(_) => Val::U8(take::<1>(r)?[0]),
        Val::I32(_) => Val::I32(i32::from_le_bytes(take(r)?)),
        Val::F32(_) => Val::F32(f32::from_le_bytes(take(r)?)),
        Val::Bool(_) => Val::Bool(take::<1>(r)?[0] != 0),
        Val::U64(_) => Val::U64(u64::from_le_bytes(take(r)?)),
        Val::Color(_) => {
            let b: [u8; 16] = take(r)?;
            Val::Color([f32_at(&b, 0), f32_at(&b, 4), f32_at(&b, 8), f32_at(&b, 12)])
        }
        Val::Str(_) => {
            // TODO(exact): NetRead.String(256): the byte-size cap (4195328), the 256-char cut and
            // newline stripping of StringInternal.
            let n = u32::from_le_bytes(take(r)?) as usize;
            if n > r.len() {
                return Err(ReadPastEnd);
            }
            let (s, rest) = r.split_at(n);
            *r = rest;
            Val::Str(Some(String::from_utf8_lossy(s).into_owned()))
        }
    })
}

/// port: LiquidContainer.WriteSyncVar
/// port: PartyBalloon.WriteSyncVar
/// port: ItemBasedFlowRestrictor.WriteSyncVar
/// port: ItemRestrictedWheelSwitch.WriteSyncVar
/// port: DeployableBoomBox.WriteSyncVar
/// port: WaterTreatmentWaterTank.WriteSyncVar
/// port: BiofuelGenerator.WriteSyncVar
/// port: Chandelier.WriteSyncVar
/// port: Mannequin.WriteSyncVar
/// port: DigitSendCodeLock.WriteSyncVar
/// port: VendingMachine.WriteSyncVar
/// — false for an id no class in the chain owns (`BaseEntity`'s: none).
pub fn write_sync_var(v: &Vars, id: u8, out: &mut Vec<u8>) -> bool {
    match v.get(id) {
        Some(val) => {
            write_val(out, val);
            true
        }
        None => false,
    }
}

/// port: LiquidContainer.OnSyncVar
/// port: PartyBalloon.OnSyncVar
/// port: ItemBasedFlowRestrictor.OnSyncVar
/// port: ItemRestrictedWheelSwitch.OnSyncVar
/// port: DeployableBoomBox.OnSyncVar
/// port: WaterTreatmentWaterTank.OnSyncVar
/// port: BiofuelGenerator.OnSyncVar
/// port: Chandelier.OnSyncVar
/// port: Mannequin.OnSyncVar
/// port: DigitSendCodeLock.OnSyncVar
/// port: VendingMachine.OnSyncVar
/// — a short read is logged and the var kept; true for an owned id. The `OnSyncVar_X` hooks are
/// client-side or empty for these classes.
pub fn on_sync_var(v: &mut Vars, id: u8, r: &mut &[u8], _from_auto_save: bool) -> (bool, Option<ReadPastEnd>) {
    let Some(slot) = v.values.get_mut(usize::from(id)) else { return (false, None) };
    match read_val(slot, r) {
        Ok(x) => {
            *slot = x;
            (true, None)
        }
        Err(e) => (true, Some(e)),
    }
}

/// port: LiquidContainer.WriteAutoSaveSyncVars
/// port: PartyBalloon.WriteAutoSaveSyncVars
/// port: ItemBasedFlowRestrictor.WriteAutoSaveSyncVars
/// port: ItemRestrictedWheelSwitch.WriteAutoSaveSyncVars
/// port: DeployableBoomBox.WriteAutoSaveSyncVars
/// port: BiofuelGenerator.WriteAutoSaveSyncVars
/// port: Chandelier.WriteAutoSaveSyncVars
/// port: Mannequin.WriteAutoSaveSyncVars
/// port: DigitSendCodeLock.WriteAutoSaveSyncVars
/// port: VendingMachine.WriteAutoSaveSyncVars
/// — base first: the autosaved ids ascending.
pub fn write_auto_save_sync_vars(v: &Vars, out: &mut Vec<u8>) {
    for (i, var) in v.class.vars.iter().enumerate() {
        if var.autosave {
            write_sync_var(v, i as u8, out);
        }
    }
}

/// port: LiquidContainer.ReadAutoSaveSyncVars
/// port: PartyBalloon.ReadAutoSaveSyncVars
/// port: ItemBasedFlowRestrictor.ReadAutoSaveSyncVars
/// port: ItemRestrictedWheelSwitch.ReadAutoSaveSyncVars
/// port: DeployableBoomBox.ReadAutoSaveSyncVars
/// port: WaterTreatmentWaterTank.ReadAutoSaveSyncVars
/// port: BiofuelGenerator.ReadAutoSaveSyncVars
/// port: Chandelier.ReadAutoSaveSyncVars
/// port: Mannequin.ReadAutoSaveSyncVars
/// port: DigitSendCodeLock.ReadAutoSaveSyncVars
/// port: VendingMachine.ReadAutoSaveSyncVars
/// — the read errors, in var order.
pub fn read_auto_save_sync_vars(v: &mut Vars, mut r: &[u8]) -> Vec<ReadPastEnd> {
    let ids: Vec<u8> = (0..v.class.vars.len()).filter(|&i| v.class.vars[i].autosave).map(|i| i as u8).collect();
    ids.into_iter().filter_map(|id| on_sync_var(v, id, &mut r, true).1).collect()
}

/// port: LiquidContainer.AutoSaveSyncVars
/// port: PartyBalloon.AutoSaveSyncVars
/// port: ItemBasedFlowRestrictor.AutoSaveSyncVars
/// port: ItemRestrictedWheelSwitch.AutoSaveSyncVars
/// port: DeployableBoomBox.AutoSaveSyncVars
/// port: WaterTreatmentWaterTank.AutoSaveSyncVars
/// port: BiofuelGenerator.AutoSaveSyncVars
/// port: Chandelier.AutoSaveSyncVars
/// port: Mannequin.AutoSaveSyncVars
/// port: DigitSendCodeLock.AutoSaveSyncVars
/// port: VendingMachine.AutoSaveSyncVars
/// — the new `baseEntity.syncVars` (None: unchanged; `autosave_override` classes write nothing).
/// `_autosaveBuffer` is grown, never shrunk, and goes to the record whole.
/// TODO(exact): it is `ArrayPool.Rent`ed (rounded up to the pool's bucket size), not exact-length.
pub fn auto_save_sync_vars(v: &Vars, buffer: &mut Vec<u8>) -> (bool, Option<Vec<u8>>) {
    if v.class.autosave_override {
        return (true, None);
    }
    let mut w = Vec::new();
    write_auto_save_sync_vars(v, &mut w);
    if buffer.len() < w.len() {
        *buffer = vec![0; w.len()];
    }
    buffer[..w.len()].copy_from_slice(&w);
    (true, Some(buffer.clone()))
}

/// port: LiquidContainer.AutoLoadSyncVars
/// port: PartyBalloon.AutoLoadSyncVars
/// port: ItemBasedFlowRestrictor.AutoLoadSyncVars
/// port: ItemRestrictedWheelSwitch.AutoLoadSyncVars
/// port: DeployableBoomBox.AutoLoadSyncVars
/// port: BiofuelGenerator.AutoLoadSyncVars
/// port: Chandelier.AutoLoadSyncVars
/// port: Mannequin.AutoLoadSyncVars
/// port: DigitSendCodeLock.AutoLoadSyncVars
/// port: VendingMachine.AutoLoadSyncVars
/// — `sync_vars` = `load.msg.baseEntity?.syncVars`.
pub fn auto_load_sync_vars(v: &mut Vars, sync_vars: Option<&[u8]>) -> bool {
    if v.class.autosave_override {
        return true;
    }
    if let Some(b) = sync_vars {
        read_auto_save_sync_vars(v, b);
    }
    true
}

/// port: LiquidContainer.ResetSyncVars
/// port: PartyBalloon.ResetSyncVars
/// port: ItemBasedFlowRestrictor.ResetSyncVars
/// port: ItemRestrictedWheelSwitch.ResetSyncVars
/// port: DeployableBoomBox.ResetSyncVars
/// port: WaterTreatmentWaterTank.ResetSyncVars
/// port: BiofuelGenerator.ResetSyncVars
/// port: Chandelier.ResetSyncVars
/// port: Mannequin.ResetSyncVars
/// port: DigitSendCodeLock.ResetSyncVars
/// port: VendingMachine.ResetSyncVars
/// port: ShutterFrame.ResetSyncVars
/// — base first, then the class's own (BoomBox `Volume` back to 1).
pub fn reset_sync_vars(v: &mut Vars) {
    v.values = v.class.vars.iter().map(|x| (x.reset)()).collect();
}

/// port: LiquidContainer.ShouldInvalidateCache
/// port: PartyBalloon.ShouldInvalidateCache
/// port: ItemBasedFlowRestrictor.ShouldInvalidateCache
/// port: ItemRestrictedWheelSwitch.ShouldInvalidateCache
/// port: DeployableBoomBox.ShouldInvalidateCache
/// port: WaterTreatmentWaterTank.ShouldInvalidateCache
/// port: BiofuelGenerator.ShouldInvalidateCache
/// port: Chandelier.ShouldInvalidateCache
/// port: Mannequin.ShouldInvalidateCache
/// port: DigitSendCodeLock.ShouldInvalidateCache
/// port: VendingMachine.ShouldInvalidateCache
/// port: ShutterFrame.ShouldInvalidateCache
/// — every var in the chain invalidates; other ids are `BaseEntity`'s (false).
pub fn should_invalidate_cache(class: &Class, id: u8) -> bool {
    usize::from(id) < class.vars.len()
}
