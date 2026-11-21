//! `ClawMarkSpawner`: claw decals on big trees around a predator, only while `showClawMarks`.

use crate::math::{self, V3};

/// A `TreeEntity` from `GetInSphere(position, radius)`.
pub struct Tree {
    pub id: u64,
    pub has_server_collider: bool,
    pub position: V3,
    pub forward: V3,
    pub extents: V3,
}

pub trait ClawEnv {
    fn is_server(&self) -> bool;
    fn log_issues(&self) -> bool;
    fn log_warning(&mut self, msg: String);
    fn trees_in_sphere(&mut self, center: V3, radius: f32) -> Vec<Tree>;
    fn value(&mut self, site: &'static str) -> f32;
    /// `tree.serverCollider.Raycast(ray(origin, dir), out hit, max)`: (point, normal).
    fn collider_raycast(&mut self, tree: u64, origin: V3, dir: V3, max: f32) -> Option<(V3, V3)>;
    /// `CreateEntity(clawDecal, point, LookRotation(-normal)) as ClawMark`, parented to `tree`
    /// (world position stays) and spawned. None: creation failed.
    fn spawn_claw_mark(&mut self, tree: u64, point: V3, normal: V3) -> Option<u64>;
    fn kill(&mut self, id: u64);
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClawMarkSpawner {
    pub radius: f32,
    pub height: f32,
    pub min_tree_radius: f32,
    pub ratio_of_trees_marked: f32,
    pub claw_marks: Vec<u64>,
}

impl Default for ClawMarkSpawner {
    fn default() -> Self {
        Self { radius: 130.0, height: 1.8, min_tree_radius: 1.4, ratio_of_trees_marked: 0.5, claw_marks: Vec::new() }
    }
}

impl ClawMarkSpawner {
    /// port: Rust.Ai.Gen2.ClawMarkSpawner.InitShared
    /// `show` = the static `showClawMarks` (off by default).
    pub fn init_shared(&mut self, env: &mut impl ClawEnv, position: V3, show: bool) {
        if show {
            self.spawn_claw_marks(env, position);
        }
    }

    /// port: Rust.Ai.Gen2.ClawMarkSpawner.DestroyShared
    pub fn destroy_shared(&mut self, env: &mut impl ClawEnv) {
        self.clear_claw_marks(env);
    }

    /// port: Rust.Ai.Gen2.ClawMarkSpawner.SpawnClawMarks
    pub fn spawn_claw_marks(&mut self, env: &mut impl ClawEnv, position: V3) {
        if !env.is_server() {
            return;
        }
        if env.log_issues() && !self.claw_marks.is_empty() {
            // TODO(exact): vanilla formats baseEntity.ToString().
            env.log_warning("Claw marks already spawned.".into());
            return;
        }
        for t in env.trees_in_sphere(position, self.radius) {
            if env.value("Rust.Ai.Gen2.ClawMarkSpawner.SpawnClawMarks") > self.ratio_of_trees_marked || !t.has_server_collider {
                continue;
            }
            let r = t.extents[0].min(t.extents[2]);
            if r < self.min_tree_radius {
                continue;
            }
            let origin = math::add(t.position, [0.0, self.height, 0.0]);
            let start = math::sub(origin, t.forward.map(|x| x * r));
            let Some((point, normal)) = env.collider_raycast(t.id, start, t.forward, r) else { continue };
            match env.spawn_claw_mark(t.id, point, normal) {
                Some(m) => self.claw_marks.push(m),
                None if env.log_issues() => env.log_warning("Failed to create claw mark.".into()),
                None => {}
            }
        }
    }

    /// port: Rust.Ai.Gen2.ClawMarkSpawner.ClearClawMarks
    pub fn clear_claw_marks(&mut self, env: &mut impl ClawEnv) {
        if !env.is_server() {
            return;
        }
        for &m in &self.claw_marks {
            env.kill(m);
        }
        self.claw_marks.clear();
    }
}
