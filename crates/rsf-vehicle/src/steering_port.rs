//! `SteeringWheel` sync var, save and init, `PlayerBoatLock` and `SmallEngine` leftovers
//! (player-built boats). Breadth pass: unwired.

const LOCKED: i32 = 0x10;

/// `PlayerBoatLock`'s server state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoatLock {
    pub code: String,
}

impl BoatLock {
    /// port: PlayerBoatLock.get_HasALock — server side: a non-empty code.
    pub fn has_a_lock(&self) -> bool {
        !self.code.is_empty()
    }

    /// port: PlayerBoatLock.get_Code
    pub fn get_code(&self) -> &str {
        &self.code
    }

    /// port: PlayerBoatLock.Save — `(steeringWheel.hasLock, steeringWheel.lockCode)`; the code only to disk.
    pub fn save(&self, for_disk: bool) -> (bool, Option<String>) {
        (self.has_a_lock(), for_disk.then(|| self.code.clone()))
    }
}

/// `SteeringWheel`'s server state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SteeringWheel {
    pub ent: u64,
    /// `BoatLock` (`None` before `InitShared`).
    pub boat_lock: Option<BoatLock>,
    pub server_steering_rotation: f32,
    /// `Privilege`: the `PlayerBoatPrivilege` child.
    pub privilege: Option<u64>,
}

/// `ServerSteeringRotation`'s weaver id (its only sync var).
pub const SYNC_SERVER_STEERING_ROTATION: u8 = 0;

impl SteeringWheel {
    /// port: SteeringWheel.get_BoatLock
    pub fn get_boat_lock(&self) -> Option<&BoatLock> {
        self.boat_lock.as_ref()
    }

    /// port: SteeringWheel.set_BoatLock
    pub fn set_boat_lock(&mut self, lock: Option<BoatLock>) {
        self.boat_lock = lock;
    }

    /// port: SteeringWheel.set_ServerSteeringRotation — `true`: `SV_SyncVarSend(id)`.
    pub fn set_server_steering_rotation(&mut self, value: f32) -> bool {
        // TODO(exact): IsSyncVarEqual(float, float)'s comparison (taken as ==).
        if self.server_steering_rotation == value {
            return false;
        }
        self.server_steering_rotation = value;
        true
    }

    /// port: SteeringWheel.WriteSyncVar — `false`: falls to the base (`developer > 2` only logs).
    pub fn write_sync_var(&self, id: u8, out: &mut Vec<u8>) -> bool {
        if id == SYNC_SERVER_STEERING_ROTATION {
            // TODO(exact): SyncVarNetWrite(float)'s encoding (taken as 4 LE bytes).
            out.extend_from_slice(&self.server_steering_rotation.to_le_bytes());
            return true;
        }
        false
    }

    /// port: SteeringWheel.WriteAutoSaveSyncVars — the base's vars first (`base`).
    pub fn write_auto_save_sync_vars(&self, out: &mut Vec<u8>, base: &mut dyn FnMut(&mut Vec<u8>)) {
        base(out);
        self.write_sync_var(SYNC_SERVER_STEERING_ROTATION, out);
    }

    /// port: SteeringWheel.AutoSaveSyncVars — the bytes for `baseEntity.syncVars`.
    pub fn auto_save_sync_vars(&self, base: &mut dyn FnMut(&mut Vec<u8>)) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_auto_save_sync_vars(&mut out, base);
        out
    }

    /// port: SteeringWheel.Save — after `base.Save`: a `steeringWheel` message filled by the lock.
    pub fn save(&self, for_disk: bool) -> (bool, Option<String>) {
        // TODO(exact): vanilla NREs without a BoatLock (InitShared always makes one).
        self.boat_lock.as_ref().map_or((false, None), |l| l.save(for_disk))
    }

    /// port: SteeringWheel.InitShared — after `base.InitShared()`.
    pub fn init_shared(&mut self) {
        if self.boat_lock.is_none() {
            self.boat_lock = Some(BoatLock::default());
        }
    }

    /// port: SteeringWheel.OnChildAdded — after `base.OnChildAdded`.
    pub fn on_child_added(&mut self, child: u64, child_is_privilege: bool) {
        if child_is_privilege {
            self.privilege = Some(child);
        }
    }
}

