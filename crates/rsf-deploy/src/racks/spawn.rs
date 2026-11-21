//! Rack and trough ServerInit (sub-entities spawned on a fresh placement, not on a save's load),
//! the inherited drop velocity a rack's dropped item takes, and a player inventory's container send.

use crate::env::{Env, traced};

/// `PlayerInventory.Type`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvType {
    Main,
    Belt,
    Wear,
    BackpackContents,
    SecondHotbar,
}

/// `PlayerInventory.NetworkInventoryMode`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvMode {
    LocalPlayer,
    Everyone,
    EveryoneButLocal,
    LocalPlayerAndSpectators,
}

pub trait SpawnEnv: Env {
    /// `Rust.Application.isLoadingSave`
    fn is_loading_save(&mut self) -> bool;
    /// The base class's `ServerInit` (StorageContainer's for both).
    fn base_server_init(&mut self, ent: u64);
    /// WeaponRack.ServerInit's `inventory.onItemAddedRemoved = OnItemAddedOrRemoved` and
    /// `canAcceptItem += InventoryItemFilter`.
    fn hook_rack_inventory(&mut self, rack: u64);
    /// `LightPrefab.resourcePath` (none: unset).
    fn light_prefab(&mut self, rack: u64) -> Option<String>;
    /// `LightPoints`' world (position, rotation) (none: unset).
    fn light_points(&mut self, rack: u64) -> Option<Vec<([f32; 3], [f32; 4])>>;
    /// `GameManager.server.CreateEntity(path, pos, rot) as SimpleLight` (net id).
    fn create_light(&mut self, path: &str, pos: [f32; 3], rot: [f32; 4]) -> Option<u64>;
    /// `enableSaving = true; SetParent(rack, worldPositionStays: true); Spawn()`.
    fn parent_and_spawn(&mut self, child: u64, parent: u64);
    /// `HitchTrough.SpawnWaterStorage(load)`.
    fn spawn_water_storage(&mut self, trough: u64, load: bool);
    /// `parentEntity.Get(true)` (net id).
    fn parent(&mut self, ent: u64) -> Option<u64>;
    /// `BaseEntity.GetWorldVelocity()`.
    fn world_velocity(&mut self, ent: u64) -> [f32; 3];
    /// `ConVar.AntiHack.hotbar_network_mode`
    fn hotbar_network_mode(&mut self) -> i32 {
        0
    }
    /// `PlayerInventory.SendUpdatedInventoryInternal(type, container, mode)` of `player`.
    fn send_updated_inventory_internal(&mut self, _player: u64, _ty: InvType, _container: u64, _mode: InvMode) {}
}

/// port: WeaponRack.ServerInit
pub fn weapon_rack_server_init(env: &mut dyn SpawnEnv, rack: u64) {
    traced(env, "WeaponRack.ServerInit", rack, &[], |env| {
        env.base_server_init(rack);
        env.hook_rack_inventory(rack);
        spawn_light_sub_entities(env, rack);
    })
}

/// port: WeaponRack.SpawnLightSubEntities — a `SimpleLight` child at each light point (not on load).
pub fn spawn_light_sub_entities(env: &mut dyn SpawnEnv, rack: u64) {
    traced(env, "WeaponRack.SpawnLightSubEntities", rack, &[], |env| {
        if env.is_loading_save() {
            return;
        }
        let Some(prefab) = env.light_prefab(rack) else { return };
        let Some(points) = env.light_points(rack) else { return };
        for (pos, rot) in points {
            if let Some(light) = env.create_light(&prefab, pos, rot) {
                env.parent_and_spawn(light, rack);
            }
        }
    })
}

/// port: HitchTrough.ServerInit
pub fn hitch_trough_server_init(env: &mut dyn SpawnEnv, trough: u64) {
    traced(env, "HitchTrough.ServerInit", trough, &[], |env| {
        env.base_server_init(trough);
        if !env.is_loading_save() {
            env.spawn_water_storage(trough, false);
        }
    })
}

/// port: BaseEntity.GetInheritedDropVelocity — the parent's world velocity, zero unparented.
pub fn get_inherited_drop_velocity(env: &mut dyn SpawnEnv, ent: u64) -> [f32; 3] {
    match env.parent(ent) {
        Some(p) => env.world_velocity(p),
        None => [0.0; 3],
    }
}

