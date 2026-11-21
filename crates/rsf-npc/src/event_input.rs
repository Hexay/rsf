//! The `BaseAIEvent.Execute` overrides that read the entity in `InputEntityMemorySlot`.

use crate::event::{Event, EventKind};
use crate::host::Host;
use crate::math::distance_2d;
use crate::memory::Memory;

impl Event {
    pub(crate) fn execute_on_input(&mut self, h: &mut dyn Host, m: &mut Memory, owner: u64) {
        use EventKind::*;
        let input = m.entity.get(self.input_slot);
        match self.kind {
            AttackTick => self.attack_tick(h, input),
            HealthBelow => {
                self.result = self.inverted;
                if let Some(c) = input.and_then(|e| h.combat(e)) {
                    self.set(c.health_fraction < self.value);
                }
            }
            IsMounted => self.is_mounted(h, m, input),
            Reloading => {
                self.result = false;
                if let Some(r) = input.and_then(|e| h.is_reloading(e)) {
                    self.set(r);
                }
            }
            InRange => self.in_range(h, input, owner),
            InRangeOfHome => {
                self.result = false;
                let home = m.position.get(4).unwrap_or_default();
                if let Some(a) = h.position(owner) {
                    self.set(distance_2d(a, home) <= self.value);
                }
            }
            InAttackRange => self.in_attack_range(h, input),
            IsVisible => self.is_visible(h, input),
            TargetLost => self.target_lost(h, input, owner),
            Attacked => self.attacked(h, m, input, owner),
            PerformedAttack => self.performed_attack(h, m, input, owner),
            _ => {}
        }
    }

    /// port: AttackTickAIEvent.Execute
    fn attack_tick(&mut self, h: &mut dyn Host, input: Option<u64>) {
        self.result = self.inverted;
        if h.owner_attacks() {
            let los = h.is_los(input);
            h.attack_tick(self.delta_time, input, los);
            self.result = !self.inverted;
        }
    }

    /// port: IsMountedAIEvent.Execute
    fn is_mounted(&mut self, h: &mut dyn Host, m: &mut Memory, input: Option<u64>) {
        self.result = false;
        if let Some(mounted) = input.and_then(|e| h.is_mounted(e)) {
            self.result = mounted != self.inverted;
            if self.result && self.sets_output() {
                m.entity.set(input, self.output_slot, h.realtime());
            }
        }
    }

    /// port: InRangeAIEvent.Execute
    fn in_range(&mut self, h: &mut dyn Host, input: Option<u64>, owner: u64) {
        self.result = false;
        if let (Some(a), Some(b)) = (h.position(owner), input.and_then(|e| h.position(e))) {
            self.set(distance_2d(a, b) <= self.value);
        }
    }

    /// port: InAttackRangeAIEvent.Execute
    fn in_attack_range(&mut self, h: &mut dyn Host, input: Option<u64>) {
        self.result = false;
        if let Some(r) = input.and_then(|e| h.is_target_in_range(e)) {
            self.set(r);
        }
    }

    /// port: IsVisibleAIEvent.Execute
    fn is_visible(&mut self, h: &mut dyn Host, input: Option<u64>) {
        self.result = false;
        if let Some(e) = input
            && h.owner_attacks()
        {
            let los = h.is_los(Some(e));
            self.set(los);
        }
    }

    /// port: TargetLostAIEvent.Execute
    /// Gotcha: a non-combat entity counts as lost (`BaseEntity.Health()` is 0).
    fn target_lost(&mut self, h: &mut dyn Host, input: Option<u64>, owner: u64) {
        let inv = self.inverted;
        self.result = inv;
        let (Some(e), Some(c)) = (input, input.and_then(|e| h.combat(e))) else {
            self.result = !inv;
            return;
        };
        let (Some(a), Some(b)) = (h.position(e), h.position(owner)) else {
            self.result = !inv;
            return;
        };
        let lost = rsf_ai::math::distance(a, b) > h.target_lost_range()
            || c.health <= 0.0
            || (c.is_player && c.is_dead)
            || (h.ignore_safe_zone_players() && c.is_player && h.in_safe_zone(e));
        if lost {
            self.result = !inv;
        }
    }

    /// port: AttackedAIEvent.Execute
    fn attacked(&mut self, h: &mut dyn Host, m: &mut Memory, input: Option<u64>, owner: u64) {
        let inv = self.inverted;
        self.result = inv;
        let since = self.last_execute_time;
        self.last_execute_time = h.time();
        let Some(e) = input else { return };
        let Some(c) = h.combat(e) else { return };
        let Some(attacker) = c.last_attacker.filter(|&a| c.last_attacked_time >= since && a != e) else { return };
        let skip = m.entity.get(5) == Some(attacker)
            && h.combat(attacker).is_some_and(|a| a.is_player && a.last_dealt_damage_to == Some(owner));
        if !skip {
            if self.sets_output() {
                m.entity.set(Some(attacker), self.output_slot, h.realtime());
            }
            self.result = !inv;
        }
    }

    fn performed_attack(&mut self, h: &mut dyn Host, m: &mut Memory, input: Option<u64>, owner: u64) {
        let inv = self.inverted;
        self.result = false;
        let since = self.last_execute_time;
        self.last_execute_time = h.time();
        let Some(e) = input else { return };
        let Some(c) = h.combat(e) else { return };
        if c.last_dealt_damage_time < since {
            self.result = inv;
            return;
        }
        let Some(victim) = c.last_dealt_damage_to.filter(|&v| v != e) else { return };
        let skip = c.is_player && m.entity.get(5) == Some(e) && victim == owner && matches!(h.layer(victim), 21 | 8);
        if !skip {
            if self.sets_output() {
                m.entity.set(Some(victim), self.output_slot, h.realtime());
            }
            self.result = !inv;
        }
    }
}
