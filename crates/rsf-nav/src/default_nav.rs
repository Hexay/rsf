//! `RustNavigation`'s instance: the default navmesh, the independent-navmesh set, its main-thread
//! tick, save/load entry points and the navmesh draw viewers. The navmesh's own natives and the
//! tile builder are [`NavEnv`]'s.

use crate::build::params::{Bounds, Grid, Payload};
use crate::dict::Dict;
use crate::independant::ensure_new_navmesh;
use crate::managed::{Managed, MeshEnv};
use crate::navigation;

/// What `RustNavigation` calls past the default navmesh's [`MeshEnv`].
pub trait NavEnv: MeshEnv {
    /// `AI.useUnityNavmesh`, `AI.logIssues`, `AI.checkTileValid`, `AiManager.nav_disable && AI.move`'s wait.
    fn use_unity_navmesh(&self) -> bool;
    fn log_issues(&self) -> bool;
    fn check_tile_valid(&self) -> bool;
    fn nav_enabled(&self) -> bool;
    /// `UnityEngine.Debug.Log` (unfiltered, unlike `DebugEx.Log`).
    fn unity_log(&self, message: &str);
    /// `tileBuilder.TickOnMainThread()` (with a builder).
    fn tick_tile_builder(&mut self);
    /// `tileBuilder ??= new BackgroundTileBuilder()`.
    fn ensure_tile_builder(&mut self);
    /// `BakeStats.Reset`.
    fn reset_bake_stats(&mut self);
    /// `new RustNavmesh(tileBuilder, …, cullTilesFarFromShore: true)`; `None` if not valid.
    fn build_default_navmesh(&mut self, synchronous: bool) -> Option<Managed>;
    /// `File.Exists`, and `RustNavmesh.Load(path, tileBuilder, synchronous, cullTilesFarFromShore: true)`.
    fn file_exists(&self, path: &str) -> bool;
    fn load_navmesh(&mut self, path: &str, synchronous: bool) -> Option<Managed>;
    /// `ResetDoorPolyFlagsToOpen` on the newly loaded navmesh.
    fn reset_door_poly_flags_to_open(&mut self);
    /// `RustNavDoorGates.ForgetPolyRefs` / `ReassertAll`.
    fn forget_door_poly_refs(&mut self);
    fn reassert_all_doors(&mut self);
    /// `RustNavMeshAgent.RebindAgentsAfterNavmeshSwap`.
    fn rebind_agents_after_navmesh_swap(&mut self);
    /// `ValidateNavmeshes`.
    fn validate_navmeshes(&mut self);
    /// A draw viewer's `transform.position` (`None` = Unity-null), `RustNav.drawRadius`,
    /// `BasePlayer.MarkNavmeshTileDirty` / `ResetNavmeshDrawState`.
    fn viewer_position(&self, player: u64) -> Option<[f32; 3]>;
    fn draw_radius(&self) -> f32;
    fn mark_navmesh_tile_dirty(&mut self, player: u64, tx: i32, ty: i32);
    fn reset_navmesh_draw_state(&mut self, player: u64);
}

