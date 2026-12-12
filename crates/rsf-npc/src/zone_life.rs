//! `AIInformationZone`'s lifecycle side: the `movePoints` / `coverPoints` lists behind the
//! pickers' arrays, enable/init, distance-cache dirtiness, sleepables and the static `zones`
//! registry.

use rsf_ai::math::{add, V3};

use crate::zone::{CoverPoint, MovePoint, Zone, ZoneHost};
use crate::zone_grid::Grid;

/// `OnEnable`'s `SetMovePointsY` layer mask.
const TERRAIN_Y_MASK: i32 = 8454144;

/// The zone's transform hierarchy and physics, beyond the pickers' [`ZoneHost`].
pub trait ZoneLifeHost: ZoneHost {
    /// `Physics.Raycast(origin, dir, out hit, maxDistance, mask)`: `hit.point`.
    fn raycast(&mut self, origin: V3, dir: V3, max_distance: f32, mask: i32) -> Option<V3>;
    /// `transform.position = pos` of an AIPoint.
    fn set_point_position(&mut self, point: u64, pos: V3);
    /// `transform.localPosition = (local.x, y, local.z)` of an AIPoint; its new world position.
    fn set_point_local_y(&mut self, point: u64, y: f32) -> V3;
    /// `areaBox = new OBB(transform.position, transform.lossyScale, transform.rotation, bounds)`.
    fn update_area_box(&mut self, zone: u64);
    /// `GetComponentsInChildren<AICoverPoint>()` (active only), hierarchy order.
    fn child_cover_points(&mut self, zone: u64) -> Vec<CoverPoint>;
    /// `GetComponentsInChildren<AIMovePoint>(includeInactive: true)`.
    fn child_move_points(&mut self, zone: u64) -> Vec<MovePoint>;
    /// `GetComponentsInChildren<NavMeshLink>(includeInactive: true)`.
    fn child_nav_mesh_links(&mut self, zone: u64) -> Vec<u64>;
    /// `GetComponentsInChildren<AIMovePointPath>()` (active only).
    fn child_move_point_paths(&mut self, zone: u64) -> Vec<u64>;
    /// `GetComponent<AIInformationGrid>()` and, when present, its `Init()` ([`Grid::init`],
    /// indices into `picker`'s arrays).
    fn init_grid(&mut self, zone: u64, picker: &Zone) -> Option<Grid>;
}

/// An `AIMovePoint` in `movePoints`, with its `distances` / `distancesToCover` caches.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedMovePoint {
    pub point: MovePoint,
    pub distances: Vec<(u64, f32)>,
    pub distances_to_cover: Vec<(u64, f32)>,
}

impl ListedMovePoint {
    pub fn new(point: MovePoint) -> Self {
        Self { point, distances: Vec::new(), distances_to_cover: Vec::new() }
    }
}

/// One zone. `picker` holds `movePointArray` / `coverPointArray` (snapshots of the lists taken
/// by [`InfoZone::refresh_point_arrays`]) and the grid.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoZone {
    pub id: u64,
    pub picker: Zone,
    pub move_points: Vec<ListedMovePoint>,
    pub cover_points: Vec<CoverPoint>,
    pub nav_mesh_links: Vec<u64>,
    pub paths: Vec<u64>,
    pub set_move_point_terrain_y_on_enable: bool,
    pub initd: bool,
    pub sleepables: Vec<u64>,
    pub is_dirty: bool,
    pub process_index: i32,
    pub half_paths: i32,
    pub path_successes: i32,
    pub path_fails: i32,
}

