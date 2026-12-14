//! Vanilla methods served by a fn whose first `/// port:` tag is another one: an override our fn answers
//! by the entity's class. The macro registers an invoker for the first tag only; a row here gives the
//! vanilla method that invoker too, so its vectors run and count under its own name.
//! A row is a reviewed claim: the parameters fit and our fn covers the whole of that method's body. One
//! that covers a part, or takes an index or a class the record lacks, stays out.

use std::collections::HashMap;

use super::Invoker;

/// (vanilla method, the port's first tag, the port fn).
const ALSO: &[(&str, &str, &str)] = &[
    ("ApartmentDoor.Save", "Door.Save", "save"),
    ("AutoTurret+UpdateAutoTurretAmmoQueue.ShouldAdd", "AutoTurret+UpdateAutoTurretScanQueue.ShouldAdd", "should_add"),
    ("AutoTurret+UpdateAutoTurretTick.ShouldAdd", "AutoTurret+UpdateAutoTurretScanQueue.ShouldAdd", "should_add"),
    ("AutoTurret.ShouldApplyInterference", "NPCAutoTurret.ShouldApplyInterference", "should_apply_interference"),
    ("BaseCombatEntity.PenetrationResistance", "BaseEntity.PenetrationResistance", "penetration_resistance"),
    ("BaseLauncher.ForceSendMagazine", "ArrowWeapon.ForceSendMagazine", "force_send"),
    ("BasePlayer+LifeStoryWorkQueue.ShouldAdd", "AutoTurret+UpdateAutoTurretScanQueue.ShouldAdd", "should_add"),
    ("BasePlayer.IsHostile", "BaseCombatEntity.IsHostile", "is_hostile"),
    ("BasePlayer.PenetrationResistance", "BaseEntity.PenetrationResistance", "penetration_resistance"),
    ("BasePlayer.ToPlayer", "BaseEntity.ToPlayer", "to_player"),
    ("Candle.OnDeployed", "BaseOven.OnDeployed", "register"),
    ("Cannon.HasGround", "BallistaGun.HasGround", "has_ground"),
    ("Cannon.StopReload", "BallistaGun.StopReload", "stop_reload"),
    ("CarvablePumpkin.Save", "Signage.Save", "save"),
    ("DieselEngine.Save", "ExcavatorArm.Save", "save"),
    ("DudTimedExplosive.GetRandomTimerTime", "TimedExplosive.GetRandomTimerTime", "random_timer_time"),
    ("DudTimedExplosive.SetFuse", "TimedExplosive.SetFuse", "set_fuse"),
    ("ElevatorLift.Save", "Elevator.Save", "save"),
    ("FlagTogglePhotoFrame.Save", "ShutterFrame.Save", "save"),
    ("FlameTurret+UpdateFlameTurretWorkQueue.ShouldAdd", "AutoTurret+UpdateAutoTurretScanQueue.ShouldAdd", "should_add"),
    ("GhostShip.ShouldChildrenInheritNetworkGroup", "BaseNetworkable.ShouldChildrenInheritNetworkGroup", "should_children_inherit_network_group"),
    ("GroundVehicle.DoCollisionDamage", "ModularCar.DoCollisionDamage", "do_collision_damage"),
    ("GunTrap+GunTrapScanWorkQueue.ShouldAdd", "AutoTurret+UpdateAutoTurretScanQueue.ShouldAdd", "should_add"),
    ("HitchTrough.Save", "WeaponRack.Save", "save"),
    ("Hopper.InputSlotRange", "IndustrialStorageAdaptor.InputSlotRange", "input_slot_range"),
    ("Hopper.OutputSlotRange", "IndustrialStorageAdaptor.OutputSlotRange", "output_slot_range"),
    ("HotAirBalloon.IsDespawnEligable", "BaseVehicle.IsDespawnEligable", "is_despawn_eligable"),
    ("IndustrialCrafter.InputSlotRange", "IndustrialStorageAdaptor.InputSlotRange", "input_slot_range"),
    ("IndustrialCrafter.OutputSlotRange", "IndustrialStorageAdaptor.OutputSlotRange", "output_slot_range"),
    ("Landmine.ServerInit", "BearTrap.ServerInit", "server_init"),
    ("Mannequin.Save", "WeaponRack.Save", "save"),
    ("Mortar.LoadAmmo", "BallistaGun.LoadAmmo", "load_ammo"),
    ("MortarServerProjectile.GetVelocityStep", "ServerProjectile.GetVelocityStep", "velocity_step"),
    ("NPCVendingMachine.Save", "VendingMachine.Save", "save"),
    ("NeonSign.Save", "Signage.Save", "save"),
    ("PhotoFrame.Save", "Signage.Save", "save"),
    ("PlanterBox.Save", "GrowableEntity.Save", "save"),
    ("RadialSpawnPoint.GetLocation", "GenericSpawnPoint.GetLocation", "location"),
    ("RepeatingFirework.Begin", "BaseFirework.Begin", "begin"),
    ("ScientistNPC.EquipWeapon", "NPCPlayer.EquipWeapon", "equip_weapon"),
    ("SeaTurtle.GetTurnSpeed", "SwimmingNPC.GetTurnSpeed", "turn_speed"),
    ("SiegeTowerDoor.ProtectedHurt", "SiegeTower.ProtectedHurt", "protected_hurt"),
    ("StaticInstrument.Server_PlayNote", "InstrumentTool.Server_PlayNote", "play_note"),
    ("StaticInstrument.Server_StopNote", "InstrumentTool.Server_StopNote", "stop_note"),
];

fn port<'a>(invokers: &HashMap<&'static str, Vec<&'a Invoker>>, first: &str, name: &str) -> Vec<&'a Invoker> {
    let named = |i: &&&Invoker| i.site.rsplit("::").next() == Some(name);
    invokers.get(first).into_iter().flatten().filter(named).copied().collect()
}

/// Adds each row's invoker under its vanilla method; a method with a port of its own keeps that.
pub(super) fn register(invokers: &mut HashMap<&'static str, Vec<&'static Invoker>>) {
    for &(tag, first, name) in ALSO {
        let found = port(invokers, first, name);
        if !found.is_empty() {
            invokers.entry(tag).or_insert(found);
        }
    }
}

/// Rows whose port has no invoker or whose method has a port of its own, and repeated methods.
pub fn stale_also() -> Vec<&'static str> {
    let invokers = super::tag_invokers(crate::probe::inventory::iter::<Invoker>());
    let dead = ALSO.iter().filter(|(tag, first, name)| port(&invokers, first, name).is_empty() || invokers.contains_key(tag));
    let twice = ALSO.windows(2).filter(|w| w[0].0 >= w[1].0).map(|w| &w[1]);
    dead.chain(twice).map(|r| r.0).collect()
}
