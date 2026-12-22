//! `BaseNavigator`'s A* branch: a destination on an `AStarGraph` (cargo scientists).

use rsf_ai::math::{V3, distance};

use crate::agent_host::AgentHost;
use crate::navigator::{NavType, Navigator};

impl Navigator {
    /// port: BaseNavigator.SetDestination(BasePath,IAIPathNode,float)
    /// `node` at `at`. Gotcha: a failed `FindPath` nulls its `out currentAStarPath` and leaves the
    /// navigation type, so a mover stays `Moving` with nothing to follow.
    pub fn set_destination_node(&mut self, h: &mut dyn AgentHost, node: usize, at: V3, fraction: f32) -> bool {
        if !self.cv.move_ || !self.cv.navthink {
            return false;
        }
        self.paused = false;
        if !self.can_use_astar {
            return false;
        }
        if self.target_node == Some(node) && self.astar_path.is_some() {
            return true;
        }
        let me = h.position();
        if distance(at, me) <= self.stopping_distance {
            return true;
        }
        let Some((start, _)) = h.astar_closest(me) else { return false };
        self.astar_path = h.astar_find_path(start, node).map(|p| p.into_iter().rev().collect());
        if self.astar_path.is_none() {
            return false;
        }
        self.current_speed_fraction = fraction;
        self.target_node = Some(node);
        self.set_current_type(h, NavType::AStar);
        self.destination = at;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nodes 0..4 on a line, 10 m apart; node 9 has no way to it.
    struct Line(V3);

    impl AgentHost for Line {
        fn position(&mut self) -> V3 {
            self.0
        }
        fn astar_closest(&mut self, p: V3) -> Option<(usize, V3)> {
            let i = (p[0] / 10.0).round();
            Some((i as usize, [i * 10.0, 0.0, 0.0]))
        }
        fn astar_find_path(&mut self, start: usize, goal: usize) -> Option<Vec<usize>> {
            (goal < 5 && start != goal).then(|| (start..=goal).collect())
        }
        fn time(&self) -> f32 {
            0.0
        }
        fn set_position(&mut self, p: V3) {
            self.0 = p;
        }
        fn is_on_navmesh(&mut self) -> bool {
            false
        }
        fn agent_enabled(&mut self) -> bool {
            false
        }
        fn set_agent_enabled(&mut self, _: bool) {}
        fn set_agent_stopped(&mut self, _: bool) {}
        fn try_enable_internal_unity_agent(&mut self) {}
        fn is_active_and_enabled(&mut self) -> bool {
            true
        }
        fn sample_position(&mut self, _: V3, _: f32) -> Option<V3> {
            None
        }
        fn warp(&mut self, _: V3) {}
        fn calculate_path(&mut self, _: V3, _: V3, _: bool) -> Option<i32> {
            None
        }
        fn set_path(&mut self) -> bool {
            false
        }
        fn agent_set_destination(&mut self, _: V3) -> bool {
            false
        }
        fn npc_doors_will_open(&mut self) -> bool {
            true
        }
        fn set_avoidance_priority(&mut self, _: i32) {}
        fn range_int(&mut self, min: i32, _: i32) -> i32 {
            min
        }
    }

    fn nav() -> Navigator {
        Navigator { can_use_astar: true, stopping_distance: 0.5, ..Default::default() }
    }

    #[test]
    fn a_path_is_stacked_with_the_start_on_top() {
        let (mut n, mut h) = (nav(), Line([2.0, 0.0, 0.0]));
        assert!(n.set_destination_node(&mut h, 3, [30.0, 0.0, 0.0], 0.3));
        assert_eq!((n.astar_path.as_deref(), n.target_node, n.current), (Some(&[3, 2, 1, 0][..]), Some(3), NavType::AStar));
        n.stop(&mut h);
        assert_eq!((n.astar_path, n.target_node, n.current), (None, None, NavType::None));
    }

    #[test]
    fn a_failed_search_drops_the_path_and_keeps_moving() {
        let (mut n, mut h) = (nav(), Line([2.0, 0.0, 0.0]));
        assert!(n.set_destination_node(&mut h, 3, [30.0, 0.0, 0.0], 0.3));
        assert!(!n.set_destination_node(&mut h, 9, [90.0, 0.0, 0.0], 0.3));
        assert_eq!((n.astar_path, n.target_node, n.current), (None, Some(3), NavType::AStar));
    }
}
