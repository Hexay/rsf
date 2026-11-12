//! [`Host`] and [`Nav`] over the [`Oracle`]: node fields for entity facts, recorded callees for
//! every engine leaf (vanilla's `Type.Method` and parameter names).

use rsf_ai::math::V3;
use serde_json::Value;

use super::oracle::{Oracle, UNRECORDED};
use super::value::{f, opt_id, v3};
use crate::host::{Combat, Host};
use crate::nav::{MovePointQuery, Nav, NavParams, Speed};

fn unrecorded(what: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{what}"))
}

fn speed_val(s: Speed) -> Value {
    Value::from(s as i32)
}

impl Oracle<'_> {
    fn this_f(&self, k: &str) -> f32 {
        self.this_v(k).map_or(0.0, f)
    }

    fn this_b(&self, k: &str) -> bool {
        self.this_v(k).and_then(Value::as_bool).unwrap_or(false)
    }

    fn ret_id(v: &Value) -> Option<u64> {
        v.as_u64()
    }

    /// The name a `overrides = true` probe recorded: the first of `names` the vector called.
    fn pick(&self, names: &[&'static str]) -> &'static str {
        names.iter().copied().find(|n| self.v.calls.iter().any(|c| c.f == *n)).unwrap_or(names[0])
    }
}

impl Host for Oracle<'_> {
    fn time(&self) -> f32 {
        self.v.pre.time().unwrap_or_else(|| unrecorded("clock"))
    }

    /// Unity's wall clock when recorded (`rrt`), else the det frame clock.
    fn realtime(&self) -> f32 {
        let rrt = self.v.pre.rrt.as_ref().and_then(rsf_vectors::format::f32_of);
        rrt.or_else(|| self.v.pre.realtime()).unwrap_or_else(|| unrecorded("clock"))
    }

    fn range(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }

    fn range_int(&mut self, _site: &'static str, min: i32, max: i32) -> i32 {
        self.rng.range_int(min, max)
    }

    fn position(&mut self, id: u64) -> Option<V3> {
        self.position_of(id)
    }

    fn combat(&mut self, id: u64) -> Option<Combat> {
        let n = self.v.pre.node(id)?;
        let g = |k: &str| n.v.get(k).map_or(0.0, f);
        let id_of = |k: &str| n.v.get(k).and_then(Value::as_u64);
        Some(Combat {
            last_attacked_time: g("lastAttackedTime"),
            last_attacker: id_of("lastAttacker"),
            last_dealt_damage_time: g("lastDealtDamageTime"),
            last_dealt_damage_to: id_of("lastDealtDamageTo"),
            health: g("_health"),
            health_fraction: g("healthFraction"),
            is_player: n.v.get("playerFlags").is_some_and(|x| !x.is_null()),
            is_dead: n.v.get("lifestate").and_then(Value::as_i64) == Some(1),
            in_safe_zone: false,
        })
    }

    fn layer(&mut self, _id: u64) -> i32 {
        unrecorded("gameObject.layer")
    }

    fn is_reloading(&mut self, id: u64) -> Option<bool> {
        self.leaf("NPCPlayer.IsReloading", Some(id), &[]).as_bool()
    }

    fn is_mounted(&mut self, _id: u64) -> Option<bool> {
        unrecorded("IAIMounted.IsMounted")
    }

    fn owner_attacks(&self) -> bool {
        true
    }

    fn ammo_fraction(&mut self) -> Option<f32> {
        Some(f(&self.leaf("HumanNPC.GetAmmoFraction", Some(self.owner), &[])))
    }

    fn best_target(&mut self) -> Option<Option<u64>> {
        Some(Self::ret_id(&self.leaf("HumanNPC.GetBestTarget", Some(self.owner), &[])))
    }

    fn is_target_in_range(&mut self, target: u64) -> Option<bool> {
        self.leaf("HumanNPC.IsTargetInRange", Some(self.owner), &[("entity", Value::from(target))]).as_bool()
    }

    fn attack_tick(&mut self, delta: f32, target: Option<u64>, los: bool) {
        let args = [("delta", Oracle::f_arg(delta)), ("target", opt_id(target)), ("targetIsLOS", Value::from(los))];
        self.leaf("HumanNPC.AttackTick", Some(self.owner), &args);
    }

    fn senses_update(&mut self) {
        self.act("AIBrainSenses.Update", &[]);
    }

    fn nearest_player(&mut self, range: f32) -> Option<u64> {
        Self::ret_id(&self.leaf("AIBrainSenses.GetNearestPlayer", Some(self.owner), &[("rangeFraction", Oracle::f_arg(range))]))
    }

    fn nearest_threat(&mut self, range: f32) -> Option<u64> {
        Self::ret_id(&self.leaf("AIBrainSenses.GetNearestThreat", Some(self.owner), &[("rangeFraction", Oracle::f_arg(range))]))
    }

    fn nearest_target(&mut self, range: f32) -> Option<u64> {
        Self::ret_id(&self.leaf("AIBrainSenses.GetNearestTarget", Some(self.owner), &[("rangeFraction", Oracle::f_arg(range))]))
    }

    fn is_los(&mut self, id: Option<u64>) -> bool {
        self.leaf("Rust.Ai.SimpleAIMemory.IsLOS", None, &[("ent", opt_id(id))]).as_bool().unwrap_or(false)
    }

    fn time_since_threat(&mut self) -> f32 {
        self.realtime() - self.this_f("Brain.Senses.LastThreatTimestamp")
    }

    fn target_lost_range(&self) -> f32 {
        self.this_f("Brain.Senses.TargetLostRange")
    }

    fn ignore_safe_zone_players(&self) -> bool {
        self.this_b("Brain.Senses.ignoreSafeZonePlayers")
    }

    fn blinded(&mut self) -> bool {
        self.time() < self.this_f("Brain.unblindTime")
    }
}