impl InfoZone {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            picker: Zone::default(),
            move_points: Vec::new(),
            cover_points: Vec::new(),
            nav_mesh_links: Vec::new(),
            paths: Vec::new(),
            set_move_point_terrain_y_on_enable: false,
            initd: false,
            sleepables: Vec::new(),
            is_dirty: true,
            process_index: 0,
            half_paths: 0,
            path_successes: 0,
            path_fails: 0,
        }
    }

    /// port: AIInformationZone.OnEnable
    pub fn on_enable(&mut self, reg: &mut Registry, h: &mut dyn ZoneLifeHost) {
        self.init(reg, h);
        if self.set_move_point_terrain_y_on_enable {
            self.set_move_points_y(h, TERRAIN_Y_MASK, 4.0, 8.0, 0.0);
        }
    }

    /// port: AIInformationZone.Init
    pub fn init(&mut self, reg: &mut Registry, h: &mut dyn ZoneLifeHost) {
        h.update_area_box(self.id);
        if !reg.zones.contains(&self.id) {
            reg.zones.push(self.id);
        }
        if !self.initd {
            self.initd = true;
            self.add_initial_points(h);
            self.picker.grid = h.init_grid(self.id, &self.picker);
        }
    }

    /// port: AIInformationZone.AddInitialPoints
    pub fn add_initial_points(&mut self, h: &mut dyn ZoneLifeHost) {
        for c in h.child_cover_points(self.id) {
            self.add_cover_point(c);
        }
        for m in h.child_move_points(self.id) {
            self.add_move_point(m);
        }
        self.refresh_point_arrays();
        let links = h.child_nav_mesh_links(self.id);
        self.nav_mesh_links.extend(links);
        let paths = h.child_move_point_paths(self.id);
        self.paths.extend(paths);
    }

    /// port: AIInformationZone.AddCoverPoint
    pub fn add_cover_point(&mut self, point: CoverPoint) {
        if !self.cover_points.iter().any(|c| c.id == point.id) {
            self.cover_points.push(point);
            self.mark_dirty(false);
        }
    }

    /// port: AIInformationZone.AddMovePoint
    pub fn add_move_point(&mut self, point: MovePoint) {
        if !self.move_points.iter().any(|m| m.point.id == point.id) {
            self.move_points.push(ListedMovePoint::new(point));
            self.mark_dirty(false);
        }
    }

    /// port: AIInformationZone.MarkDirty
    pub fn mark_dirty(&mut self, complete_refresh: bool) {
        self.is_dirty = true;
        self.process_index = 0;
        self.half_paths = 0;
        self.path_successes = 0;
        self.path_fails = 0;
        if !complete_refresh {
            return;
        }
        for m in &mut self.move_points {
            m.distances.clear();
            m.distances_to_cover.clear();
        }
    }

    /// port: AIInformationZone.ProcessDistancesAttempt
    /// Vanilla stubs it out: `ProcessDistances` never runs, the caches stay empty.
    pub fn process_distances_attempt(&mut self) -> bool {
        true
    }

    /// port: AIInformationZone.RefreshPointArrays
    pub fn refresh_point_arrays(&mut self) {
        self.picker.moves = self.move_points.iter().map(|m| m.point).collect();
        self.picker.covers = self.cover_points.clone();
    }

    /// port: AIInformationZone.SetMovePointsY
    /// Gotcha: the arrays share the list's AIMovePoint objects, so a moved point moves in
    /// `picker.moves` too.
    pub fn set_move_points_y(&mut self, h: &mut dyn ZoneLifeHost, layer_mask: i32, y_start_offset: f32, y_distance: f32, local_y_default: f32) {
        for m in &mut self.move_points {
            let id = m.point.id;
            let Some(pos) = h.position(id) else { continue };
            let new = match h.raycast(add(pos, [0.0, y_start_offset, 0.0]), [0.0, -1.0, 0.0], y_distance, layer_mask) {
                Some(hit) => {
                    let p: V3 = add(hit, [0.0, 0.1, 0.0]);
                    h.set_point_position(id, p);
                    p
                }
                None => h.set_point_local_y(id, local_y_default),
            };
            m.point.pos = new;
            for a in self.picker.moves.iter_mut().filter(|a| a.id == id) {
                a.pos = new;
            }
        }
    }

    /// port: AIInformationZone.UnregisterSleepableEntity
    pub fn unregister_sleepable_entity(&mut self, sleepable: Option<u64>) {
        if let Some(s) = sleepable
            && let Some(i) = self.sleepables.iter().position(|&x| x == s)
        {
            self.sleepables.remove(i);
        }
    }
}

/// `AIInformationZone`'s statics: `zones` (ids into the caller's [`InfoZone`]s) and the
/// rebuild bookkeeping.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registry {
    pub zones: Vec<u64>,
    pub last_frame_any_dirty: bool,
    pub rebuild_start_time: f32,
    pub build_time_test: f32,
}

impl Registry {
    /// port: AIInformationZone.OnDisable
    pub fn on_disable(&mut self, zone: u64) {
        if let Some(i) = self.zones.iter().position(|&z| z == zone) {
            self.zones.remove(i);
        }
    }

    /// port: AIInformationZone.BudgetedTick
    /// `ai_move` = `ConVar.AI.move`, `developer` = `Global.developer`; the Debug.Logs are dropped.
    pub fn budgeted_tick(&mut self, all: &mut [InfoZone], ai_move: bool, realtime: f32, developer: i32) {
        if !ai_move || realtime < self.build_time_test {
            return;
        }
        let mut flag = false;
        for &id in &self.zones {
            let Some(zone) = all.iter_mut().find(|z| z.id == id) else { continue };
            if zone.is_dirty {
                flag = true;
                zone.is_dirty = !zone.process_distances_attempt();
                break;
            }
        }
        if developer > 0 && flag && !self.last_frame_any_dirty {
            self.rebuild_start_time = realtime;
        }
        self.last_frame_any_dirty = flag;
    }
}
