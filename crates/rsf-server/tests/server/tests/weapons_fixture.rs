//! Weapons content for tests without `out/`: 26139947's hunting bow and wooden arrow, the rock and
//! wooden spear as throwables, satchel charge and C4 (held and deployed), the rocket launcher and
//! basic rocket (entities.json / items.json / components.json records trimmed to the read
//! fields), patched into the damage fixture (`Fight`) or the building fixture (`patch_truth`).

use rsf_net::{Payload, RpcMessage};
use serde_json::{Value, json};

use super::damage_fixture::{COMBAT, Fight, truth_files};
use crate::item::moves::{BELT, MAIN};
use crate::net::NetCommand;
use crate::sim::Content;

pub const BOW: i32 = 1_443_579_727;
pub const COMPOUND: i32 = 884_424_049;
pub const ARROW: i32 = -1_234_735_557;
pub const ROCK: i32 = 963_906_841;
pub const SPEAR: i32 = 1_540_934_679;
pub const SATCHEL: i32 = -1_878_475_007;
pub const C4: i32 = 1_248_356_124;
pub const LAUNCHER: i32 = 442_886_268;
pub const ROCKET_AMMO: i32 = -742_865_266;
pub const SILENCER: i32 = -1_850_571_427;
pub const SATCHEL_DEPLOYED: u32 = 2_742_759_844;
pub const C4_DEPLOYED: u32 = 3_898_309_212;
pub const ROCKET: u32 = 3_046_924_118;

const BOW_PATH: &str = "assets/prefabs/weapons/bow/bow_hunting.entity.prefab";
const COMPOUND_PATH: &str = "assets/prefabs/weapons/compound bow/compound_bow.entity.prefab";
const SPEAR_PATH: &str = "assets/prefabs/weapons/wooden spear/spear_wooden.entity.prefab";
const SILENCER_PATH: &str = "assets/prefabs/weapons/mods/silencers/silencer.entity.prefab";
const SATCHEL_HELD: &str = "assets/prefabs/weapons/satchelcharge/explosive.satchel.entity.prefab";
const SATCHEL_PATH: &str = "assets/prefabs/weapons/satchelcharge/explosive.satchel.deployed.prefab";
const C4_HELD: &str = "assets/prefabs/tools/c4/explosive.timed.entity.prefab";
const C4_PATH: &str = "assets/prefabs/tools/c4/explosive.timed.deployed.prefab";
const LAUNCHER_PATH: &str = "assets/prefabs/weapons/rocketlauncher/rocket_launcher.entity.prefab";
const ROCKET_PATH: &str = "assets/prefabs/ammo/rocket/rocket_basic.prefab";

/// Names the weapons code sends or looks up (made-up ids where vanilla's are not needed).
const POOL: &[(&str, u32)] = &[
    ("closest", 0x7100_0001),
    ("client_throwresult", 0x7100_0002),
    ("client_bodyvelocity", 0x7100_0003),
    ("client_onpredestroyviaitemspent", 0x7100_0004),
    ("assets/prefabs/ammo/arrow/arrow_wooden.prefab", 0x7100_0005),
    ("assets/prefabs/weapons/rock/rock.projectile.prefab", 0x7100_0006),
    ("assets/prefabs/weapons/satchelcharge/effects/satchel-charge-explosion.prefab", 0x7100_0007),
    ("assets/prefabs/tools/c4/effects/c4_explosion.prefab", 0x7100_0008),
    ("assets/prefabs/tools/c4/effects/c4_stick.prefab", 0x7100_0009),
    ("assets/prefabs/weapons/satchelcharge/effects/fuse_extinguish_satchel.prefab", 0x7100_000a),
    ("assets/prefabs/weapons/rocketlauncher/effects/rocket_explosion.prefab", 0x7100_000b),
    ("assets/prefabs/weapons/wooden spear/wooden_spear.projectile.prefab", 0x7100_000c),
];

