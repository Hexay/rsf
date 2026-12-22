//! Externally driven movement: another program (rsf-game) owns the player's position and model
//! state and the client only ticks it out at [`crate::movement::TICK_INTERVAL`].

use crate::client::Client;
use crate::error::Result;
use crate::movement::Mover;

impl Client {
    /// The tick builder; `None` before the join spawned us.
    pub fn mover_mut(&mut self) -> Option<&mut Mover> {
        self.mover.as_mut()
    }

    /// Server position corrections (RPC `ForcePositionTo*`) received so far; each one has
    /// already moved the mover to the forced position.
    pub fn corrections(&self) -> u64 {
        self.report.corrections
    }

    /// Takes over a parent change of our player's snapshot: ticks from now on are in the new parent's space
    /// and name it, as the real client's.
    pub fn follow_parent(&mut self) {
        let Some((parent, pos)) = self.cache.own_player().map(|e| (e.parent, e.pos.clone())) else { return };
        if let Some(m) = self.mover.as_mut().filter(|m| m.parent != parent) {
            (m.parent, m.pos) = (parent, pos);
        }
    }

    /// Ticks every `TICK_INTERVAL` while handling inbound traffic. `input` sets the mover's
    /// position, angles and model state for the next tick and returns its buttons, or `None` to
    /// stop.
    pub async fn drive_with(
        &mut self,
        mut input: impl FnMut(&mut Self) -> Option<i32>,
    ) -> Result<()> {
        self.drive(|c, _| input(c).map(|buttons| (buttons, 0.0)))
            .await
    }
}
