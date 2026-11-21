//! The save flight: BeginSave → the save thread → CompleteSaveOnMainThread, joins and Dispose.

use super::{Managed, MeshEnv, SaveRequest, TEMP_SAVE_SUFFIX};
use crate::build::params::Payload;
use crate::build::stats::ticks_to_ms;
use crate::navigation;
use crate::save;
use crate::save_stats::{self, SaveStats, SaveThreadResult};

impl Managed {
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.EnsureNoSaveInFlight
    pub fn ensure_no_save_in_flight(&mut self, caller: &str, env: &mut impl MeshEnv) {
        if self.is_save_in_flight {
            navigation::log_error(
                env,
                &format!("{caller} wrote the navmesh while a save was in flight. That path has to park or defer instead, joining the save."),
            );
            self.join_save(env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.JoinSaveForSynchronousMutation
    pub fn join_save_for_synchronous_mutation(&mut self, caller: &str, env: &mut impl MeshEnv) {
        if self.is_save_in_flight {
            navigation::log_warning(env, &format!("{caller} needs the navmesh now, waiting for the save in flight to finish"));
            self.join_save(env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.JoinSaveOnMainThread
    pub fn join_save(&mut self, env: &mut impl MeshEnv) {
        if !self.is_save_in_flight {
            return;
        }
        let r = env.save_join();
        self.complete_save(&r, env);
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.JoinSaveAndLandParkedTilesOnMainThread
    pub fn join_save_and_land_parked_tiles(&mut self, env: &mut impl MeshEnv) {
        self.join_save(env);
        if env.has_tile_builder() {
            env.land_parked_results();
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.PollSaveOnMainThread
    pub fn poll_save(&mut self, env: &mut impl MeshEnv) {
        if !self.is_save_in_flight {
            self.start_follow_up_if_due(env);
        } else {
            self.reap_finished_save(env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.ReapFinishedSaveOnMainThread
    pub fn reap_finished_save(&mut self, env: &mut impl MeshEnv) {
        if self.is_save_in_flight
            && let Some(r) = env.save_try_reap()
        {
            self.complete_save(&r, env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.StartFollowUpIfDue
    pub fn start_follow_up_if_due(&mut self, env: &mut impl MeshEnv) {
        if self.follow_up_path.is_some() && (!env.has_tile_builder() || !env.save_gate_in_progress()) && !env.has_save_deferred_doors() {
            let path = self.follow_up_path.take().unwrap_or_default();
            self.begin_save(&path, env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.Save
    pub fn save(&mut self, path: &str, env: &mut impl MeshEnv) -> bool {
        self.join_save_and_land_parked_tiles(env);
        if !self.begin_save(path, env) {
            return false;
        }
        self.join_save(env);
        self.last_save_stats.succeeded
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.FlushSavesOnMainThread
    pub fn flush_saves(&mut self, env: &mut impl MeshEnv) {
        self.join_save_and_land_parked_tiles(env);
        if let Some(path) = self.follow_up_path.take() {
            self.save(&path, env);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.BeginSave
    pub fn begin_save(&mut self, path: &str, env: &mut impl MeshEnv) -> bool {
        if !env.ensure_new_navmesh() {
            return false;
        }
        if self.is_save_in_flight {
            if let Some(f) = self.follow_up_path.as_deref()
                && f != path
            {
                navigation::log_warning(
                    env,
                    &format!("A navmesh save to {f} was queued behind the one in flight and is replaced by one to {path}, only the latter will run"),
                );
            }
            self.follow_up_path = Some(path.to_owned());
            return false;
        }
        let t0 = env.timestamp();
        if !self.has_handle {
            navigation::log(env, "Navmesh not built, nothing to save.");
            return false;
        }
        env.flush_save_deferred_doors();
        let pending = env.pending_tiles();
        let cv = env.convars();
        let delta_path = self.window.should_append_delta(path, &cv.delta).then(|| path.to_owned());
        let payload = save::build_save_payload(&self.payload_now(), &pending);
        let dirty_coords = delta_path.as_ref().and_then(|_| self.window.build_dirty_coords());
        let (dirty_tiles, data_version_delta) = self.consume_save_window();
        let threads = resolve_save_thread_count(env);
        let req = SaveRequest {
            path: path.to_owned(),
            temp_path: format!("{path}{TEMP_SAVE_SUFFIX}"),
            payload,
            flags: resolve_save_flags(cv.compression),
            threads,
            debug_delay_ms: 0,
            dirty_coords,
            delta_path,
            delta_existing_bytes: self.window.delta_base_bytes + self.window.delta_appended_bytes,
        };
        let started = env.save_try_begin(req);
        let stats = SaveStats {
            main_ms: ticks_to_ms(env.timestamp() - t0, env.frequency()),
            pending_tiles: pending.len() as i32,
            dirty_tiles,
            data_version_delta,
            delta_budget: cv.delta.save_delta_budget,
            ..SaveStats::default()
        };
        if !started {
            self.window.delta_base_path = None;
            self.last_save_stats = SaveStats {
                valid: true,
                failure: Some("the save thread could not be started".into()),
                delta_appended_bytes: self.window.delta_appended_bytes,
                delta_base_bytes: self.window.delta_base_bytes,
                ..stats
            };
            navigation::log_error(
                env,
                &format!("Could not start the navmesh save thread for {path}, this save is skipped and the next one rewrites the whole file"),
            );
            return false;
        }
        self.is_save_in_flight = true;
        if self.follow_up_path.as_deref() == Some(path) {
            self.follow_up_path = None;
        }
        self.in_flight_path = Some(path.to_owned());
        self.in_flight_stats = stats;
        true
    }

    fn payload_now(&self) -> Payload {
        Payload { tile_num: self.tile_num, ..self.payload }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CompleteSaveOnMainThread
    pub fn complete_save(&mut self, result: &SaveThreadResult, env: &mut impl MeshEnv) {
        self.is_save_in_flight = false;
        let f = &self.in_flight_stats;
        let mut stats = SaveStats {
            valid: true,
            main_ms: f.main_ms,
            pending_tiles: f.pending_tiles,
            dirty_tiles: f.dirty_tiles,
            data_version_delta: f.data_version_delta,
            delta_budget: f.delta_budget,
            ..result.stats.clone()
        };
        let path = self.in_flight_path.clone().unwrap_or_default();
        if let Some(w) = &result.warning {
            navigation::log_warning(env, &format!("Navmesh save to {path}: {w}"));
        }
        let w = &mut self.window;
        if !stats.succeeded {
            w.delta_base_path = None;
        } else if stats.wrote_delta {
            w.delta_appended_bytes = stats.bytes - w.delta_base_bytes;
        } else {
            w.delta_base_path = self.in_flight_path.clone();
            w.delta_base_bytes = stats.bytes;
            w.delta_appended_bytes = 0;
        }
        stats.delta_appended_bytes = w.delta_appended_bytes;
        stats.delta_base_bytes = w.delta_base_bytes;
        self.last_save_stats = stats;
        if self.last_save_stats.succeeded {
            save_stats::log_save_completed(&self.last_save_stats, env.convars().warn_ms, env);
        } else {
            let failure = self.last_save_stats.failure.clone().unwrap_or_default();
            navigation::log_error(env, &format!("Failed to save navmesh to {path}: {failure}"));
        }
        self.in_flight_path = None;
        if env.has_tile_builder() {
            env.on_save_gate_lifted();
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.Dispose
    pub fn dispose(&mut self, env: &mut impl MeshEnv) {
        navigation::log(env, "Disposing navmesh...");
        self.follow_up_path = None;
        self.join_save(env);
        env.cancel_pending_tiles();
        if self.has_handle {
            env.destroy_navmesh();
            self.has_handle = false;
        }
        self.tiles = None;
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.ResolveSaveFlags
pub fn resolve_save_flags(compression: bool) -> i32 {
    2 | i32::from(compression)
}

fn resolve_save_thread_count(env: &mut impl MeshEnv) -> i32 {
    let mut logged = env.logged_save_processor_counts();
    let n = save::resolve_save_thread_count(env.convars().threads, env.processor_counts(), &mut logged, env);
    env.set_logged_save_processor_counts(logged);
    n
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.DeleteStaleTempFile
/// The note when the stale temp file couldn't be removed.
pub fn delete_stale_temp_file(temp_path: &str) -> Option<String> {
    let p = std::path::Path::new(temp_path);
    if !p.exists() {
        return None;
    }
    // TODO(exact): .NET's exception type name and message (IOException etc.), not io::ErrorKind's.
    std::fs::remove_file(p)
        .err()
        .map(|e| format!("Could not remove the stale navmesh temp file {temp_path} ({:?}: {e}).", e.kind()))
}
