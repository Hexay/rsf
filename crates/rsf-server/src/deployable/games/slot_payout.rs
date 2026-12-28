//! `SlotMachinePayoutSettings` (scriptables.json) and what a result pays.

use bevy_ecs::prelude::*;
use serde_json::{Map, Value};

use crate::truth::{ItemDefinitions, Prefabs};

struct Payout {
    results: [i32; 3],
    itemid: i32,
    amount: i32,
    effect: Option<String>,
}

struct FacePayout {
    result: i32,
    itemid: i32,
    amount: i32,
}

pub struct Settings {
    pub spin_cost: f32,
    pub spin_duration: f32,
    pub total_stops: i32,
    pub default_effect: String,
    virtual_faces: Vec<i32>,
    payouts: Vec<Payout>,
    faces: Vec<FacePayout>,
}

/// A win: the item, its amount without the multiplier, `effect` when the payout overrides the default one.
pub struct Win {
    pub itemid: i32,
    pub amount: i32,
    pub bonus: i32,
    pub effect: Option<String>,
}

fn int(m: &Value, key: &str) -> Option<i32> {
    m.get(key)?.as_i64()?.try_into().ok()
}

fn amount(item: &Value) -> Option<f32> {
    item.get("amount")?.as_f64().map(|x| x as f32)
}

/// An `ItemAmount` as (item id, `(int)amount`).
fn item_amount(defs: &ItemDefinitions, v: &Value) -> Option<(i32, i32)> {
    let item = v.get("Item")?;
    let name = item.get("itemDef")?.as_str()?.trim_start_matches("item:");
    Some((defs.by_name(name)?.itemid, crate::math::cast::f64_i32(f64::from(amount(item)?))))
}

fn parse(defs: &ItemDefinitions, m: &Map<String, Value>, spin_duration: f32) -> Option<Settings> {
    let payouts = m.get("Payouts")?.as_array()?.iter().map(|p| {
        let (itemid, amount) = item_amount(defs, p)?;
        let effect = p.get("OverrideWinEffect").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        Some(Payout { results: [int(p, "Result1")?, int(p, "Result2")?, int(p, "Result3")?], itemid, amount, effect })
    });
    let faces = m.get("FacePayouts")?.as_array()?.iter().map(|p| {
        let (itemid, amount) = item_amount(defs, p)?;
        Some(FacePayout { result: int(p, "Result")?, itemid, amount })
    });
    Some(Settings {
        spin_cost: amount(m.get("SpinCost")?)?,
        spin_duration,
        total_stops: m.get("TotalStops")?.as_i64()?.try_into().ok()?,
        default_effect: m.get("DefaultWinEffect").and_then(Value::as_str).unwrap_or_default().to_owned(),
        virtual_faces: m.get("VirtualFaces")?.as_array()?.iter().map(|v| v.as_i64()?.try_into().ok()).collect::<Option<_>>()?,
        payouts: payouts.collect::<Option<_>>()?,
        faces: faces.collect::<Option<_>>()?,
    })
}

/// The machine's `PayoutSettings` and `SpinDuration`.
pub fn settings(world: &World, machine: Entity) -> Option<Settings> {
    let fields = crate::deployable::ctx::prefab(world, machine)?.io.as_ref()?;
    let duration = fields.get("SpinDuration")?.as_f64()? as f32;
    let table = world.resource::<Prefabs>().scriptables.get(fields.get("PayoutSettings")?.as_str()?)?;
    parse(world.resource::<ItemDefinitions>(), table, duration)
}

impl Settings {
    /// RandomSpinResult's walk over `VirtualFaces`; 15 past the last stop.
    pub fn face_at(&self, stop: i32) -> i32 {
        let mut end = 0;
        for (face, stops) in (0..).zip(&self.virtual_faces) {
            end += stops;
            if stop < end {
                return face;
            }
        }
        15
    }

    /// The results of `Payouts[index]`.
    pub fn forced_row(&self, index: i32) -> Option<[i32; 3]> {
        self.payouts.get(usize::try_from(index).ok()?).map(|p| p.results)
    }

    /// port: SlotMachine.CalculatePayout — a full row also pays the bonus of its faces.
    #[crate::probe::hit]
    pub fn payout(&self, results: [i32; 3]) -> Option<Win> {
        let (mut bonus, mut face_item) = (0, 0);
        for f in &self.faces {
            for _ in results.iter().filter(|&&r| r == f.result) {
                bonus += f.amount;
            }
            if bonus > 0 {
                face_item = f.itemid;
            }
        }
        if let Some(p) = self.payouts.iter().find(|p| p.results == results) {
            return Some(Win { itemid: p.itemid, amount: p.amount, bonus, effect: p.effect.clone() });
        }
        (bonus > 0).then_some(Win { itemid: face_item, amount: 0, bonus, effect: None })
    }
}
