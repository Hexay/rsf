//! `Sheep`'s shearing: a flesh-gathering tool that does no damage takes the heaviest-weighted
//! woolly quadrant under the hit, hands over a quarter of the fleece and wears the tool. What is
//! left unshorn goes to the corpse.

use super::produce::{ALL_SHORN, Fleece, SHEAR_TIMER};
use super::sync::SyncQueue;
use super::{Convars, Gene, Livestock, LivestockEnv, genome};
use crate::math::{self, V3};

/// `LivestockFleece.Quadrant`.
pub const QUADRANTS: i32 = 4;
/// `Sheep.WoolGrace`.
const WOOL_GRACE: f32 = 0.12;

/// `ItemAmount` (`itemDef` None = null).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemAmount {
    pub item: Option<i32>,
    pub amount: f32,
}

/// `ResourceDispenser.GatherPropertyEntry`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GatherEntry {
    pub gather_damage: f32,
    pub destroy_fraction: f32,
}

/// `HitInfo` as `OnAttacked` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShearHit {
    /// `InitiatorPlayer` (Unity-null as None).
    pub initiator_player: Option<u64>,
    pub is_projectile: bool,
    pub weapon: Option<u64>,
    pub hit_position_world: V3,
}

/// `Sheep.ShearEffect` / `ShearWoolEffect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShearFx {
    Shear,
    Wool,
}

pub trait ShearEnv: LivestockEnv + SyncQueue {
    fn is_server(&self) -> bool;
    /// `(weapon as BaseMelee)?.gathering` + `GetGatherInfoFromIndex(Flesh)`; None at any null.
    fn flesh_gather_entry(&mut self, weapon: Option<u64>) -> Option<GatherEntry>;
    /// `Fleece != null` (`GetComponent<LivestockFleece>`).
    fn has_fleece(&mut self) -> bool;
    /// `Fleece.WeightAt(worldPoint, quadrant)`.
    fn fleece_weight_at(&mut self, point: V3, quadrant: i32) -> f32;
    /// `Effect.server.Run(fx.resourcePath, this, …)` when the ref is set and valid.
    fn run_effect(&mut self, fx: ShearFx);
    /// `ItemManager.Create(item, amount)` + `SetItemOwnership(player, Gathered)` +
    /// `GiveItem(…, ResourceHarvested, BackpackOverflow)`.
    fn give_shear_item(&mut self, player: u64, item: i32, amount: i32);
    /// `TrustsToHandle` / `OnGrabbedBy` (rsf-server's ports).
    fn trusts_to_handle(&mut self, player: u64) -> bool;
    fn on_grabbed_by(&mut self, player: u64);
    /// `Analytics.Azure.OnLivestockSheepSheared`.
    fn analytics_sheared(&mut self, player: u64);
    /// `PersistentTimer.Start(seconds)` of timer `id`.
    fn start_timer(&mut self, id: i32, seconds: f32);
    /// `(info.Weapon as BaseMelee)?.LoseCondition(GetConditionLoss())`.
    fn wear_melee(&mut self, weapon: Option<u64>);
    fn base_on_attacked(&mut self);
    /// `info.damageTypes.Clear()` + `info.DoHitEffects = false`.
    fn suppress_hit(&mut self);
    /// `info.DidGather = true`.
    fn set_did_gather(&mut self);
    fn do_hit_notify(&mut self);
}

/// The sheep's serialized `ShearItems` / `ShearCooldown`.
#[derive(Debug, Clone, PartialEq)]
pub struct ShearParams {
    pub shear_items: Vec<Option<ItemAmount>>,
    pub shear_cooldown: f32,
}

impl Default for ShearParams {
    fn default() -> Self {
        Self { shear_items: Vec::new(), shear_cooldown: 300.0 }
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.get_ShornFleece — the base class: 0.
pub fn base_shorn_fleece() -> i32 {
    0
}

/// port: Rust.Ai.Gen2.LivestockAnimal.AddCorpseYield — the base class adds nothing.
pub fn base_add_corpse_yield(_dispenser: Option<&mut Vec<ItemAmount>>) {}

/// port: Rust.Ai.Gen2.Sheep.QuarterSplit
fn quarter_split(total: i32, quarters: i32) -> i32 {
    total.wrapping_mul(quarters) / 4
}

/// The defined entries of `ShearItems` (`itemAmount != null && itemDef != null`).
fn defined(p: &ShearParams) -> impl Iterator<Item = (i32, ItemAmount)> + '_ {
    p.shear_items.iter().flatten().filter_map(|a| a.item.map(|i| (i, *a)))
}

impl Fleece {
    /// port: Rust.Ai.Gen2.Sheep.get_ShornFleece
    pub fn shorn_fleece(&self) -> i32 {
        self.shorn_quadrants
    }

    /// port: Rust.Ai.Gen2.Sheep.HasWool
    pub fn has_wool(&self, quadrant: i32) -> bool {
        self.shorn_quadrants & (1 << quadrant) == 0
    }

    /// port: Rust.Ai.Gen2.Sheep.get_ShornCount
    pub fn shorn_count(&self) -> i32 {
        (0..QUADRANTS).filter(|&q| !self.has_wool(q)).count() as i32
    }

    /// port: Rust.Ai.Gen2.Sheep.FleeceAmount
    pub fn fleece_amount(a: &Livestock, cv: &Convars, item: &ItemAmount) -> i32 {
        if item.amount <= 0.0 {
            return 0;
        }
        math::round_to_int(item.amount * genome::gene_scale(a.genes, Gene::Yield, cv))
    }

