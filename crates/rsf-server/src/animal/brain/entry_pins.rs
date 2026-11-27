//! A replay's state-entry pins: HerdTap's `gen2_state` records `Random.state` before each vanilla
//! `SetState` (`s0`). A live brain's entries after its restored one replay in order: when ours
//! enters the state vanilla's next record names, every draw of that `SetState` comes from its
//! `s0` (vanilla's one global stream: the exit's, the guards' and the state's own draws, such as
//! State_PlayRandomAnimation's `GetRandom`, which no rand record holds). A site the recording has
//! draws its pinned call instead (so its calls stay in order) and the stream resyncs to the state
//! after it. Ours entering another state ends the animal's pins (logged: the first divergence).

use std::collections::VecDeque;

use bevy_ecs::prelude::World;

use super::host::Host;
use crate::clocks::pins::Tick;
use crate::rand::UnityRandom;

/// A recorded entry: the state's name and `s0`.
pub type Pin = (String, [u32; 4]);

/// The entries `q` records after Time.time `after` (f32 bits), in order. A mark rewrites an
/// animal's last entry (same `tt`, state and `s0`): one entry.
pub fn after(q: &VecDeque<Tick>, after: u32) -> VecDeque<Pin> {
    let mut out: VecDeque<Pin> = VecDeque::new();
    let mut last: Option<(u32, &str, [u32; 4])> = None;
    for t in q {
        let (Some(tt), Some(name), Some(s0)) = (t.tt, t.state.as_deref(), t.s0) else { continue };
        if f32::from_bits(tt) <= f32::from_bits(after) || last == Some((tt, name, s0)) {
            continue;
        }
        last = Some((tt, name, s0));
        out.push_back((name.to_owned(), s0));
    }
    out
}

/// The generator a `SetState`'s draws come from.
pub(super) struct Forced {
    g: UnityRandom,
    /// An entry pin (recorded sites draw their calls); a restore's entry precedes the window's
    /// records, so all its draws are `g`'s.
    pinned: bool,
    /// The `SetState` nesting depth it opened at.
    depth: u32,
}

impl Forced {
    pub(super) fn restore(s0: [u32; 4]) -> Self {
        Self { g: UnityRandom::from_state(s0), pinned: false, depth: 0 }
    }

    /// An unrecorded site's draw continues `g` (logged as `cursor`: vanilla's stream, no call of its own).
    #[track_caller]
    pub(super) fn draw<R>(&mut self, rand: &mut World, site: &str, f: impl Fn(&mut UnityRandom) -> R) -> R {
        if self.pinned
            && let Some((r, s1)) = crate::rand::pinned(rand, site, &f)
        {
            self.g = UnityRandom::from_state(s1);
            return r;
        }
        let s0 = self.g.s;
        let r = f(&mut self.g);
        crate::rand::log::record(rand, site, crate::rand::log::Gen::Cursor, s0, self.g.s, std::panic::Location::caller());
        r
    }
}

impl Host {
    /// `SetState(name)` begins: an outermost one ours enters as vanilla's next record forces its draws.
    pub(super) fn entry_begin(&mut self, name: &str) {
        self.set_depth += 1;
        if self.forced.is_some() {
            return;
        }
        let Some((next, s0)) = self.parts.entry_pins.front() else { return };
        if next != name {
            tracing::info!(target: "rsf_server::ai", "entry pins end: ours enters {name}, vanilla's next entry is {next}");
            self.parts.entry_pins.clear();
            return;
        }
        // TODO(exact): retire once ours makes the unrecorded TrySetRoamDestination/RandomChance/GetRandom draws in vanilla's order unaided
        self.forced = Some(Forced { g: UnityRandom::from_state(*s0), pinned: true, depth: self.set_depth });
        self.parts.entry_pins.pop_front();
    }

    pub(super) fn entry_end(&mut self) {
        if self.forced.as_ref().is_some_and(|f| f.pinned && f.depth == self.set_depth) {
            self.forced = None;
        }
        self.set_depth -= 1;
    }
}
