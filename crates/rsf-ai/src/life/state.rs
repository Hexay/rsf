//! The oracle state that outlives one call: Random, time, montage clocks, the locomotion, tallies.

use std::collections::BTreeMap;

use serde_json::Value;

use super::facts;
use super::loco::Loco;
use super::record::Rec;
use crate::montage::Montage;
use crate::rng::UnityRandom;
use crate::senses::{Facts, Senses};

/// A montage ours started: its clock, the next frame its `PlayServerTick` steps, whether it
/// paused the agent.
#[derive(Debug, Clone)]
pub struct Clock {
    pub m: Montage,
    pub next_frame: u64,
    pub pauses: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Corpse {
    /// `Agent.speed` (desired).
    pub speed: f32,
    pub speeds: [f32; 6],
    pub rotation: [f32; 4],
}

#[derive(Default)]
pub struct EnvState<'w> {
    pub rng: UnityRandom,
    pub now: f64,
    pub frame: u64,
    /// `Time.deltaTime` (the deterministic capture's fixed frame).
    pub dt: f32,
    pub montages: Vec<Clock>,
    /// `RootMotionPlayer.currentPlayState`.
    pub current: Option<usize>,
    pub senses: Senses,
    pub bite_due: Option<f64>,
    /// When ours' `StartRagdoll` invoke is due.
    pub ragdoll_due: Option<f64>,
    /// Ours' agent as it died (the locomotion stops at `OnDied`).
    pub corpse: Option<Corpse>,
    /// None: the agent is answered from the records (no navmesh at hand).
    pub loco: Option<Loco<'w>>,
    pub tally: BTreeMap<String, usize>,
    /// What ours computed and vanilla's record confirmed, by kind.
    pub checked: BTreeMap<String, usize>,
    pub err: Option<String>,
}

impl EnvState<'_> {
    pub fn answer(&mut self, what: &str) {
        *self.tally.entry(what.into()).or_default() += 1;
    }

    pub fn checked(&mut self, what: &str) {
        *self.checked.entry(what.into()).or_default() += 1;
    }

    pub fn fail(&mut self, msg: String) {
        self.err.get_or_insert(msg);
    }

    /// `Senses.FindTarget` = `CanTarget(Target)`, vanilla's call `r` giving the target's facts;
    /// ours' CanTarget must agree with its result.
    pub fn find_target(&mut self, r: Option<&Rec>) -> Option<Facts> {
        let Some(r) = r else {
            self.fail("ours called SenseComponent.CanTarget, vanilla did not".into());
            return None;
        };
        let f = facts::facts(r);
        if f.as_ref().map(|f| f.id) != self.senses.target {
            self.fail(format!("CanTarget #{} on {:?}, ours' target {:?}", r.seq, f.as_ref().map(|f| f.id), self.senses.target));
        }
        let ours = self.senses.find_target(f.as_ref(), self.now).is_some();
        self.checked("senses:CanTarget");
        if Some(ours) != r.ret().and_then(Value::as_bool) {
            self.fail(format!("CanTarget #{}: ours {ours}", r.seq));
        }
        f.filter(|_| ours)
    }

    /// `PlayServerTick` of every running clip up to and including frame `f`; the current one
    /// ending unpauses the agent (`StopServer`).
    pub fn step_montages(&mut self, f: u64) {
        let dt = self.dt;
        for i in 0..self.montages.len() {
            let c = &mut self.montages[i];
            let was = c.m.playing;
            while c.next_frame <= f {
                c.m.tick(dt);
                c.next_frame += 1;
            }
            if was && !c.m.playing && self.current == Some(i) {
                self.current = None;
                self.unpause(i);
            }
        }
    }

    pub fn unpause(&mut self, clock: usize) {
        if self.montages[clock].pauses
            && let Some(l) = &mut self.loco
        {
            l.agent.unpause(&l.nav);
        }
    }

    /// Runs the frames before `frame` that have not run: agent tick, then the montages' tick.
    /// `time` = `Time.time` at `frame` (det frames are exact 1/32 s steps).
    pub fn advance(&mut self, frame: u64, time: f32) {
        let Some(mut done) = self.loco.as_ref().map(|l| l.done) else { return };
        while done + 1 < frame {
            let f = done + 1;
            let t = (f64::from(time) - (frame - f) as f64 * f64::from(self.dt)) as f32;
            if let Some(l) = &mut self.loco {
                l.tick(f, t);
            }
            self.step_montages(f);
            done = f;
        }
    }
}