fn chain(t: &str) -> Vec<&'static str> {
    match t {
        "BowWeapon" => vec!["BowWeapon", "ArrowWeapon", "BaseProjectile", "AttackEntity", "HeldEntity", "BaseEntity"],
        "CompoundBowWeapon" => vec!["CompoundBowWeapon", "BowWeapon", "ArrowWeapon", "BaseProjectile", "AttackEntity", "HeldEntity", "BaseEntity"],
        "BaseLauncher" => vec!["BaseLauncher", "BaseProjectile", "AttackEntity", "HeldEntity", "BaseEntity"],
        "BaseMelee" => vec!["BaseMelee", "AttackEntity", "HeldEntity", "BaseEntity"],
        "ThrownWeapon" => vec!["ThrownWeapon", "AttackEntity", "HeldEntity", "BaseEntity"],
        "DudTimedExplosive" => vec!["DudTimedExplosive", "TimedExplosive", "BaseEntity"],
        "RFTimedExplosive" => vec!["RFTimedExplosive", "TimedExplosive", "BaseEntity"],
        "ProjectileWeaponMod" => vec!["ProjectileWeaponMod", "BaseEntity"],
        _ => vec!["TimedExplosive", "BaseEntity"],
    }
}

fn ent(id: u32, path: &str, t: &str, fields: Value) -> Value {
    json!({"prefabID": id, "path": path, "type": t, "typeChain": chain(t), "fields": fields})
}

fn magazine(ammo: &str, types: &str) -> Value {
    json!({"allowAmmoSwitching": true, "allowPlayerReloading": true, "ammoType": format!("item:{ammo}"),
           "capacity": 0, "contents": 0, "definition": {"ammoTypes": types, "builtInSize": 1}})
}

fn thrown(to_throw: &str) -> Value {
    json!({"handBone": "r_prop", "maxThrowVelocity": 10.0, "repeatDelay": 1.5, "deployDelay": 0.75,
           "prefabToThrow": to_throw, "canStick": true, "tumbleVelocity": 0.0,
           "overrideAngle": {"x": 0.0, "y": 0.0, "z": 0.0}})
}

fn dmg(list: &[(&str, f32)]) -> Value {
    Value::Array(list.iter().map(|(t, a)| json!({"type": t, "amount": a})).collect())
}

