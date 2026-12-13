//! Animator parameters and transition conditions (Unity `AnimatorConditionMode`).

use crate::typed::Condition;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Float,
    Int,
    Bool,
    /// A bool that the transition consuming it resets.
    Trigger,
}

impl ParamKind {
    /// `ValueConstant.m_Type`: 1 float, 3 int, 4 bool, 9 trigger.
    pub fn from_unity(kind: u32) -> Option<Self> {
        match kind {
            1 => Some(Self::Float),
            3 => Some(Self::Int),
            4 => Some(Self::Bool),
            9 => Some(Self::Trigger),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamValue {
    Float(f32),
    Int(i32),
    Bool(bool),
}

impl ParamValue {
    fn as_f32(self) -> f32 {
        match self {
            Self::Float(v) => v,
            Self::Int(v) => v as f32,
            Self::Bool(v) => v as u8 as f32,
        }
    }
}

/// Critically damped spring towards `target` (the Game Programming Gems 4 §1.10 exponential
/// approximation; assumed to be what Unity's damped `SetFloat` uses, not verified).
// see rsf_unity::mathf::smooth_damp, which rsf-game's drivers use: rsf-unity → rsf-physics → rsf-assets, so it can't be called here.
pub fn smooth_damp(cur: f32, target: f32, vel: &mut f32, time: f32, dt: f32) -> f32 {
    if time <= 0.0 || dt <= 0.0 {
        *vel = 0.0;
        return if dt > 0.0 { target } else { cur };
    }
    let omega = 2.0 / time;
    let x = omega * dt;
    let decay = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
    let change = cur - target;
    let temp = (*vel + omega * change) * dt;
    *vel = (*vel - omega * temp) * decay;
    target + (change + temp) * decay
}

const IF: u32 = 1;
const IF_NOT: u32 = 2;
const GREATER: u32 = 3;
const LESS: u32 = 4;
const EQUALS: u32 = 6;
const NOT_EQUAL: u32 = 7;

#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    ids: Vec<u32>,
    kinds: Vec<ParamKind>,
    values: Vec<ParamValue>,
}

impl Params {
    pub fn new(defs: &[(u32, ParamKind, ParamValue)]) -> Self {
        Self {
            ids: defs.iter().map(|d| d.0).collect(),
            kinds: defs.iter().map(|d| d.1).collect(),
            values: defs.iter().map(|d| d.2).collect(),
        }
    }

    fn slot(&self, id: u32) -> Option<usize> {
        self.ids.iter().position(|&i| i == id)
    }

    /// The parameter as a float (ints and bools convert); 0 when the controller lacks it.
    pub fn float(&self, id: u32) -> f32 {
        self.slot(id).map_or(0.0, |i| self.values[i].as_f32())
    }

    /// Sets a parameter of the matching kind; false when the controller has none.
    pub fn set(&mut self, id: u32, v: ParamValue) -> bool {
        let Some(i) = self.slot(id) else { return false };
        let ok = matches!(
            (self.kinds[i], v),
            (ParamKind::Float, ParamValue::Float(_))
                | (ParamKind::Int, ParamValue::Int(_))
                | (ParamKind::Bool | ParamKind::Trigger, ParamValue::Bool(_))
        );
        if ok {
            self.values[i] = v;
        }
        ok
    }

    pub fn set_float(&mut self, id: u32, v: f32) -> bool {
        self.set(id, ParamValue::Float(v))
    }

    /// `Animator.SetFloat(id, target, damp_time, dt)`: the parameter follows `target` as a
    /// critically damped spring whose velocity `vel` the caller keeps per parameter.
    pub fn set_float_damped(&mut self, id: u32, target: f32, damp_time: f32, dt: f32, vel: &mut f32) -> bool {
        let cur = self.float(id);
        self.set_float(id, smooth_damp(cur, target, vel, damp_time, dt))
    }

    pub fn set_trigger(&mut self, id: u32) -> bool {
        self.set(id, ParamValue::Bool(true))
    }

    pub fn holds(&self, c: &Condition) -> bool {
        let Some(i) = self.slot(c.event) else { return false };
        let v = self.values[i].as_f32();
        match c.mode {
            IF => v != 0.0,
            IF_NOT => v == 0.0,
            GREATER => v > c.threshold,
            LESS => v < c.threshold,
            EQUALS => v == c.threshold,
            NOT_EQUAL => v != c.threshold,
            _ => false,
        }
    }

    /// Resets every trigger the conditions read (Unity consumes them when the transition fires).
    pub fn consume_triggers(&mut self, conds: &[Condition]) {
        for c in conds {
            if let Some(i) = self.slot(c.event).filter(|&i| self.kinds[i] == ParamKind::Trigger) {
                self.values[i] = ParamValue::Bool(false);
            }
        }
    }
}