impl Nav for Oracle<'_> {
    fn nav_params(&self) -> NavParams {
        let n = |k: &str| self.this_f(&format!("Brain.Navigator.{k}"));
        let b = |k: &str| self.this_b(&format!("Brain.Navigator.{k}"));
        let speed = match self.this_v("Brain.Navigator.MoveTowardsSpeed").and_then(Value::as_i64) {
            Some(0) => Speed::Slowest,
            Some(1) => Speed::Slow,
            Some(3) => Speed::Fast,
            _ => Speed::Normal,
        };
        NavParams {
            face_target_chase_distance: n("FaceTargetChaseDistance"),
            best_movement_point_max_distance: n("BestMovementPointMaxDistance"),
            can_path_find_to_chase_target_if_no_move_point: b("CanPathFindToChaseTargetIfNoMovePoint"),
            path_find_chase_los_distance_multiplier: n("PathFindChaseLOSDistanceMultiplier"),
            path_find_chase_los_attempt_count: self.this_v("Brain.Navigator.PathFindChaseLOSAttemptCount").and_then(Value::as_i64).unwrap_or(0) as i32,
            can_use_random_move_point_if_non_found: b("CanUseRandomMovePointIfNonFound"),
            max_roam_distance_from_home: n("MaxRoamDistanceFromHome"),
            best_roam_point_max_distance: n("BestRoamPointMaxDistance"),
            best_cover_point_max_distance: n("BestCoverPointMaxDistance"),
            face_move_towards_target: b("FaceMoveTowardsTarget"),
            move_towards_speed: speed,
        }
    }

    fn set_destination(&mut self, pos: V3, speed: Speed, update_interval: f32) -> bool {
        let args = [("pos", Oracle::pos_arg(pos)), ("speed", speed_val(speed)), ("updateInterval", Oracle::f_arg(update_interval))];
        self.leaf("BaseNavigator.SetDestination", Some(self.owner), &args).as_bool().unwrap_or(false)
    }

    fn stop(&mut self) {
        self.act("BaseNavigator.Stop", &[]);
    }

    fn moving(&mut self) -> bool {
        self.leaf("BaseNavigator.get_Moving", Some(self.owner), &[]).as_bool().unwrap_or(false)
    }

    fn set_current_speed(&mut self, speed: Speed) {
        self.act("BaseNavigator.SetCurrentSpeed", &[("speed", speed_val(speed))]);
    }

    fn set_facing_entity(&mut self, id: u64) {
        self.act("BaseNavigator.SetFacingDirectionEntity", &[("entity", Value::from(id))]);
    }

    fn set_facing_direction(&mut self, dir: V3) {
        self.act("BaseNavigator.SetFacingDirectionOverride", &[("direction", Oracle::pos_arg(dir))]);
    }

    fn clear_facing_override(&mut self) {
        self.act("BaseNavigator.ClearFacingDirectionOverride", &[]);
    }

    fn set_braking(&mut self, on: bool) {
        self.act("BaseNavigator.SetBrakingEnabled", &[("flag", Value::from(on))]);
    }

    fn random_position_around(&mut self, center: V3, min: f32, max: f32) -> V3 {
        let args = [("position", Oracle::pos_arg(center)), ("minDistFrom", Oracle::f_arg(min)), ("maxDistFrom", Oracle::f_arg(max))];
        let name = self.pick(&["HumanPathFinder.GetRandomPositionAround", "BasePathFinder.GetRandomPositionAround"]);
        v3(&self.leaf(name, None, &args)).unwrap_or_default()
    }

    fn best_roam_point(&mut self, anchor: V3, pos: V3, fwd: V3, max_home: f32, max_dist: f32) -> Option<u64> {
        let args = [
            ("anchorPos", Oracle::pos_arg(anchor)),
            ("currentPos", Oracle::pos_arg(pos)),
            ("currentDirection", Oracle::pos_arg(fwd)),
            ("anchorClampDistance", Oracle::f_arg(max_home)),
            ("lookupMaxRange", Oracle::f_arg(max_dist)),
        ];
        let name = self.pick(&["HumanPathFinder.GetBestRoamPoint", "BasePathFinder.GetBestRoamPoint"]);
        let r = self.leaf(name, None, &args);
        self.handle(&r)
    }

    fn information_zone(&mut self, pos: V3) -> Option<u64> {
        let r = self.leaf("HumanNPC.GetInformationZone", Some(self.owner), &[("pos", Oracle::pos_arg(pos))]);
        self.handle(&r)
    }

    fn best_move_point_near(&mut self, _zone: u64, target: u64, max_range: f32, q: MovePointQuery) -> Option<u64> {
        let args = [
            ("targetEntity", Value::from(target)),
            ("maxRange", Oracle::f_arg(max_range)),
            ("returnClosest", Value::from(q.return_closest)),
            ("returnRandom", Value::from(q.return_random)),
        ];
        let r = self.leaf("AIInformationZone.GetBestMovePointNear", None, &args);
        self.handle(&r)
    }

    fn best_cover_point(&mut self, _zone: u64, pos: V3, hide_from: V3, min: f32, max: f32) -> Option<u64> {
        let args = [
            ("currentPosition", Oracle::pos_arg(pos)),
            ("hideFromPosition", Oracle::pos_arg(hide_from)),
            ("minRange", Oracle::f_arg(min)),
            ("maxRange", Oracle::f_arg(max)),
        ];
        let r = self.leaf("AIInformationZone.GetBestCoverPoint", None, &args);
        self.handle(&r)
    }

    fn point_position(&mut self, point: u64) -> V3 {
        self.points.get(point).map_or_else(|| unrecorded("point position"), |p| p.pos)
    }

    fn point_radius(&mut self, point: u64) -> f32 {
        self.points.get(point).map_or_else(|| unrecorded("point radius"), |p| p.radius)
    }

    fn set_used_by(&mut self, point: u64, duration: Option<f32>) {
        let mut args = vec![("user", Value::from(self.owner))];
        if let Some(d) = duration {
            args.push(("duration", Oracle::f_arg(d)));
        }
        let _ = point;
        self.leaf("AIPoint.SetUsedBy", None, &args);
    }

    fn clear_if_used_by(&mut self, _point: u64) {
        let owner = self.owner;
        self.leaf("AIPoint.ClearIfUsedBy", None, &[("user", Value::from(owner))]);
    }

    fn nav_path(&mut self) -> Option<u64> {
        let r = self.leaf("BaseNavigator.get_Path", Some(self.owner), &[]);
        self.handle(&r)
    }

    fn zone_for_point(&mut self, pos: V3) -> Option<u64> {
        let r = self.leaf("AIInformationZone.GetForPoint", None, &[("point", Oracle::pos_arg(pos))]);
        self.handle(&r)
    }

    fn zone_nearest_path(&mut self, _zone: u64, pos: V3) -> Option<u64> {
        let r = self.leaf("AIInformationZone.GetNearestPath", None, &[("position", Oracle::pos_arg(pos))]);
        self.handle(&r)
    }

    fn path_nearest_index(&mut self, _path: u64, pos: V3) -> i32 {
        self.leaf("AIMovePointPath.FindNearestPointIndex", None, &[("pos", Oracle::pos_arg(pos))]).as_i64().unwrap_or(-1) as i32
    }

    fn path_nearest_point(&mut self, _path: u64, pos: V3) -> Option<u64> {
        let r = self.leaf("AIMovePointPath.FindNearestPoint", None, &[("pos", Oracle::pos_arg(pos))]);
        self.handle(&r)
    }

    fn path_next_index(&mut self, _path: u64, index: i32, _dir: &mut i32) -> i32 {
        self.leaf("AIMovePointPath.GetNextPointIndex", None, &[("index", Value::from(index))]).as_i64().unwrap_or(-1) as i32
    }

    fn path_point_at(&mut self, _path: u64, index: i32) -> Option<u64> {
        let r = self.leaf("AIMovePointPath.GetPointAtIndex", None, &[("index", Value::from(index))]);
        self.handle(&r)
    }

    fn point_has_look_at_points(&mut self, _point: u64) -> bool {
        self.leaf("AIMovePoint.HasLookAtPoints", None, &[]).as_bool().unwrap_or(false)
    }

    fn point_random_look_at(&mut self, _point: u64) -> Option<V3> {
        self.leaf("AIMovePoint.GetRandomLookAtPoint", None, &[]);
        unrecorded("look-at transform")
    }

    fn point_wait_time(&mut self, point: u64) -> f32 {
        self.points.get(point).map_or(0.0, |p| p.wait)
    }

    fn set_ducked(&mut self, on: bool) {
        self.act("HumanNPC.SetDucked", &[("flag", Value::from(on))]);
    }

    fn start_gesture(&mut self, id: u32) {
        self.act("BasePlayer.Server_StartGesture", &[("gestureId", Value::from(id))]);
    }

    fn cancel_gesture(&mut self) {
        self.act("BasePlayer.Server_CancelGesture", &[]);
    }

    fn ammo_fraction_remaining(&mut self) -> f32 {
        let name = self.pick(&["HumanNPC.AmmoFractionRemaining", "ScientistNPC.AmmoFractionRemaining", "NPCPlayer.AmmoFractionRemaining"]);
        f(&self.leaf(name, Some(self.owner), &[]))
    }

    fn attempt_reload(&mut self) {
        self.act("NPCPlayer.AttemptReload", &[]);
    }

    fn has_healing_item(&mut self) -> bool {
        !self.leaf("HumanNPC.FindHealingItem", Some(self.owner), &[]).is_null()
    }

    fn use_healing_item(&mut self) {
        self.act("HumanNPC.UseHealingItem", &[]);
    }

    fn health_fraction(&mut self) -> f32 {
        self.this_f("healthFraction")
    }

    fn eyes_body_forward(&mut self) -> V3 {
        let q = self.this_v("eyes.bodyRotation").and_then(Value::as_array).and_then(|a| {
            let c: Vec<f32> = a.iter().filter_map(rsf_vectors::format::f32_of).collect();
            (c.len() == 4).then(|| [c[0], c[1], c[2], c[3]])
        });
        q.map_or_else(|| unrecorded("eyes.bodyRotation"), |q| rsf_ai::math::rotate(q, [0.0, 0.0, 1.0]))
    }

    fn last_attacked_dir(&mut self) -> V3 {
        self.this_v("LastAttackedDir").and_then(v3).unwrap_or_else(|| unrecorded("LastAttackedDir"))
    }

    fn seconds_since_attacked(&mut self) -> f32 {
        self.time() - self.this_f("lastAttackedTime")
    }

    fn kill(&mut self) {
        self.act("BaseNetworkable.Kill", &[]);
    }

    fn set_relaxed(&mut self, on: bool) {
        self.act("BasePlayer.SetPlayerFlag", &[("b", Value::from(on))]);
    }

    fn linecast(&mut self, _a: V3, _b: V3, _mask: i32) -> bool {
        unrecorded("Physics.Linecast")
    }
}
