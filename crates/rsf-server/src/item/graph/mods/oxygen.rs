//! ItemModGiveOxygen (scuba tank, submarine air).

use super::super::{Effect, ItemGraph, ItemRef};

/// `ItemModGiveOxygen`'s fields; `cycle_time` is ModInit's (a sibling ItemModCycle's
/// `timeBetweenCycles`, else 1). `inhaled` is component state shared by every item.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GiveOxygen {
    pub amount_to_consume: i32,
    pub inhale_effect: String,
    pub exhale_effect: String,
    pub bubbles_effect: String,
    pub cycle_time: f32,
    pub inhaled: bool,
}

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemModGiveOxygen.DoAction — breathing from a worn tank while low on air.
    /// TODO(exact): the effects' `jaw` bone and forward normal.
    #[crate::probe::hit]
    pub fn give_oxygen_do_action(&mut self, i: ItemRef, m: usize, g: &GiveOxygen, player: u64) {
        if !self.item_has_condition(i) || self.item_condition_normalized(i) == 0.0 {
            return;
        }
        let Some(p) = self.entity_ref(player).and_then(|p| self.entities[&p].player) else { return };
        let num = super::super::mathf_clamp(0.525, 0.0, 1.0);
        let worn = self.item(i).parent.is_some() && self.item(i).parent == p.wear;
        if p.air_factor > num || !worn {
            return;
        }
        let effect = if g.inhaled { &g.exhale_effect } else { &g.inhale_effect };
        self.effects.push(Effect::RunEffect { prefab: effect.clone(), entity: player });
        let inhaled = !g.inhaled;
        let itemid = self.item(i).itemid;
        if let Some(super::ItemModKind::GiveOxygen(c)) = self.defs.get_mut(&itemid).map(|d| &mut d.mods[m].kind) {
            c.inhaled = inhaled;
        }
        if !inhaled && p.eyes_water_depth > 3.0 {
            self.effects.push(Effect::RunEffect { prefab: g.bubbles_effect.clone(), entity: player });
        }
        self.item_lose_condition(i, g.amount_to_consume as f32);
        self.effects.push(Effect::AddOxygen { player, amount: 1.0 });
    }

    /// port: Item.LoseCondition — TODO(exact): `Debugging.disablecondition` and OnBroken's body.
    #[crate::probe::hit]
    pub fn item_lose_condition(&mut self, i: ItemRef, amount: f32) {
        if !self.item_has_condition(i) {
            return;
        }
        let num = self.item(i).condition;
        self.item_set_condition(i, num - amount);
        let c = self.item(i).condition;
        if c <= 0.0 && c < num {
            self.effects.push(Effect::OnBroken(i));
        }
    }
}