pub trait SteeringInitEnv {
    /// One `StartSetFlags(SendNetworkUpdate)` scope's `Set(flag, on)`.
    fn set_flag(&mut self, ent: u64, flag: i32, on: bool);
    /// `SV_SyncVarSend(nameID)`
    fn sync_var_send(&mut self, ent: u64, id: u8);
    fn is_loading_save(&mut self) -> bool;
    /// `CreateEntity(PrivPrefab, position, rotation)`, `SetParent(this, true)`, `Spawn()`:
    /// the entity when it is a `PlayerBoatPrivilege`.
    fn spawn_privilege(&mut self, ent: u64) -> Option<u64>;
}

/// port: SteeringWheel.CreatePrivilege
pub fn create_privilege(env: &mut dyn SteeringInitEnv, w: &mut SteeringWheel) {
    if !env.is_loading_save() {
        w.privilege = None;
        w.privilege = env.spawn_privilege(w.ent);
    }
}

/// port: SteeringWheel.ServerInit — after `base.ServerInit()`.
pub fn steering_server_init(env: &mut dyn SteeringInitEnv, w: &mut SteeringWheel) {
    let locked = w.boat_lock.as_ref().is_some_and(BoatLock::has_a_lock);
    env.set_flag(w.ent, LOCKED, locked);
    if w.set_server_steering_rotation(0.0) {
        env.sync_var_send(w.ent, SYNC_SERVER_STEERING_ROTATION);
    }
    create_privilege(env, w);
}

/// port: SmallEngine.Save — `smallEngine.fuelStorageID` (after `base.Save`).
pub fn small_engine_save(fuel_storage_uid: u64) -> u64 {
    fuel_storage_uid
}

/// port: SmallEngine.OnChildAdded — `true`: `fuelSystem.CheckNewChild(child)`.
pub fn small_engine_on_child_added(is_spawned: bool) -> bool {
    is_spawned
}

/// port: SmallEngine.InitShared — `base.InitShared()`, then an `EntityFuelSystem` with
/// `editorGiveFreeFuel: true` and `FuelAddedRemovedCallback` (`new_fuel_system`).
pub fn small_engine_init_shared(base: &mut dyn FnMut(), new_fuel_system: &mut dyn FnMut()) {
    base();
    new_fuel_system();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct E {
        flags: Vec<(i32, bool)>,
        sent: usize,
    }

    impl SteeringInitEnv for E {
        fn set_flag(&mut self, _: u64, f: i32, on: bool) { self.flags.push((f, on)) }
        fn sync_var_send(&mut self, _: u64, _: u8) { self.sent += 1 }
        fn is_loading_save(&mut self) -> bool { false }
        fn spawn_privilege(&mut self, _: u64) -> Option<u64> { Some(42) }
    }

    #[test]
    fn server_init_locks_and_spawns_privilege() {
        let mut w = SteeringWheel { server_steering_rotation: 3.0, ..Default::default() };
        w.init_shared();
        w.boat_lock = Some(BoatLock { code: "1234".into() });
        let mut e = E::default();
        steering_server_init(&mut e, &mut w);
        assert_eq!(e.flags, vec![(LOCKED, true)]);
        assert_eq!((e.sent, w.privilege), (1, Some(42)));
        assert_eq!(w.save(false), (true, None));
        assert_eq!(w.save(true), (true, Some("1234".into())));
        let mut out = vec![];
        assert!(w.write_sync_var(0, &mut out));
        assert_eq!(out.len(), 4);
    }
}
