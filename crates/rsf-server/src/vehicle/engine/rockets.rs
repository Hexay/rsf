//! `AttackHelicopterRockets`: the attack heli's rocket pod and flares (its `rocketStoragePrefab`
//! child). Muzzles: truth components.json `rocketMuzzlePositions` (a dump without them: the pod's
//! origin and forward). The two `HeliPilotFlare`s `LaunchFlare` creates are server-only seeker
//! targets (no entity, never networked): not created.

use bevy_ecs::prelude::*;

use crate::loot::LootInventory;
use crate::truth::attack_heli::RocketPod;

/// `AmmoTypes.ROCKET`
const ROCKET: i32 = 0x20;

/// A pod's state. Stamps are `TimeSince` zero times; `None` is `ResetFiringTimes`' 9999 s.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct Pod {
    pub rocket_at: Option<f32>,
    pub flare_at: Option<f32>,
    pub since_reload: i32,
    pub left: bool,
    /// `preferredRocketType`: 0 HV, 1 incendiary.
    pub preferred: i32,
}

fn since(now: f32, at: Option<f32>) -> f32 {
    at.map_or(9999.0, |t| now - t)
}

/// The pod's item uids as last polled (`OnItemAddedOrRemoved`).
#[derive(Component, Debug, Default, Clone)]
pub struct Seen(Vec<u64>);

/// A spawned or loaded pod: its state, and the item poll from what it holds now.
pub fn server_init(world: &mut World, e: Entity) {
    if crate::vehicle::prefab(world, e).is_some_and(|i| i.is("AttackHelicopterRockets")) {
        let uids = world.get::<LootInventory>(e).map(|c| c.0.items.iter().map(|i| i.uid).collect()).unwrap_or_default();
        world.entity_mut(e).insert((Pod::default(), Seen(uids)));
    }
}

/// port: AttackHelicopterRockets.OnItemAddedOrRemoved — a poll each frame after the Update-phase
/// moves: an added item zeroes `rocketsSinceReload` and, within a firing interval of the last
/// rocket or flare, `ResetFiringTimes` (and its RPC); any change `SendNetworkUpdate`. A stack
/// merged into an existing one adds no item, as in vanilla.
#[crate::probe::hit]
pub fn poll(world: &mut World) {
    let pods: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<Seen>, _>(world, |q, w| q.iter(w).collect());
    let now = crate::determinism::start::time(world);
    for pod in pods {
        let uids: Vec<u64> = world.get::<LootInventory>(pod).map(|c| c.0.items.iter().map(|i| i.uid).collect()).unwrap_or_default();
        let Some(mut seen) = world.get_mut::<Seen>(pod) else { continue };
        if seen.0 == uids {
            continue;
        }
        let added = uids.iter().any(|u| !seen.0.contains(u));
        seen.0 = uids;
        let def = crate::vehicle::prefab(world, pod).and_then(|i| i.fields.attack.as_ref()?.rockets.clone());
        if let (true, Some(def)) = (added, def) {
            let mut p = world.get::<Pod>(pod).copied().unwrap_or_default();
            p.since_reload = 0;
            let recent = since(now, p.flare_at) < def.time_between_flares || since(now, p.rocket_at) < def.time_between_rockets;
            if recent {
                (p.rocket_at, p.flare_at) = (None, None);
            }
            world.entity_mut(pod).insert(p);
            if recent {
                super::net::group_rpc(world, pod, "ResetFiringTimes", Vec::new());
            }
        }
        world.entity_mut(pod).insert(crate::entity::NetworkDirty);
    }
}

/// The heli's pod entity and its truth fields.
pub fn pod_of(world: &mut World, heli: Entity) -> Option<(Entity, RocketPod)> {
    let info = crate::vehicle::prefab(world, heli).cloned()?;
    let pod = crate::vehicle::loot::child_storage(world, &info, heli, "rocketStoragePrefab")?;
    let def = crate::vehicle::prefab(world, pod)?.fields.attack.as_ref()?.rockets.clone()?;
    Some((pod, def))
}

fn itemid(world: &World, shortname: &str) -> i32 {
    world.resource::<crate::truth::ItemDefinitions>().by_name(shortname).map_or(0, |d| d.itemid)
}

/// port: AttackHelicopterRockets.GetRocketAmount — HV or incendiary only by preference.
#[crate::probe::hit]
pub fn rocket_amount(world: &World, pod: Entity, def: &RocketPod) -> i32 {
    let preferred = world.get::<Pod>(pod).map_or(0, |p| p.preferred);
    let Some(c) = world.get::<LootInventory>(pod) else { return 0 };
    let want = match preferred {
        0 => Some(itemid(world, &def.hv)),
        1 => Some(itemid(world, &def.incendiary)),
        _ => None,
    };
    c.0.items.iter().filter(|i| want.map_or_else(|| is_rocket(world, i.itemid), |w| i.itemid == w)).map(|i| i.amount).sum()
}