/// The `RustNavigation` instance and its statics.
#[derive(Debug, Default)]
pub struct Navigation {
    /// `_defaultNavmesh`.
    pub default: Option<Managed>,
    /// `_navmeshes` (independent navmeshes by host id).
    pub navmeshes: Dict<u64, ()>,
    /// port: Rust.Ai.Gen2.Nav.RustNavigation.HasTunnelRegions
    pub has_tunnel_regions: bool,
    /// The static `drawViewers` (player ids).
    pub draw_viewers: Dict<u64, ()>,
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.IsSaveOrLoadMessage
pub fn is_save_or_load_message(message: Option<&str>) -> bool {
    message.is_some_and(|m| m.starts_with("SaveNavMesh") || m.starts_with("AppendNavMeshDelta") || m.starts_with("LoadNavMesh"))
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.LogMessage
/// The native log callback.
pub fn log_message(message: Option<&str>, env: &impl NavEnv) {
    if (env.log_issues() || is_save_or_load_message(message)) && ensure_new_navmesh(env, env.use_unity_navmesh()) {
        env.unity_log(&format!("[RustNav] DLL Log: {}", message.unwrap_or("")));
    }
}

impl Navigation {
    /// port: Rust.Ai.Gen2.Nav.RustNavigation.get_DefaultNavmesh
    pub fn default_navmesh(&mut self, env: &impl NavEnv) -> Option<&mut Managed> {
        if !ensure_new_navmesh(env, env.use_unity_navmesh()) {
            return None;
        }
        self.default.as_mut()
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.set_DefaultNavmesh
    pub fn set_default_navmesh(&mut self, value: Option<Managed>, env: &mut impl NavEnv) {
        if !ensure_new_navmesh(env, env.use_unity_navmesh()) {
            return;
        }
        self.default = value;
        if let Some(d) = self.default.as_mut() {
            d.emit_tile_change_events = true;
            d.debug_name = "default".into();
        }
        self.on_default_navmesh_instance_changed(env);
        env.forget_door_poly_refs();
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.Navmeshes
    pub fn navmeshes(&self, env: &impl NavEnv) -> Option<&Dict<u64, ()>> {
        ensure_new_navmesh(env, env.use_unity_navmesh()).then_some(&self.navmeshes)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.RemoveNavmesh
    pub fn remove_navmesh(&mut self, id: u64, env: &impl NavEnv) {
        if ensure_new_navmesh(env, env.use_unity_navmesh()) {
            self.navmeshes.remove(&id);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.get_IsNavmeshSaveInFlight
    pub fn is_navmesh_save_in_flight(&mut self, env: &impl NavEnv) -> bool {
        self.default_navmesh(env).is_some_and(|d| d.is_save_in_flight)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.Tick
    pub fn tick(&mut self, env: &mut impl NavEnv) {
        if env.use_unity_navmesh() {
            return;
        }
        if let Some(d) = self.default_navmesh(env) {
            d.poll_save(env);
        }
        if env.has_tile_builder() {
            env.tick_tile_builder();
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.IsDefaultNavmeshBuilt
    pub fn is_default_navmesh_built(&mut self, env: &impl NavEnv) -> bool {
        if !ensure_new_navmesh(env, env.use_unity_navmesh()) {
            return false;
        }
        self.default_navmesh(env).is_some_and(|d| d.has_handle && d.num_built_tiles == d.total_tiles())
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.CanSave
    pub fn can_save(&mut self, env: &impl NavEnv) -> bool {
        ensure_new_navmesh(env, env.use_unity_navmesh()) && self.default_navmesh(env).is_some()
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.Save
    pub fn save(&mut self, path: &str, env: &mut impl NavEnv) -> bool {
        if !self.can_save(env) {
            return false;
        }
        navigation::log(env, &format!("Saving navmesh to path: {path}..."));
        self.default.as_mut().is_some_and(|d| d.save(path, env))
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.BeginSave
    pub fn begin_save(&mut self, path: &str, env: &mut impl NavEnv) -> bool {
        if !self.can_save(env) {
            return false;
        }
        let Some(d) = self.default_navmesh(env) else { return false };
        if d.begin_save(path, env) {
            navigation::log(env, &format!("Saving navmesh to path: {path}..."));
            return true;
        }
        if self.default_navmesh(env).is_some_and(|d| d.is_save_in_flight) {
            navigation::log(env, "A navmesh save is still in flight, this cycle's write is queued behind it");
        }
        false
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.JoinSave
    pub fn join_save(&mut self, env: &mut impl NavEnv) {
        if !env.use_unity_navmesh()
            && let Some(d) = self.default_navmesh(env)
        {
            d.join_save(env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.JoinSaveAndLandParkedTiles
    pub fn join_save_and_land_parked_tiles(&mut self, env: &mut impl NavEnv) {
        if !env.use_unity_navmesh()
            && let Some(d) = self.default_navmesh(env)
        {
            d.join_save_and_land_parked_tiles(env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.FlushSaves
    pub fn flush_saves(&mut self, env: &mut impl NavEnv) {
        if !env.use_unity_navmesh()
            && let Some(d) = self.default_navmesh(env)
        {
            d.flush_saves(env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.BootstrapBuildNavMesh
    /// The coroutine after its `WaitUntil` (the caller resumes it once `nav_enabled`); false = still waiting.
    pub fn bootstrap_build_navmesh(&mut self, env: &mut impl NavEnv) -> bool {
        if env.use_unity_navmesh() {
            return true;
        }
        if !env.nav_enabled() {
            return false;
        }
        if self.default_navmesh(env).is_none() {
            self.rebuild_default_navmesh(false, env);
        }
        true
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.RebuildDefaultNavmesh
    pub fn rebuild_default_navmesh(&mut self, synchronous: bool, env: &mut impl NavEnv) {
        if !ensure_new_navmesh(env, env.use_unity_navmesh()) {
            return;
        }
        env.ensure_tile_builder();
        env.reset_bake_stats();
        let Some(m) = env.build_default_navmesh(synchronous) else {
            navigation::log_error(env, "Failed to build default navmesh");
            return;
        };
        if let Some(d) = self.default_navmesh(env) {
            d.dispose(env);
        }
        self.set_default_navmesh(Some(m), env);
        env.reassert_all_doors();
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.Load
    pub fn load(&mut self, path: &str, synchronous: bool, env: &mut impl NavEnv) -> bool {
        if !ensure_new_navmesh(env, env.use_unity_navmesh()) {
            return false;
        }
        navigation::log(env, &format!("Loading navmesh from path: {path} (synchronous: {})...", if synchronous { "True" } else { "False" }));
        self.join_save(env);
        if !env.file_exists(path) {
            navigation::log_warning(env, &format!("Navmesh file not found at path: {path}"));
            return false;
        }
        env.ensure_tile_builder();
        let Some(m) = env.load_navmesh(path, synchronous) else { return false };
        if let Some(d) = self.default_navmesh(env) {
            d.dispose(env);
        }
        self.set_default_navmesh(Some(m), env);
        env.reset_door_poly_flags_to_open();
        env.reassert_all_doors();
        env.rebind_agents_after_navmesh_swap();
        if env.check_tile_valid() {
            env.validate_navmeshes();
        }
        true
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.RemoveDrawViewer
    pub fn remove_draw_viewer(&mut self, player: Option<u64>) {
        if let Some(p) = player {
            self.draw_viewers.remove(&p);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.NotifyDefaultNavmeshTileChanged
    /// `instance` = `RustNavigation.Instance != null`.
    pub fn notify_default_navmesh_tile_changed(&self, instance: bool, tx: i32, ty: i32, env: &mut impl NavEnv) {
        if self.draw_viewers.is_empty() || !instance {
            return;
        }
        let Some(d) = self.default.as_ref().filter(|d| d.has_handle) else { return };
        let tile = Grid::new(Payload { tile_num: d.tile_num, ..d.payload }).tile_bounds(tx, ty);
        let viewers: Vec<u64> = self.draw_viewers.iter().map(|(k, _)| *k).collect();
        for p in viewers {
            if let Some(pos) = env.viewer_position(p)
                && viewer_covers_tile(pos, env.draw_radius(), &tile)
            {
                env.mark_navmesh_tile_dirty(p, tx, ty);
            }
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.OnDefaultNavmeshInstanceChanged
    pub fn on_default_navmesh_instance_changed(&self, env: &mut impl NavEnv) {
        let viewers: Vec<u64> = self.draw_viewers.iter().map(|(k, _)| *k).collect();
        for p in viewers {
            if env.viewer_position(p).is_some() {
                env.reset_navmesh_draw_state(p);
            }
        }
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.ViewerCoversTile
pub fn viewer_covers_tile(viewer: [f32; 3], draw_radius: f32, tile: &Bounds) -> bool {
    Bounds::new(viewer, [draw_radius * 2.0, tile.size()[1], draw_radius * 2.0]).intersects(tile)
}
