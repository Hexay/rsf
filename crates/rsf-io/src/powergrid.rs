//! PowergridManager's arithmetic over the `Powergrid` convars and the stage config: the stage
//! for a fuse count, the powerline energy, the fuse decay scales. The manager (fuse registry,
//! ticks, stage-change queue) is the host's: rsf-server `io/grid` (docs/server/DEPLOYABLES.md
//! § Powergrid).

/// The `Powergrid` convars the manager reads (vanilla defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridConvars {
    pub enabled: bool,
    pub simulate_fuses: i32,
    pub fuse_lifespan: f32,
    pub full_decay_count: i32,
    pub slow_min: f32,
    pub slow_max: f32,
    pub low_pop: i32,
    pub high_pop: i32,
    pub low_pop_scale: f32,
    pub base_output: i32,
    pub max_output: i32,
}

impl Default for GridConvars {
    fn default() -> Self {
        Self {
            enabled: true,
            simulate_fuses: 0,
            fuse_lifespan: 9600.0,
            full_decay_count: 3,
            slow_min: 0.08,
            slow_max: 0.12,
            low_pop: 10,
            high_pop: 100,
            low_pop_scale: 0.25,
            base_output: 5,
            max_output: 50,
        }
    }
}

use rsf_unity::mathf::{inverse_lerp_exact, lerp_exact as lerp};

/// port: PowergridStageConfig.GetStageForFuseCount — the last stage whose `requiredFuses` the
/// count reaches (stages are 1-based).
pub fn stage_for_fuse_count(required: &[i32], fuses: i32) -> i32 {
    required.iter().enumerate().fold(0, |stage, (i, &r)| if fuses >= r { i as i32 + 1 } else { stage })
}

/// port: PowergridManager.Server_GetPowerPlantInsertedFuses
pub fn inserted_fuses(inserted: usize, c: &GridConvars) -> i32 {
    crate::trace::mark("PowergridManager.Server_GetPowerPlantInsertedFuses");
    (inserted as i32 + c.simulate_fuses).max(0)
}

/// port: PowergridManager.CalculateCurrentStage
pub fn calculate_current_stage(required: &[i32], inserted: usize, c: &GridConvars) -> i32 {
    if !c.enabled {
        return 0;
    }
    stage_for_fuse_count(required, inserted_fuses(inserted, c))
}

/// port: PowergridManager.Server_GetCurrentPowerlineEnergy (manager and stage config present)
pub fn powerline_energy(inserted: usize, sockets: i32, c: &GridConvars) -> i32 {
    let n = inserted_fuses(inserted, c);
    if n <= 0 {
        return 0;
    }
    let t = if sockets > 1 { ((n - 1) as f32 / (sockets - 1) as f32).clamp(0.0, 1.0) } else { 0.0 };
    rsf_unity::cast::f32_i32(lerp(c.base_output as f32, c.max_output as f32, t))
}

/// port: SeedRandom.Wanghash01
fn wanghash01(x: u32) -> f32 {
    crate::climate::wanghash(x) as f32 * 2.328_306_4e-10
}

/// port: PowergridManager.Server_GetSlowDecayRateScale — a fraction per fuse uid.
pub fn slow_decay_rate_scale(uid: u64, c: &GridConvars) -> f32 {
    let min = c.slow_min.max(0.0);
    let max = c.slow_max.max(min);
    if max <= 0.0 {
        return 0.0;
    }
    if min >= max {
        return min;
    }
    lerp(min, max, wanghash01((uid ^ (uid >> 32)) as u32))
}

/// port: PowergridManager.Server_GetPopDecayRateScale
pub fn pop_decay_rate_scale(players: i32, c: &GridConvars) -> f32 {
    if players >= c.high_pop {
        return 1.0;
    }
    let (a, b) = (c.low_pop as f32, c.high_pop as f32);
    let t = inverse_lerp_exact(a, b, players as f32);
    lerp(c.low_pop_scale, 1.0, t)
}

/// port: PowergridManager.Server_GatherFullDecayFuses — the `fullDecayCount` lowest conditions
/// among the active fuses (`None`: inactive), as indices; ties keep the earlier fuse first.
pub fn full_decay_fuses(conditions: &[Option<f32>], c: &GridConvars) -> Vec<usize> {
    let n = c.full_decay_count;
    let mut out: Vec<usize> = Vec::new();
    if n <= 0 {
        return out;
    }
    for (i, cond) in conditions.iter().enumerate() {
        let Some(cond) = *cond else { continue };
        let at = out.iter().position(|&j| conditions[j].is_some_and(|x| cond < x)).unwrap_or(out.len());
        if (at as i32) < n {
            out.insert(at, i);
            if out.len() as i32 > n {
                out.pop();
            }
        }
    }
    out
}

/// port: PowergridFuseBox.Server_DeteriorateFuse's loss — `max / fuseLifespanSeconds × scale ×
/// dt`; `None` when the fuse doesn't decay.
pub fn fuse_condition_loss(max: f32, scale: f32, dt: f32, c: &GridConvars) -> Option<f32> {
    if max <= 0.0 || c.fuse_lifespan <= 0.0 || scale <= 0.0 {
        return None;
    }
    Some(max / c.fuse_lifespan * scale * dt)
}

/// port: PowergridStageConfig.get_instance — loaded once from
/// `assets/content/config/powergridstageconfig.asset` (the stages' `requiredFuses`).
pub fn stage_config_instance<'a>(cache: &'a mut Option<Vec<i32>>, env: &mut dyn crate::env::Env) -> Option<&'a [i32]> {
    if cache.is_none() {
        *cache = env.powergrid_stage_config();
    }
    cache.as_deref()
}

/// PowergridManager's `spawnedPowergridAccessPoints` (a ListHashSet) and `noOfAccessPoints`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AccessPoints {
    pub spawned: crate::workq::WorkQueue,
    pub count: i32,
}

/// port: PowergridManager.Server_AddPowergridAccessPoint — the count rises even for a repeat.
/// port: PowergridIOAccessPoint.ServerInit — after the base's.
pub fn add_access_point(a: &mut AccessPoints, id: u64) {
    a.spawned.add(id);
    a.count += 1;
}

/// port: PowergridManager.Server_RemovePowergridAccessPoint
/// port: PowergridIOAccessPoint.DoServerDestroy — after the base's.
pub fn remove_access_point(a: &mut AccessPoints, id: u64) {
    a.spawned.remove(id);
    a.count -= 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_and_energy() {
        let c = GridConvars::default();
        assert_eq!(stage_for_fuse_count(&[1, 5, 10], 0), 0);
        assert_eq!(stage_for_fuse_count(&[1, 5, 10], 7), 2);
        assert_eq!(powerline_energy(1, 20, &c), 5);
        assert_eq!(powerline_energy(20, 20, &c), 50);
        assert_eq!(pop_decay_rate_scale(0, &c), 0.25);
        assert_eq!(full_decay_fuses(&[Some(5.0), None, Some(3.0), Some(5.0), Some(1.0)], &GridConvars { full_decay_count: 2, ..c }), vec![4, 2]);
    }
}