fn entities() -> Vec<Value> {
    vec![
        ent(2_836_331_625, BOW_PATH, "BowWeapon", json!({"handBone": "l_prop", "attackFX": "assets/prefabs/weapons/bow/effects/attack.prefab",
            "deployDelay": 1.0, "repeatDelay": 1.25, "animationDelay": 0.6, "reloadTime": 1.0, "aimCone": 1.0,
            "projectileVelocityScale": 1.0, "damageScale": 1.0, "distanceScale": 1.0, "primaryMagazine": magazine("arrow.wooden", "BOW_ARROW")})),
        ent(1_537_401_592, COMPOUND_PATH, "CompoundBowWeapon", json!({"handBone": "l_prop", "attackFX": "assets/prefabs/weapons/bow/effects/attack.prefab",
            "deployDelay": 1.0, "repeatDelay": 1.25, "animationDelay": 0.6, "reloadTime": 1.0, "aimCone": 0.2,
            "projectileVelocityScale": 1.0, "damageScale": 1.0, "distanceScale": 1.0, "primaryMagazine": magazine("arrow.wooden", "BOW_ARROW"),
            "stringHoldDurationMax": 3.0, "stringBonusDamage": 1.0, "stringBonusDistance": 1.0, "stringBonusVelocity": 1.0,
            "movementPenaltyRampUpTime": 0.25, "conditionLossPerSecondHeld": 0.5, "conditionLossHeldDelay": 3.0})),
        ent(2_828_546_575, SPEAR_PATH, "BaseMelee", json!({"handBone": "r_prop", "canThrowAsProjectile": true, "ThrowFullStack": true,
            "maxDistance": 2.6, "repeatDelay": 1.5, "deployDelay": 1.0, "damageProperties": "DamageProperties:Damage.Melee",
            "damageTypes": dmg(&[("Stab", 25.0)])})),
        ent(2_671_523_489, SATCHEL_HELD, "ThrownWeapon", thrown(SATCHEL_PATH)),
        ent(3_255_145_926, SILENCER_PATH, "ProjectileWeaponMod", json!({})),
        ent(1_915_331_115, C4_HELD, "ThrownWeapon", thrown(C4_PATH)),
        ent(SATCHEL_DEPLOYED, SATCHEL_PATH, "DudTimedExplosive", json!({"canStick": true, "onlyDamageParent": true, "dudChance": 0.2,
            "timerAmountMin": 6.0, "timerAmountMax": 12.0, "minExplosionRadius": 0.0, "explosionRadius": 4.0,
            "explosionEffect": "assets/prefabs/weapons/satchelcharge/effects/satchel-charge-explosion.prefab",
            "explosionEffectOffset": {"x": 0.0, "y": 0.0, "z": 0.3475}, "explosionOffsetMode": "Local", "explosionMatchesOrientation": true,
            "fizzleEffect": "assets/prefabs/weapons/satchelcharge/effects/fuse_extinguish_satchel.prefab", "itemToGive": "item:explosive.satchel",
            "stickEffect": "assets/prefabs/tools/c4/effects/c4_stick.prefab",
            "damageTypes": dmg(&[("Explosion", 75.0), ("Blunt", 200.0), ("Stab", 200.0)]), "playerDamage": dmg(&[("Explosion", 400.0)])})),
        ent(C4_DEPLOYED, C4_PATH, "RFTimedExplosive", json!({"canStick": true, "onlyDamageParent": true,
            "timerAmountMin": 10.0, "timerAmountMax": 10.0, "minExplosionRadius": 0.0, "explosionRadius": 4.0,
            "explosionEffect": "assets/prefabs/tools/c4/effects/c4_explosion.prefab", "explosionUsesForward": true,
            "explosionEffectOffset": {"x": 0.0, "y": 0.0, "z": 0.3475}, "explosionOffsetMode": "Local",
            "stickEffect": "assets/prefabs/tools/c4/effects/c4_stick.prefab", "damageTypes": dmg(&[("Explosion", 550.0)]), "playerDamage": []})),
        ent(601_440_135, LAUNCHER_PATH, "BaseLauncher", json!({"handBone": "l_prop", "deployDelay": 3.0, "repeatDelay": 2.0,
            "reloadTime": 6.162, "aimCone": 2.25, "initialSpeedMultiplier": 1.0, "primaryMagazine": magazine("ammo.rocket.basic", "ROCKET")})),
        ent(ROCKET, ROCKET_PATH, "TimedExplosive", json!({"canStick": false, "onlyDamageParent": false,
            "timerAmountMin": 8.0, "timerAmountMax": 10.0, "minExplosionRadius": 1.0, "explosionRadius": 3.8,
            "explosionEffect": "assets/prefabs/weapons/rocketlauncher/effects/rocket_explosion.prefab", "explosionMatchesNormal": true,
            "explosionEffectOffset": {"x": 0.0, "y": 0.0, "z": -0.75}, "explosionOffsetMode": "Local",
            "damageTypes": dmg(&[("Explosion", 275.0), ("Blunt", 75.0)]), "playerDamage": dmg(&[("Explosion", 350.0)])})),
    ]
}

fn bounds(id: u32, c: [f32; 3], e: [f32; 3]) -> Value {
    json!({"prefabID": id, "bounds": {"center": {"x": c[0], "y": c[1], "z": c[2]}, "extents": {"x": e[0], "y": e[1], "z": e[2]}}, "components": []})
}