    /// port: Rust.Ai.Gen2.Sheep.ShornAmount
    fn shorn_amount(&self, a: &Livestock, cv: &Convars, item: &ItemAmount) -> i32 {
        let total = Self::fleece_amount(a, cv, item);
        let n = self.shorn_count();
        if n <= 0 {
            return 0;
        }
        quarter_split(total, n) - quarter_split(total, n - 1)
    }

    /// port: Rust.Ai.Gen2.Sheep.UnshornAmount
    pub fn unshorn_amount(&self, a: &Livestock, cv: &Convars, item: &ItemAmount) -> i32 {
        let n = Self::fleece_amount(a, cv, item);
        n - quarter_split(n, self.shorn_count())
    }

    /// port: Rust.Ai.Gen2.Sheep.AddCorpseYield
    pub fn add_corpse_yield(&self, a: &Livestock, cv: &Convars, p: &ShearParams, dispenser: Option<&mut Vec<ItemAmount>>) {
        let Some(d) = dispenser else { return };
        if a.is_infant() {
            return;
        }
        for (item, amt) in defined(p) {
            let n = self.unshorn_amount(a, cv, &amt);
            if n > 0 {
                d.push(ItemAmount { item: Some(item), amount: n as f32 });
            }
        }
    }

    /// port: Rust.Ai.Gen2.Sheep.CanBeSheared
    fn can_be_sheared(&self, a: &Livestock, env: &mut impl ShearEnv, player: Option<u64>) -> bool {
        player.is_some() && !env.own_is_dead() && !a.is_infant() && self.shorn_quadrants != ALL_SHORN
    }

    /// port: Rust.Ai.Gen2.Sheep.IsShearTool
    fn is_shear_tool(env: &mut impl ShearEnv, weapon: Option<u64>) -> bool {
        let Some(g) = env.flesh_gather_entry(weapon) else { return false };
        g.gather_damage > 0.0 && g.destroy_fraction <= 0.0
    }

    /// port: Rust.Ai.Gen2.Sheep.TryPickShearQuadrant
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn try_pick_shear_quadrant(&self, env: &mut impl ShearEnv, point: V3) -> Option<i32> {
        if !env.has_fleece() {
            return None;
        }
        let mut best = 0.0f32;
        let mut out = None;
        for q in 0..QUADRANTS {
            if !self.has_wool(q) {
                continue;
            }
            let w = env.fleece_weight_at(point, q);
            if !(w < WOOL_GRACE) && !(w <= best) {
                best = w;
                out = Some(q);
            }
        }
        out
    }

    /// port: Rust.Ai.Gen2.Sheep.WouldShear — the quadrant, None = false.
    pub fn would_shear(&self, a: &Livestock, env: &mut impl ShearEnv, info: Option<&ShearHit>) -> Option<i32> {
        let info = info?;
        info.initiator_player?;
        if info.is_projectile || !Self::is_shear_tool(env, info.weapon) || !self.can_be_sheared(a, env, info.initiator_player) || !env.has_fleece() {
            return None;
        }
        self.try_pick_shear_quadrant(env, info.hit_position_world)
    }

    /// port: Rust.Ai.Gen2.Sheep.GiveShearItems
    fn give_shear_items(&self, a: &Livestock, env: &mut impl ShearEnv, cv: &Convars, p: &ShearParams, player: u64) {
        for (item, amt) in defined(p) {
            let n = self.shorn_amount(a, cv, &amt);
            if n > 0 {
                env.give_shear_item(player, item, n);
            }
        }
    }

    /// port: Rust.Ai.Gen2.Sheep.Shear
    pub fn shear(&mut self, a: &Livestock, env: &mut impl ShearEnv, cv: &Convars, p: &ShearParams, player: Option<u64>, quadrant: i32) -> bool {
        if !self.can_be_sheared(a, env, player) || !self.has_wool(quadrant) {
            return false;
        }
        let Some(player) = player else { return false };
        let v = self.shorn_quadrants | (1 << quadrant);
        self.set_shorn_quadrants(env, v);
        env.run_effect(ShearFx::Shear);
        env.run_effect(ShearFx::Wool);
        self.give_shear_items(a, env, cv, p, player);
        if !env.trusts_to_handle(player) {
            env.on_grabbed_by(player);
        }
        env.analytics_sheared(player);
        let seconds = p.shear_cooldown / genome::gene_scale(a.genes, Gene::Yield, cv);
        env.start_timer(i32::from(SHEAR_TIMER), seconds);
        true
    }

    /// port: Rust.Ai.Gen2.Sheep.WearShearTool
    fn wear_shear_tool(env: &mut impl ShearEnv, info: &ShearHit) {
        env.wear_melee(info.weapon);
        env.set_did_gather();
    }

    /// port: Rust.Ai.Gen2.Sheep.OnAttacked
    pub fn on_attacked(&mut self, a: &Livestock, env: &mut impl ShearEnv, cv: &Convars, p: &ShearParams, info: Option<&ShearHit>) {
        let Some(q) = self.would_shear(a, env, info) else {
            env.base_on_attacked();
            return;
        };
        let Some(info) = info else { return };
        if env.is_server() {
            if !self.shear(a, env, cv, p, info.initiator_player, q) {
                env.base_on_attacked();
                return;
            }
            Self::wear_shear_tool(env, info);
        }
        env.suppress_hit();
        if !env.own_is_dead() {
            env.do_hit_notify();
        }
    }
}
