//! Target picks over the senses' memory: `AIBrainSenses.GetNearest*` and
//! `HumanNPC.GetBestTarget`.

use rsf_ai::math::{distance, dot, inverse_lerp, normalized, sub, V3};

use crate::senses::{SenseHost, Senses};

impl Senses {
    /// port: AIBrainSenses.GetNearest
    /// Vanilla bug kept: the best distance is never updated, so this is the LAST live entity of
    /// the list within range, not the nearest.
    pub fn nearest(&self, list: &[u64], range_fraction: f32, h: &mut dyn SenseHost) -> Option<u64> {
        let me = h.owner_pos();
        let max = f64::from(range_fraction) * f64::from(self.p.max_range);
        let mut result = None;
        for &e in list {
            let Some(f) = h.facts(e) else { continue };
            if f.health <= 0.0 {
                continue;
            }
            if f64::from(distance(f.pos, me)) <= max {
                result = Some(e);
            }
        }
        result
    }

    /// port: AIBrainSenses.GetNearestPlayer
    pub fn nearest_player(&self, range_fraction: f32, h: &mut dyn SenseHost) -> Option<u64> {
        self.nearest(&self.memory.players, range_fraction, h)
    }

    /// port: AIBrainSenses.GetNearestThreat
    pub fn nearest_threat(&self, range_fraction: f32, h: &mut dyn SenseHost) -> Option<u64> {
        self.nearest(&self.memory.threats, range_fraction, h)
    }

    /// port: AIBrainSenses.GetNearestTarget
    pub fn nearest_target(&self, range_fraction: f32, h: &mut dyn SenseHost) -> Option<u64> {
        self.nearest(&self.memory.targets, range_fraction, h)
    }
}

/// port: HumanNPC.GetBestTarget
/// `eyes` = `eyes.position`, `forward` = `eyes.BodyForward()`; strict max over `Senses.Players`.
pub fn best_target(senses: &Senses, me: V3, eyes: V3, forward: V3, sense_range: f32, vision_cone: f32, h: &mut dyn SenseHost) -> Option<u64> {
    let mut best = None;
    let mut score = -1.0f32;
    for &p in &senses.memory.players {
        let Some(f) = h.facts(p) else { continue };
        if f.health <= 0.0 {
            continue;
        }
        let mut s = 1.0 - inverse_lerp(1.0, sense_range, distance(f.pos, me));
        s += inverse_lerp(vision_cone, 1.0, dot(normalized(sub(f.pos, eyes)), forward)) / 2.0;
        s += if h.memory_is_los(&senses.memory, p) { 2.0 } else { 0.0 };
        if s > score {
            best = Some(p);
            score = s;
        }
    }
    best
}
