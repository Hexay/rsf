//! One run of PowergridStageChangeWorkQueue: its list and index between frames. Vanilla stops a
//! frame's jobs on wall time; a replay follows the recorded index (`stage_runs`, tools/replay
//! probe_stage_queue.rs), the live server tells everything in one frame.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::clocks::due::Now;
use crate::gather::pins::SpawnPins;

/// A recorded run: `powergridEntities.Count`, then each frame's `Time.time` (f32 bits) with
/// `currentIndex` after it.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct Recorded {
    pub count: usize,
    pub frames: Vec<(u32, usize)>,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct StageRunPins {
    #[serde(default)]
    stage_runs: Vec<Recorded>,
}

#[derive(Debug, Default)]
pub struct StageRun {
    jobs: Vec<Entity>,
    next: usize,
    recorded: Option<Recorded>,
}

impl StageRun {
    /// A restart over `jobs`; takes the next recorded run, which counts only over as many entities.
    pub fn start(world: &mut World, jobs: Vec<Entity>) -> Self {
        let loaded = crate::clocks::now(world).loaded;
        let recorded = world.get_resource_mut::<SpawnPins>().and_then(|mut p| {
            let runs = &mut p.stage_runs.stage_runs;
            let k = runs.iter().position(|r| r.frames.last().is_some_and(|f| f32::from_bits(f.0) > loaded))?;
            Some(runs.drain(..=k).next_back()?)
        });
        let recorded = recorded.filter(|r| r.count == jobs.len());
        Self { jobs, next: 0, recorded }
    }

    /// This frame's jobs.
    pub fn take_due(&mut self, now: Now) -> Vec<Entity> {
        let end = self.recorded.as_ref().map_or(self.jobs.len(), |r| {
            let k = r.frames.partition_point(|f| f32::from_bits(f.0) <= now.game);
            k.checked_sub(1).map_or(0, |k| r.frames[k].1)
        });
        let from = self.next;
        self.next = end.max(from).min(self.jobs.len());
        self.jobs[from..self.next].to_vec()
    }

    pub fn finished(&self) -> bool {
        self.next >= self.jobs.len()
    }
}