fn is_rocket(world: &World, itemid: i32) -> bool {
    crate::guns::magazine::ammo_def(world, itemid).is_some_and(|a| a.ammo_type & ROCKET != 0)
}

/// port: AttackHelicopterRockets.HasFlareAmmo
#[crate::probe::hit]
pub fn has_flare_ammo(world: &World, pod: Entity, def: &RocketPod) -> bool {
    let flare = itemid(world, &def.flare);
    world.get::<LootInventory>(pod).is_some_and(|c| c.0.items.iter().any(|i| i.itemid == flare))
}

/// port: AttackHelicopterRockets.IsReloading
/// port: AttackHelicopterRockets.CanFireRocket
#[crate::probe::hit]
fn can_fire_rocket(world: &World, pod: Entity, def: &RocketPod, now: f32) -> bool {
    let p = world.get::<Pod>(pod).copied().unwrap_or_default();
    let fired = since(now, p.rocket_at);
    let amount = rocket_amount(world, pod, def);
    let reloading = p.since_reload >= def.rockets_per_reload && fired < def.reload_time && amount > 0;
    !reloading && fired >= def.time_between_rockets && amount > 0
}

/// port: AttackHelicopterRockets.TryFireRocket — alternate muzzles (right first), each through
/// `TryFireProjectile` (the heli's `FilterServerProjectileAmmo`: the preferred type), then the
/// tube effect, `RPCRocketFired(short amount, int ammoItemId, int rocketsSinceReload)`.
/// `InSafeZone` is false (no safe zones).
#[crate::probe::hit]
pub fn try_fire_rocket(world: &mut World, heli: Entity, shooter: Option<Entity>, now: f32) -> bool {
    let Some((pod, def)) = pod_of(world, heli) else { return false };
    if !can_fire_rocket(world, pod, &def, now) {
        return false;
    }
    let mut p = world.get::<Pod>(pod).copied().unwrap_or_default();
    let n = usize::from(!p.left);
    let (pos, dir, bone) = muzzle(world, pod, n);
    // GetMinRocketSpeed: owner.GetSpeed() + 2
    let min_speed = super::dump::pinned_speed(world, heli).unwrap_or_else(|| crate::vehicle::hurt_tick::speed(world, heli)) + 2.0;
    let (hv, inc) = (itemid(world, &def.hv), itemid(world, &def.incendiary));
    let listed: Vec<i32> = world.get::<LootInventory>(pod).map(|c| c.0.items.iter().map(|i| i.itemid).collect()).unwrap_or_default();
    let ammo: Vec<i32> = listed.into_iter().filter(|&id| is_rocket(world, id) && !(id == hv && p.preferred != 0) && !(id == inc && p.preferred != 1)).collect();
    if !super::torpedo::try_fire_projectile(world, heli, pod, |id| ammo.contains(&id), pos, dir, shooter, min_speed) {
        return false;
    }
    if let Some(fx) = def.tube_fx.as_deref() {
        let zero = rsf_physics::v3(0.0, 0.0, 0.0);
        crate::combat::effects::run_on(world, fx, pod, bone, zero, zero, 0, 0);
    }
    p.left = !p.left;
    p.rocket_at = Some(now);
    p.since_reload = if p.since_reload < def.rockets_per_reload { p.since_reload + 1 } else { 1 };
    world.entity_mut(pod).insert(p);
    rocket_fired_rpc(world, pod, &def);
    true
}

/// `RPCRocketFired((short)GetRocketAmount(), currAmmoDef?.itemid ?? 0, rocketsSinceReload)`.
fn rocket_fired_rpc(world: &mut World, pod: Entity, def: &RocketPod) {
    let amount = rocket_amount(world, pod, def) as i16;
    let ammo = last_rocket(world, pod).unwrap_or(0);
    let since_reload = world.get::<Pod>(pod).map_or(0, |p| p.since_reload);
    let mut args = amount.to_le_bytes().to_vec();
    args.extend(ammo.to_le_bytes());
    args.extend(since_reload.to_le_bytes());
    super::net::group_rpc(world, pod, "RPCRocketFired", args);
}

/// port: AttackHelicopterRockets.TryGetAmmoDef — the last rocket listed (any amount).
#[crate::probe::hit]
fn last_rocket(world: &World, pod: Entity) -> Option<i32> {
    let c = world.get::<LootInventory>(pod)?;
    c.0.items.iter().rev().find(|i| is_rocket(world, i.itemid)).map(|i| i.itemid)
}

