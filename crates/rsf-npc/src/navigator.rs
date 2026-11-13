//! `BaseNavigator` (NPCPlayer's): the destination layer over the agent — SetDestination's gates,
//! throttle and nav-type pick, Stop, enabling the agent and placing it on the navmesh. The agent
//! itself (Detour corridor, movement) is [`AgentHost`]: rsf-ai's `agent` port on the server, the
//! recorded callees in the vector harness.

use rsf_ai::math::{distance, V3};

use crate::nav::Speed;

/// `BaseNavigator.NavigationType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavType {
    #[default]
    None,
    NavMesh,
    AStar,
    Custom,
    Base,
}

impl NavType {
    pub fn from_i32(x: i32) -> Self {
        [Self::None, Self::NavMesh, Self::AStar, Self::Custom, Self::Base].get(x as usize).copied().unwrap_or_default()
    }
}

/// The `AI.*` / `AiManager.nav_disable` convars SetDestination reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavConvars {
    pub move_: bool,
    pub navthink: bool,
    pub use_unity_navmesh: bool,
    pub nav_disable: bool,
    pub sample_navmesh: bool,
    pub use_calculate_path: bool,
    pub set_destination_fallback: bool,
}

impl Default for NavConvars {
    fn default() -> Self {
        Self {
            move_: true,
            navthink: true,
            use_unity_navmesh: false,
            nav_disable: false,
            sample_navmesh: true,
            use_calculate_path: true,
            set_destination_fallback: true,
        }
    }
}

/// `RustNavMeshAgent` and the engine around it, as the navigator uses them.
pub trait AgentHost {
    fn time(&self) -> f32;
    /// `transform.position` of the navigator (= the entity's).
    fn position(&mut self) -> V3;
    fn set_position(&mut self, p: V3);
    fn is_on_navmesh(&mut self) -> bool;
    fn agent_enabled(&mut self) -> bool;
    /// `Agent.enabled = flag` (its OnEnable / OnDisable run).
    fn set_agent_enabled(&mut self, flag: bool);
    fn set_agent_stopped(&mut self, flag: bool);
    fn try_enable_internal_unity_agent(&mut self);
    fn is_active_and_enabled(&mut self) -> bool;
    /// `Agent.SamplePosition(pos, out hit, maxDistance)`: the hit position.
    fn sample_position(&mut self, pos: V3, max_distance: f32) -> Option<V3>;
    fn warp(&mut self, pos: V3);
    /// `RustNavMeshHelpers.CalculatePath(from, to, filter, path, npcDoors)`: None = false, else
    /// the path's status (0 = complete), the path kept for [`AgentHost::set_path`].
    fn calculate_path(&mut self, from: V3, to: V3, npc_doors: bool) -> Option<i32>;
    fn set_path(&mut self) -> bool;
    fn agent_set_destination(&mut self, pos: V3) -> bool;
    fn npc_doors_will_open(&mut self) -> bool;
    fn set_avoidance_priority(&mut self, p: i32);
    /// `Random.Range(0, 21)`.
    fn range_int(&mut self, min: i32, max: i32) -> i32;
    fn is_swimming(&mut self) -> bool {
        false
    }
    /// A probe's view of the navigator's own nested calls (SetDestination's float overload,
    /// `SetNavMeshEnabled`, `PlaceOnNavMesh`): entered with vanilla's argument names.
    fn begin(&mut self, _f: &'static str, _args: &[(&'static str, Arg)]) {}
    fn end(&mut self, _ret: Option<bool>) {}
}

/// A traced call argument.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arg {
    B(bool),
    F(f32),
    V(V3),
}

/// The instance fields SetDestination / Stop read and write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Navigator {
    pub last_set_destination_time: f32,
    pub paused: bool,
    pub current_speed_fraction: f32,
    pub destination: V3,
    pub current: NavType,
    pub last_used: NavType,
    pub stuck_timer: f32,
    pub stuck_check_position: V3,
    pub stuck_off_navmesh: bool,
    pub can_use_navmesh: bool,
    pub can_use_base_nav: bool,
    pub stopping_distance: f32,
    /// Fast, Normal, Slow, Slowest.
    pub speed_fractions: [f32; 4],
    pub speed_based_avoidance_priority: bool,
    pub cv: NavConvars,
}

impl Navigator {
    /// port: BaseNavigator.GetSpeedFraction
    pub fn speed_fraction(&self, s: Speed) -> f32 {
        let [fast, normal, slow, slowest] = self.speed_fractions;
        match s {
            Speed::Fast => fast,
            Speed::Normal => normal,
            Speed::Slow => slow,
            Speed::Slowest => slowest,
        }
    }

    /// port: BaseNavigator.UpdateIntervalElapsed
    pub fn update_interval_elapsed(&self, interval: f32, time: f32) -> bool {
        interval <= 0.0 || time - self.last_set_destination_time >= interval
    }

    /// port: BaseNavigator.SetDestination
    /// The `NavigationSpeed` overload: the float one at `GetSpeedFraction(speed)`.
    pub fn set_destination_speed(&mut self, h: &mut dyn AgentHost, pos: V3, speed: Speed, interval: f32, sample: f32) -> bool {
        let fraction = self.speed_fraction(speed);
        let args = [("pos", Arg::V(pos)), ("speedFraction", Arg::F(fraction)), ("updateInterval", Arg::F(interval)), ("navmeshSampleDistance", Arg::F(sample))];
        h.begin("BaseNavigator.SetDestination", &args);
        let r = self.set_destination(h, pos, fraction, interval, sample);
        h.end(Some(r));
        r
    }

