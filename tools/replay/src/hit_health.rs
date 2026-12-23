//! What a hit took, from the health its owner's `UpdateMetabolism`s showed: `BasePlayer.Hurt` sends one
//! (`metabolism.SendChanges`) right before its `DirectionalDamage`, which only carries the amount rounded up.

use rsf_net::NetReader;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerMetabolism;

use crate::npc_hits::SAME_FRAME;

/// `PlayerMetabolism.GetChangedMask`'s `BIT_HEALTH`: a delta without it carries no health.
const HEALTH: u32 = 1 << 12;

#[derive(Default)]
pub struct Health {
    last: Option<f32>,
    lost: Option<(f64, f32)>,
}

impl Health {
    /// An `UpdateMetabolism`'s args at `t`.
    pub fn sent(&mut self, t: f64, args: &[u8]) {
        if let Ok(m) = NetReader::new(args).proto::<PlayerMetabolism>(Limits::rpc())
            && (m.changed_mask == 0 || m.changed_mask & HEALTH != 0)
        {
            self.set(t, m.health);
        }
    }

    fn set(&mut self, t: f64, health: f32) {
        self.lost = self.last.replace(health).map(|before| (t, before - health));
    }

    /// The health the hit took when that rounds up to `amount`, else `amount` (none sent, a wound's new health).
    /// TODO(exact): a health change of up to 0.01 before the hit goes unsent (`_lastSentHealth`) and counts as the hit's.
    pub fn damage(&mut self, t: f64, amount: f32) -> f32 {
        self.lost.take().filter(|&(at, lost)| t - at <= SAME_FRAME && lost.ceil() == amount).map_or(amount, |(_, lost)| lost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// vehicles-gunpairing at 51.44: a hit of 4.9 shows as a DirectionalDamage of 5.
    #[test]
    fn a_hit_takes_the_health_the_owner_saw_go() {
        let mut h = Health::default();
        assert_eq!(h.damage(1.0, 5.0), 5.0, "nothing sent");
        h.set(1.0, 32.0);
        h.set(2.0, 27.25);
        assert_eq!(h.damage(2.0, 5.0), 4.75);
        assert_eq!(h.damage(2.0, 5.0), 5.0, "one send, one hit");
        h.set(3.0, 4.0);
        assert_eq!(h.damage(3.0, 30.0), 30.0, "wounded: a new health");
        h.set(4.0, 1.0);
        assert_eq!(h.damage(5.0, 3.0), 3.0, "another frame's");
    }
}