/// Muzzle `n`'s world position, forward and bone (`StringPool.Get(name)`).
fn muzzle(world: &World, pod: Entity, n: usize) -> (rsf_physics::Vec3, rsf_physics::Vec3, u32) {
    let (root, q) = crate::entity::bounds::world_frame(world, pod);
    let fwd = rsf_physics::v3(0.0, 0.0, 1.0);
    let pose = crate::vehicle::prefab(world, pod)
        .and_then(|i| i.components.named_poses.iter().find(|(k, _)| k == "rocketMuzzlePositions").and_then(|(_, v)| v.get(n).copied()));
    let bone = world.resource::<crate::truth::StringPool>().get(if n == 0 { "MuzzleL" } else { "MuzzleR" });
    match pose {
        Some((p, r)) => (root + q.rotate(p), q.mul_native(r).rotate(fwd), bone),
        None => (root, q.rotate(fwd), bone),
    }
}

/// port: AttackHelicopterRockets.SetAmmoType — then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_ammo_type(world: &mut World, heli: Entity, preferred: i32) {
    let Some((pod, _)) = pod_of(world, heli) else { return };
    let mut p = world.get::<Pod>(pod).copied().unwrap_or_default();
    p.preferred = preferred;
    world.entity_mut(pod).insert((p, crate::entity::NetworkDirty));
}

/// port: AttackHelicopterRockets.StartReload — a part-used clip with rockets left, not reloading:
/// `rocketsSinceReload = rocketsPerReload`, `RPCRocketFired`, `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn start_reload(world: &mut World, heli: Entity, now: f32) {
    let Some((pod, def)) = pod_of(world, heli) else { return };
    let mut p = world.get::<Pod>(pod).copied().unwrap_or_default();
    let amount = rocket_amount(world, pod, &def);
    let reloading = p.since_reload >= def.rockets_per_reload && since(now, p.rocket_at) < def.reload_time && amount > 0;
    if p.since_reload == 0 || p.since_reload == def.rockets_per_reload || amount == 0 || reloading {
        return;
    }
    p.since_reload = def.rockets_per_reload;
    world.entity_mut(pod).insert((p, crate::entity::NetworkDirty));
    rocket_fired_rpc(world, pod, &def);
}

/// port: ItemContainer.TryTakeOne — the first listed stack of `itemid`: over 1, one
/// split off (`CreateByItemID` takes a uid) and dropped; else the stack goes at DoRemoves.
/// port: Item.Remove
#[crate::probe::hit]
fn try_take_one(world: &mut World, storage: Entity, itemid: i32) -> bool {
    let Some(mut c) = world.get_mut::<LootInventory>(storage) else { return false };
    let Some(i) = c.0.items.iter().position(|i| i.itemid == itemid) else { return false };
    if c.0.items[i].amount > 1 {
        c.0.items[i].amount -= 1;
        c.0.dirty = true;
        let _split = crate::item_create::create(world, itemid, 1);
    } else {
        let uid = c.0.items[i].uid;
        crate::item::removes::queue_loot(world, storage, uid);
    }
    true
}

/// port: AttackHelicopterRockets.TryFireFlare — past `timeBetweenFlares` with a flare: take one,
/// `LaunchFlare` (its effect on bone `FlareLaunchPos`), `RPCFlareFired(HasFlareAmmo())`.
#[crate::probe::hit]
pub fn try_fire_flare(world: &mut World, heli: Entity, now: f32) -> bool {
    let Some((pod, def)) = pod_of(world, heli) else { return false };
    let mut p = world.get::<Pod>(pod).copied().unwrap_or_default();
    if since(now, p.flare_at) < def.time_between_flares || !has_flare_ammo(world, pod, &def) {
        return false;
    }
    let flare = itemid(world, &def.flare);
    if !try_take_one(world, pod, flare) {
        return false;
    }
    p.flare_at = Some(now);
    world.entity_mut(pod).insert(p);
    let fx = crate::vehicle::prefab(world, heli).and_then(|i| i.fields.attack.as_ref()?.flare_fx.clone());
    if let Some(fx) = fx {
        let zero = rsf_physics::v3(0.0, 0.0, 0.0);
        let bone = world.resource::<crate::truth::StringPool>().get("FlareLaunchPos");
        crate::combat::effects::run_on(world, &fx, heli, bone, zero, zero, 0, 0);
    }
    let has = has_flare_ammo(world, pod, &def);
    super::net::group_rpc(world, pod, "RPCFlareFired", vec![u8::from(has)]);
    true
}