    /// The float overload. Gotcha: only the NavMesh branch; base nav (pets, `DetermineNavigationType`
    /// raycasts) and A* graphs (cargo scientists) are not ported and answer false.
    pub fn set_destination(&mut self, h: &mut dyn AgentHost, mut pos: V3, fraction: f32, interval: f32, sample: f32) -> bool {
        let cv = self.cv;
        if !cv.move_ || !cv.navthink || (!cv.use_unity_navmesh && self.can_use_navmesh && !h.is_on_navmesh()) {
            return false;
        }
        if interval > 0.0 && !self.update_interval_elapsed(interval, h.time()) {
            return true;
        }
        self.last_set_destination_time = h.time();
        self.paused = false;
        self.current_speed_fraction = fraction;
        if distance(pos, h.position()) <= self.stopping_distance {
            return true;
        }
        if (self.can_use_base_nav && self.can_use_navmesh) || !self.can_use_navmesh || cv.nav_disable {
            return false;
        }
        if sample > 0.0 && cv.sample_navmesh {
            let Some(p) = self.sample_destination(h, pos, sample.min(1.0)) else { return false };
            pos = p;
        }
        self.set_current_type(h, NavType::NavMesh);
        if !h.is_on_navmesh() || !h.is_active_and_enabled() {
            return false;
        }
        self.destination = pos;
        let ok = if cv.use_calculate_path {
            let from = h.position();
            let doors = h.npc_doors_will_open();
            match h.calculate_path(from, pos, doors) {
                Some(0) => {
                    h.set_path();
                    true
                }
                Some(_) => return false,
                None if cv.set_destination_fallback => h.agent_set_destination(pos),
                None => false,
            }
        } else {
            h.agent_set_destination(pos)
        };
        if ok && self.speed_based_avoidance_priority {
            let p = h.range_int(0, 21) + (fraction * 80.0).floor() as i32;
            h.set_avoidance_priority(p);
        }
        ok
    }

    /// port: BaseNavigator.SampleDestination
    fn sample_destination(&self, h: &mut dyn AgentHost, pos: V3, snap: f32) -> Option<V3> {
        if let Some(p) = h.sample_position(pos, snap) {
            return Some(p);
        }
        if snap >= 2.0 {
            return None;
        }
        let p = h.sample_position(pos, 2.0)?;
        let d2 = ((p[0] - pos[0]).powi(2) + (p[2] - pos[2]).powi(2)).sqrt();
        (d2 <= snap).then_some(p)
    }

    /// port: BaseNavigator.SetCurrentNavigationType
    pub fn set_current_type(&mut self, h: &mut dyn AgentHost, t: NavType) {
        if self.current == NavType::None {
            self.stuck_check_position = h.position();
            self.stuck_timer = 0.0;
        }
        self.current = t;
        if t != NavType::None {
            self.last_used = t;
        }
        match t {
            NavType::None => self.stuck_timer = 0.0,
            NavType::NavMesh => self.set_navmesh_enabled(h, true),
            _ => {}
        }
    }

    pub fn set_navmesh_enabled(&mut self, h: &mut dyn AgentHost, flag: bool) {
        h.begin("BaseNavigator.SetNavMeshEnabled", &[("flag", Arg::B(flag))]);
        self.navmesh_enabled(h, flag);
        h.end(None);
    }

    /// port: BaseNavigator.SetNavMeshEnabled
    fn navmesh_enabled(&mut self, h: &mut dyn AgentHost, flag: bool) {
        if flag {
            h.try_enable_internal_unity_agent();
        }
        let enabled = h.agent_enabled();
        if enabled == flag {
            return;
        }
        if self.cv.nav_disable {
            h.set_agent_enabled(false);
            return;
        }
        if enabled && h.is_on_navmesh() {
            h.set_agent_stopped(!flag);
        }
        h.set_agent_enabled(flag);
        if flag && self.can_use_navmesh {
            self.place_on_navmesh(h, 0.0);
        }
    }

    pub fn place_on_navmesh(&mut self, h: &mut dyn AgentHost, y_offset: f32) -> bool {
        h.begin("BaseNavigator.PlaceOnNavMesh", &[("yOffset", Arg::F(y_offset))]);
        let r = self.placed_on_navmesh(h, y_offset);
        h.end(Some(r));
        r
    }

    /// port: BaseNavigator.PlaceOnNavMesh
    fn placed_on_navmesh(&mut self, h: &mut dyn AgentHost, y_offset: f32) -> bool {
        if h.is_on_navmesh() {
            return true;
        }
        let range = if h.is_swimming() { 30.0 } else { 6.0 };
        let at = h.position();
        let ok = match h.sample_position([at[0], at[1] + y_offset, at[2]], range) {
            Some(p) => self.warp(h, p),
            None => false,
        };
        if !ok {
            self.stuck_off_navmesh = true;
        }
        ok
    }

    /// port: BaseNavigator.Warp
    fn warp(&mut self, h: &mut dyn AgentHost, p: V3) -> bool {
        h.warp(p);
        h.set_agent_enabled(true);
        h.set_position(p);
        self.stuck_off_navmesh = !h.is_on_navmesh();
        !self.stuck_off_navmesh
    }

    /// port: BaseNavigator.Stop
    /// AStar / Custom stops clear state these navigators never hold.
    pub fn stop(&mut self, h: &mut dyn AgentHost) {
        if self.current == NavType::NavMesh {
            self.set_navmesh_enabled(h, false);
        }
        self.set_current_type(h, NavType::None);
        self.paused = false;
    }

    /// port: BaseNavigator.get_Moving
    pub fn moving(&self) -> bool {
        self.current != NavType::None
    }
}