fn projectile(name: &str, dmg_list: &[(&str, f32)], props: &str, extra: Value) -> Value {
    let mut p = json!({"$name": name, "damageTypes": dmg(dmg_list), "damageProperties": format!("DamageProperties:{props}"),
        "remainInWorld": true, "doHitEffects": true, "playDefaultHitEffects": true, "initialDistance": 0.0,
        "penetrationPower": 0.5, "waterIntegrityLoss": 0.1, "clientEffectData": {"UseCustomEffect": false}});
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

fn ammo_mod(object: &str, types: &str, velocity: f32, spread: f32, category: &str) -> Value {
    json!({"$type": "ItemModProjectile", "ammoType": types, "numProjectiles": 1, "projectileObject": object,
           "projectileVelocity": velocity, "projectileVelocitySpread": 0.0, "projectileSpread": spread,
           "barrelConditionLoss": 0.0, "category": category})
}

fn item(id: i32, name: &str, stack: i32, cond: Option<f32>, comps: Vec<Value>, projectile: Value) -> Value {
    json!({"itemid": id, "shortname": name, "stackable": stack, "flags": "0", "itemType": "Generic",
           "category": "Weapon", "condition": {"enabled": cond.is_some(), "max": cond.unwrap_or(0.0)},
           "components": comps, "projectile": projectile})
}

fn held(path: &str) -> Value {
    json!({"$type": "ItemModEntity", "entityPrefab": path})
}

fn items(arrow_break: f32) -> Vec<Value> {
    let rock = "assets/prefabs/weapons/rock/rock.entity.prefab";
    vec![
        item(BOW, "bow.hunting", 1, Some(50.0), vec![held(BOW_PATH)], Value::Null),
        item(COMPOUND, "bow.compound", 1, Some(100.0), vec![held(COMPOUND_PATH)], Value::Null),
        item(ARROW, "arrow.wooden", 64, None,
            vec![ammo_mod("assets/prefabs/ammo/arrow/arrow_wooden.prefab", "BOW_ARROW", 50.0, 0.0, "arrow")],
            projectile("arrow_wooden", &[("Arrow", 50.0)], "Damage.Arrow", json!({"breakProbability": arrow_break,
                "conditionLoss": 0.0, "stickProbability": 1.0, "damageDistances": {"x": 10.0, "y": 60.0},
                "damageMultipliers": {"x": 1.0, "y": 0.8}, "drag": 0.005, "gravityModifier": 0.75, "thickness": 0.1}))),
        item(ROCK, "rock", 1, Some(100.0),
            vec![held(rock), ammo_mod("assets/prefabs/weapons/rock/rock.projectile.prefab", "0", 18.0, 1.0, "bullet")],
            projectile("rock.projectile", &[("Blunt", 10.0)], "Damage.Throwable", json!({"breakProbability": 0.0,
                "conditionLoss": 0.04, "stickProbability": 0.0, "damageDistances": {"x": 10.0, "y": 40.0},
                "damageMultipliers": {"x": 1.0, "y": 0.8}, "drag": 0.8, "gravityModifier": 1.0, "thickness": 0.15}))),
        item(SPEAR, "spear.wooden", 1, Some(100.0),
            vec![held(SPEAR_PATH), ammo_mod("assets/prefabs/weapons/wooden spear/wooden_spear.projectile.prefab", "0", 25.0, 1.0, "bullet")],
            projectile("wooden_spear.projectile", &[("Arrow", 40.0)], "Damage.Throwable", json!({"breakProbability": 0.0,
                "conditionLoss": 0.04, "stickProbability": 1.0, "damageDistances": {"x": 10.0, "y": 40.0},
                "damageMultipliers": {"x": 1.0, "y": 0.8}, "drag": 0.1, "gravityModifier": 2.0, "thickness": 0.2}))),
        item(SATCHEL, "explosive.satchel", 10, None, vec![held(SATCHEL_HELD)], Value::Null),
        item(SILENCER, "weapon.mod.silencer", 1, Some(100.0), vec![held(SILENCER_PATH)], Value::Null),
        item(C4, "explosive.timed", 10, None, vec![held(C4_HELD)], Value::Null),
        item(LAUNCHER, "rocket.launcher", 1, Some(100.0), vec![held(LAUNCHER_PATH)], Value::Null),
        item(ROCKET_AMMO, "ammo.rocket.basic", 3, None,
            vec![ammo_mod(ROCKET_PATH, "ROCKET", 100.0, 0.0, "rocket")], Value::Null),
    ]
}

/// Adds the weapons records to truth `files` (`truth::FILES` order); `arrow_break` is the
/// arrow's `breakProbability` (vanilla 0.1; tests pin 0 or 1 to take one branch).
pub fn patch_truth_with(files: &mut [String], arrow_break: f32) {
    let mut p: Value = serde_json::from_str(&files[0]).unwrap();
    for (k, v) in POOL {
        p["byName"][k] = json!(v);
    }
    files[0] = p.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.extend(entities());
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().extend([
        bounds(SATCHEL_DEPLOYED, [0.0097, 0.0275, 0.0526], [0.1157, 0.1722, 0.0793]),
        bounds(C4_DEPLOYED, [-0.0003, 0.0048, 0.039], [0.1087, 0.0985, 0.0578]),
        bounds(ROCKET, [0.0018, 0.0328, -0.2901], [0.0613, 0.0611, 0.3241]),
        bounds(3_255_145_925, [0.0, 0.0, 0.0], [0.1, 0.1, 0.1]),
    ]);
    files[2] = c.to_string();
    let mut it: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    it.retain(|i| i["itemid"] != ROCK);
    it.extend(items(arrow_break));
    files[3] = Value::Array(it).to_string();
}

/// [`patch_truth_with`] at vanilla's arrow break chance.
pub fn patch_truth(files: &mut [String]) {
    patch_truth_with(files, 0.1);
}

/// 26139947's Damage.Arrow / Damage.Throwable (head ×1.5, else Damage.Default) added to the
/// damage fixture's combat data.
pub fn combat() -> String {
    let mut c: Value = serde_json::from_str(COMBAT).unwrap();
    for name in ["Damage.Arrow", "Damage.Throwable"] {
        c["damageProperties"].as_array_mut().unwrap().push(
            json!({"name": name, "fallback": "Damage.Default", "bones": [{"area": 1, "damage": 1.5}]}),
        );
    }
    c.to_string()
}

/// placebake `--weapons-out` for 26139947's satchel, C4 and rocket (explosives.json): the
/// rocket's ServerProjectile (speed 18, gravity × 0.25), the charges' rigidbodies (no drag) with
/// half their box colliders' smallest side.
pub fn insert_bodies(world: &mut bevy_ecs::world::World) {
    use crate::weapons::data::{BodyDef, ServerProjectileDef};
    let mut c = world.get_resource_or_init::<crate::combat::data::CombatData>();
    c.layers = crate::truth::layers::parse(&crate::testing::synthetic::layers()).ok();
    let charge = |radius| BodyDef {
        radius,
        ..Default::default()
    };
    c.explosives.insert(SATCHEL_DEPLOYED, charge(0.0695));
    c.explosives.insert(C4_DEPLOYED, charge(0.0446));
    let rocket = ServerProjectileDef {
        speed: 18.0,
        gravity_modifier: 0.25,
        ..Default::default()
    };
    c.explosives.insert(ROCKET, BodyDef {
        server_projectile: Some(rocket),
        ..Default::default()
    });
}

/// The damage fixture's two players on the weapons content.
pub fn fight(arrow_break: f32) -> Fight {
    let mut files = truth_files();
    patch_truth_with(&mut files, arrow_break);
    let content = Content {
        truth: crate::truth::parse(&files).unwrap(),
        ..Default::default()
    };
    let mut f = Fight::with_combat(content, &combat());
    insert_bodies(f.h.sim.world_mut());
    f
}

/// Gives A `amount` of `itemid` (belt or main) and returns (item uid, held entity id).
pub fn give_a(f: &mut Fight, itemid: i32, amount: i32, belt: bool) -> (u64, u64) {
    let p = super::damage_fixture::player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let it = crate::gather::give::create(w, itemid, amount).unwrap();
    let ids = (it.uid, it.held_entity);
    let slot = if belt { BELT } else { MAIN };
    crate::gather::give::place(w, p, it, |c, d, i| c.give(d, i, Some(slot))).unwrap();
    ids
}

/// A's ticks hold `item` from now; `secs` pass (the deploy delay).
pub fn hold(f: &mut Fight, item: u64, secs: f32) {
    f.a_item = item;
    f.wait(secs);
}

/// A tick from both, then A sends `name(args)` on `entity`.
pub fn rpc(f: &mut Fight, entity: u64, name: u32, args: Vec<u8>) -> Vec<NetCommand> {
    let mut out = f.wait(0.0);
    let msg = RpcMessage {
        entity,
        name_id: name,
        args,
    };
    out.extend(f.h.send(1, msg.encode().unwrap()));
    out
}
