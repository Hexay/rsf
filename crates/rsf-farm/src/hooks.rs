//! Entity-level reads and hooks the census charges to farming: `BaseEntity.SqrDistance`, the deep
//! sea's food toll, PlanterBox's destroy / reparent hooks into the sprinklers' splash grid.

use crate::math::w;

/// What the hooks ask the engine.
pub trait HookEnv {
    /// `BaseEntity.ClosestPoint(pos)` (rsf-server entity/bounds.rs).
    fn closest_point(&mut self, ent: u64, pos: [f32; 3]) -> [f32; 3];
    /// The base class's `DoServerDestroy`.
    fn base_do_server_destroy(&mut self, ent: u64);
    /// `BaseEntity.OnParentChanging(oldParent, newParent)`.
    fn base_on_parent_changing(&mut self, ent: u64, old: Option<u64>, new: Option<u64>);
    /// `Sprinkler.SplashableGrid.DeregisterEntity(ent)`.
    fn splashable_deregister(&mut self, ent: u64);
    /// `Sprinkler.SplashableGrid.OnParentChanged(ent, oldParent, newParent)`.
    fn splashable_on_parent_changed(&mut self, ent: u64, old: Option<u64>, new: Option<u64>);
}

/// port: BaseEntity.SqrDistance(Vector3) — the difference stored per component, `sqrMagnitude` wide.
pub fn sqr_distance(env: &mut dyn HookEnv, ent: u64, pos: [f32; 3]) -> f32 {
    let c = env.closest_point(ent, pos);
    let d = [c[0] - pos[0], c[1] - pos[1], c[2] - pos[2]];
    (w(d[0]) * w(d[0]) + w(d[1]) * w(d[1]) + w(d[2]) * w(d[2])) as f32
}

/// port: DeepSeaManager.HasPaidFoodToll — `player` is its `userID`, `None` a null player.
pub fn has_paid_food_toll(food_toll_paid: &[u64], player: Option<u64>) -> bool {
    player.is_some_and(|id| food_toll_paid.contains(&id))
}

/// port: PlanterBox.DoServerDestroy
pub fn planter_do_server_destroy(env: &mut dyn HookEnv, planter: u64) {
    env.base_do_server_destroy(planter);
    env.splashable_deregister(planter);
}

/// port: PlanterBox.OnParentChanging
pub fn planter_on_parent_changing(env: &mut dyn HookEnv, planter: u64, old: Option<u64>, new: Option<u64>) {
    env.base_on_parent_changing(planter, old, new);
    env.splashable_on_parent_changed(planter, old, new);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T(Vec<String>);

    impl HookEnv for T {
        fn closest_point(&mut self, _: u64, _: [f32; 3]) -> [f32; 3] {
            [1.0, 2.0, 2.0]
        }
        fn base_do_server_destroy(&mut self, ent: u64) {
            self.0.push(format!("destroy {ent}"));
        }
        fn base_on_parent_changing(&mut self, ent: u64, old: Option<u64>, new: Option<u64>) {
            self.0.push(format!("parent {ent} {old:?} {new:?}"));
        }
        fn splashable_deregister(&mut self, ent: u64) {
            self.0.push(format!("deregister {ent}"));
        }
        fn splashable_on_parent_changed(&mut self, ent: u64, old: Option<u64>, new: Option<u64>) {
            self.0.push(format!("splash {ent} {old:?} {new:?}"));
        }
    }

    #[test]
    fn sqr_distance_to_the_closest_point() {
        assert_eq!(sqr_distance(&mut T::default(), 1, [0.0; 3]), 9.0);
    }

    #[test]
    fn food_toll() {
        assert!(has_paid_food_toll(&[3, 4], Some(4)));
        assert!(!has_paid_food_toll(&[3, 4], Some(5)));
        assert!(!has_paid_food_toll(&[3, 4], None));
    }

    #[test]
    fn planter_hooks_run_the_base_first() {
        let mut env = T::default();
        planter_do_server_destroy(&mut env, 2);
        planter_on_parent_changing(&mut env, 2, Some(1), None);
        assert_eq!(env.0, ["destroy 2", "deregister 2", "parent 2 Some(1) None", "splash 2 Some(1) None"]);
    }
}
