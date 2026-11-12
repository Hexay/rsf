//! [`RecEnv`]'s root-motion player: ours' montage clocks (`state::Clock`), the clip vanilla played
//! confirming ours'.

use serde_json::Value;

use super::env::RecEnv;
use super::record::f32_hex;
use super::state::Clock;
use crate::animal::env::MontageId;
use crate::montage::{Clip, Montage};

impl RecEnv<'_, '_> {
    /// `PlayServer`: stops whatever the player was playing, starts ours' clock.
    fn start_montage(&mut self, length: f32, speed: f32, pause_agent: bool) -> MontageId {
        if let Some(c) = self.st.current.take() {
            self.st.montages[c].m.playing = false;
            self.st.unpause(c);
        }
        for c in &mut self.st.montages {
            c.m.playing = false;
        }
        self.st.montages.push(Clock { m: Montage::start(length, speed), next_frame: self.st.frame, pauses: pause_agent });
        let id = self.st.montages.len() - 1;
        self.st.current = Some(id);
        if pause_agent && let Some(l) = &mut self.st.loco {
            l.agent.pause();
        }
        id as MontageId
    }

    pub(super) fn rec_play_montage(&mut self, clip: &Clip, speed: f32, pause_agent: bool) -> MontageId {
        let r = self.find(".PlayServerAndTakeFromPool", |_| true);
        let same = r.is_some_and(|r| {
            r.v.get("data.length").and_then(f32_hex).map(f32::to_bits) == Some(clip.length.to_bits())
                && r.v.get("playbackSpeed").and_then(f32_hex).map(f32::to_bits) == Some(speed.to_bits())
                && r.v.get("pauseAgent").and_then(Value::as_bool) == Some(pause_agent)
        });
        self.check(same, "the montage played");
        self.start_montage(clip.length, speed, pause_agent)
    }

    /// The `RootMotionData` overload (speed 1; its root motion moves the owner: not ported).
    pub(super) fn rec_play_root_motion(&mut self, in_place_length: f32) -> MontageId {
        let r = self.find(".PlayServerAndTakeFromPool", |_| true);
        let theirs = r.and_then(|r| r.v.get("data.inPlaceAnimation.length").and_then(f32_hex));
        self.check(theirs.map(f32::to_bits) == Some(in_place_length.to_bits()), "the root-motion clip played");
        self.start_montage(in_place_length, 1.0, true)
    }

    pub(super) fn rec_montage_playing(&mut self, id: MontageId) -> bool {
        self.st.step_montages(self.st.frame.saturating_sub(1));
        let Some(c) = self.st.montages.get(id as usize) else { return false };
        let ours = c.m.playing;
        if let Some(t) = self.call.pre.get("animState.isPlaying").and_then(Value::as_bool) {
            self.check(t == ours, "montage isPlaying");
        }
        ours
    }

    pub(super) fn rec_stop_montage(&mut self, id: MontageId) {
        let id = id as usize;
        let Some(c) = self.st.montages.get_mut(id) else { return };
        if c.m.playing {
            c.m.playing = false;
            if self.st.current == Some(id) {
                self.st.current = None;
                self.st.unpause(id);
            }
        }
    }
}