/// port: PlayerInventory.SendUpdatedInventory — a belt under hotbar mode 1 and the wear container
/// go to the owner (+ the rest when `to_everyone`); others to the owner or everyone.
pub fn send_updated_inventory(env: &mut dyn SpawnEnv, player: u64, ty: InvType, container: u64, to_everyone: bool) {
    use InvMode::*;
    let modes: &[InvMode] = if ty == InvType::Belt && env.hotbar_network_mode() == 1 {
        if to_everyone { &[LocalPlayerAndSpectators, EveryoneButLocal] } else { &[LocalPlayer] }
    } else if ty == InvType::Wear {
        if to_everyone { &[LocalPlayer, EveryoneButLocal] } else { &[LocalPlayer] }
    } else if to_everyone {
        &[Everyone]
    } else {
        &[LocalPlayer]
    };
    for &m in modes {
        env.send_updated_inventory_internal(player, ty, container, m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T {
        loading: bool,
        hotbar: i32,
        log: Vec<String>,
        sends: Vec<InvMode>,
    }

    impl Env for T {
        fn can_build(&mut self, _: u64) -> bool {
            false
        }
    }

    impl SpawnEnv for T {
        fn is_loading_save(&mut self) -> bool {
            self.loading
        }
        fn base_server_init(&mut self, _: u64) {
            self.log.push("base".into());
        }
        fn hook_rack_inventory(&mut self, _: u64) {
            self.log.push("hook".into());
        }
        fn light_prefab(&mut self, _: u64) -> Option<String> {
            Some("light.prefab".into())
        }
        fn light_points(&mut self, _: u64) -> Option<Vec<([f32; 3], [f32; 4])>> {
            Some(vec![([0.0; 3], [0.0, 0.0, 0.0, 1.0]); 2])
        }
        fn create_light(&mut self, _: &str, _: [f32; 3], _: [f32; 4]) -> Option<u64> {
            Some(10 + self.log.len() as u64)
        }
        fn parent_and_spawn(&mut self, c: u64, p: u64) {
            self.log.push(format!("spawn {c}<{p}"));
        }
        fn spawn_water_storage(&mut self, _: u64, load: bool) {
            self.log.push(format!("water {load}"));
        }
        fn parent(&mut self, e: u64) -> Option<u64> {
            (e == 1).then_some(2)
        }
        fn world_velocity(&mut self, _: u64) -> [f32; 3] {
            [1.0, 2.0, 3.0]
        }
        fn hotbar_network_mode(&mut self) -> i32 {
            self.hotbar
        }
        fn send_updated_inventory_internal(&mut self, _: u64, _: InvType, _: u64, m: InvMode) {
            self.sends.push(m);
        }
    }

    #[test]
    fn rack_init_spawns_lights_unless_loading() {
        let mut env = T::default();
        weapon_rack_server_init(&mut env, 5);
        assert_eq!(env.log, ["base", "hook", "spawn 12<5", "spawn 13<5"]);
        let mut env = T { loading: true, ..T::default() };
        weapon_rack_server_init(&mut env, 5);
        assert_eq!(env.log, ["base", "hook"]);
    }

    #[test]
    fn trough_water_only_fresh() {
        let mut env = T::default();
        hitch_trough_server_init(&mut env, 5);
        assert_eq!(env.log, ["base", "water false"]);
    }

    #[test]
    fn drop_velocity_from_parent() {
        let mut env = T::default();
        assert_eq!(get_inherited_drop_velocity(&mut env, 1), [1.0, 2.0, 3.0]);
        assert_eq!(get_inherited_drop_velocity(&mut env, 3), [0.0; 3]);
    }

    #[test]
    fn inventory_send_modes() {
        let mut env = T { hotbar: 1, ..T::default() };
        send_updated_inventory(&mut env, 1, InvType::Belt, 9, true);
        send_updated_inventory(&mut env, 1, InvType::Wear, 9, false);
        send_updated_inventory(&mut env, 1, InvType::Main, 9, true);
        use InvMode::*;
        assert_eq!(env.sends, [LocalPlayerAndSpectators, EveryoneButLocal, LocalPlayer, Everyone]);
    }
}
