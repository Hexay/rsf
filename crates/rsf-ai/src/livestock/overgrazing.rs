//! `OvergrazedArea`'s grazed-cell tally: grazes per cell decay with time, and the Nth graze marks
//! the grass overgrazed (an `OvergrazedArea` entity, spawned by the host).

use std::collections::BTreeMap;

use crate::math::{V3, floor_to_int};

/// `OvergrazedArea.PruneThreshold`.
pub const PRUNE_THRESHOLD: usize = 256;

/// The `ConVar.Livestock` values grazing reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrazeConvars {
    pub enabled: bool,
    pub radius: f32,
    pub cooldown_minutes: f32,
    pub grazes_until_overgrazed: i32,
    pub debug: bool,
}

impl Default for GrazeConvars {
    fn default() -> Self {
        Self { enabled: true, radius: 5.0, cooldown_minutes: 30.0, grazes_until_overgrazed: 2, debug: false }
    }
}

pub trait GrazeEnv {
    fn time(&self) -> f32;
    /// `DepletedArea.GetAtPosition<OvergrazedArea>(p, radius) != null`.
    fn overgrazed_area_at(&mut self, p: V3, radius: f32) -> bool;
    /// `GameManager.server.CreateEntity(PrefabPath, p) … Spawn()`; false = null.
    fn spawn_overgrazed_area(&mut self, p: V3) -> bool;
    /// `Debug.Log`.
    fn log(&mut self, message: &str);
}

/// `OvergrazedArea.GrazedCell`; `last_grazed` holds the `TimeSince` origin (`Time.time` at the graze).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GrazedCell {
    pub count: i32,
    pub last_grazed: f32,
}

/// `OvergrazedArea.GrazedCells`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GrazedCells(pub BTreeMap<(i32, i32), GrazedCell>);

/// port: OvergrazedArea.DebugOvergrazing
pub fn debug_overgrazing(env: &mut impl GrazeEnv, cv: &GrazeConvars, message: &str) {
    if cv.debug {
        env.log(message);
    }
}

/// port: OvergrazedArea.IsOvergrazed
pub fn is_overgrazed(env: &mut impl GrazeEnv, cv: &GrazeConvars, p: V3) -> bool {
    cv.enabled && env.overgrazed_area_at(p, cv.radius)
}

/// port: OvergrazedArea.GetCell
pub fn get_cell(cv: &GrazeConvars, p: V3) -> (i32, i32) {
    let n = cv.radius.max(1.0);
    (floor_to_int(p[0] / n), floor_to_int(p[2] / n))
}

/// port: OvergrazedArea.MarkOvergrazed
pub fn mark_overgrazed(env: &mut impl GrazeEnv, cv: &GrazeConvars, p: V3) -> bool {
    if !env.spawn_overgrazed_area(p) {
        return false;
    }
    // TODO(exact): Vector3.ToString's "(x.xx, y.yy, z.zz)" formatting
    debug_overgrazing(env, cv, &format!("MARK OVERGRAZED | Grass at position ({:.2}, {:.2}, {:.2}) is now overgrazed", p[0], p[1], p[2]));
    true
}

impl GrazedCells {
    /// port: OvergrazedArea.RegisterGraze
    pub fn register_graze(&mut self, env: &mut impl GrazeEnv, cv: &GrazeConvars, p: V3) {
        if !cv.enabled || env.overgrazed_area_at(p, cv.radius) {
            return;
        }
        let cell = get_cell(cv, p);
        let cooldown = (f64::from(cv.cooldown_minutes) * 60.0) as f32;
        let now = env.time();
        let mut v = self.0.get(&cell).copied().unwrap_or_default();
        if self.0.contains_key(&cell) {
            let since = now - v.last_grazed;
            if since >= cooldown {
                v.count = 0;
            } else if since >= cooldown * 0.5 {
                v.count = floor_to_int(v.count as f32 * 0.5);
            }
        }
        v.count += 1;
        v.last_grazed = now;
        self.0.insert(cell, v);
        let msg = format!("REGISTER GRAZE | Cell ({}, {}) grazed {}/{} times", cell.0, cell.1, v.count, cv.grazes_until_overgrazed);
        debug_overgrazing(env, cv, &msg);
        if self.0.len() >= PRUNE_THRESHOLD {
            self.prune_recovered_cells(env, cv, cooldown);
        }
        if v.count >= cv.grazes_until_overgrazed && mark_overgrazed(env, cv, p) {
            self.0.remove(&cell);
        }
    }

    /// port: OvergrazedArea.PruneRecoveredCells
    pub fn prune_recovered_cells(&mut self, env: &mut impl GrazeEnv, cv: &GrazeConvars, cooldown: f32) {
        let now = env.time();
        let before = self.0.len();
        self.0.retain(|_, c| now - c.last_grazed < cooldown);
        let msg = format!("PRUNE | Dropped {} grown back cells, {} left", before - self.0.len(), self.0.len());
        debug_overgrazing(env, cv, &msg);
    }
}
