//! The turrets vectors' engine (see `turrets`' module doc): the clock, the inventory model, the
//! trigger occupants and the sight answer.

use std::collections::{BTreeSet, HashSet};

use rsf_vectors::{Call, Node, Trace, Vector};
use serde_json::{Map, Value};

use super::oracle::{Oracle, UNRECORDED};
use crate::env::Env;
use crate::rng::UnityRandom;
use crate::turrets::auto::AutoTurretEnv;
use crate::turrets::flame::FlameEnv;
use crate::turrets::gun_trap::GunTrapEnv;
use crate::turrets::{Hit, HitEntity, Occupant, SIGHT_MASK, TurretEnv};

pub fn f32_at(x: &Value) -> Option<f32> {
    x.as_str()?.strip_prefix("0x").and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

pub fn f32_of(n: &Node, k: &str) -> Option<f32> {
    n.v.get(k).and_then(f32_at)
}

pub fn vec3(x: Option<&Value>) -> Option<[f32; 3]> {
    let a = x?.as_array()?;
    Some([f32_at(a.first()?)?, f32_at(a.get(1)?)?, f32_at(a.get(2)?)?])
}

fn skip(what: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{what}"))
}

/// One `inventory.itemList` entry.
#[derive(Debug, Clone)]
pub struct Item {
    pub uid: Value,
    pub itemid: i32,
    pub amount: i32,
    pub position: i32,
}

pub struct TurretOracle<'a> {
    o: Oracle<'a>,
    v: &'a Vector,
    id: u64,
    items: Vec<Item>,
    inv: Option<BTreeSet<String>>,
    rng: UnityRandom,
    inventory_killed: bool,
}

impl<'a> TurretOracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>, id: u64) -> Result<Self, String> {
        let n = v.pre.node(id).ok_or("no this node")?;
        let post_priv = v.post.node(id).and_then(|p| p.v.get("_cachedPriv"));
        if [n.v.get("_cachedPriv"), post_priv].into_iter().flatten().any(|p| !p.is_null()) {
            return Err("a cached privilege: privilege auth not modelled".into());
        }
        let rng = UnityRandom { s: v.pre.rng.map_or([0; 4], |s| s.map(|x| x as u32)) };
        Ok(Self { o: Oracle::new(v, probed), v, id, items: super::turrets::items_of(n), inv: n.inv.as_ref().map(|i| i.iter().cloned().collect()), rng, inventory_killed: false })
    }

    fn this(&self) -> &'a Node {
        self.v.pre.node(self.id).unwrap_or_else(|| skip("this node"))
    }

    /// The recorded `CheckTrigger` return this call reaches: the vector's own, else its direct
    /// callee's; under a `RunJob` (two deep) the turret's `Reserved4` after (a true CheckTrigger
    /// always sets it: both think only check with ammo or fuel).
    fn sight(&self) -> bool {
        let own = self.v.f.ends_with(".CheckTrigger").then_some(self.v.ret.as_ref()).flatten();
        let callee = || self.v.calls.iter().find(|c| c.f.ends_with(".CheckTrigger")).and_then(|c| c.ret.as_ref());
        if let Some(b) = own.or_else(callee).and_then(Value::as_bool) {
            return b;
        }
        if !self.v.f.ends_with(".RunJob") {
            skip("CheckTrigger's return");
        }
        let flags = |n: Option<&Node>| n.and_then(|n| n.v.get("flags")).and_then(Value::as_i64);
        let after = flags(self.v.post.node(self.id)).or_else(|| flags(self.v.pre.node(self.id))).unwrap_or(0);
        after & i64::from(crate::turrets::TRIGGERED) != 0
    }

    /// The inventory lists after (null once `base.DoServerDestroy` killed the container).
    pub fn items_into(&self, m: &mut Map<String, Value>) {
        let col = |f: &dyn Fn(&Item) -> Value| if self.inventory_killed { Value::Null } else { Value::Array(self.items.iter().map(f).collect()) };
        m.insert("inventory.itemList.*.uid".into(), col(&|i| i.uid.clone()));
        m.insert("inventory.itemList.*.info.itemid".into(), col(&|i| i.itemid.into()));
        m.insert("inventory.itemList.*.amount".into(), col(&|i| i.amount.into()));
        m.insert("inventory.itemList.*.position".into(), col(&|i| i.position.into()));
    }

    fn use_at(&mut self, index: usize, n: i32) {
        let Some(it) = self.items.get_mut(index) else { return };
        it.amount -= n;
        if it.amount <= 0 {
            self.items.remove(index);
        }
    }

    /// (traced callees, invokes when recorded, `Random.state`)
    pub fn finish(self) -> (Vec<Call>, Option<Vec<String>>, [i64; 4]) {
        (self.o.trace.calls, self.inv.map(|i| i.into_iter().collect()), self.rng.s.map(i64::from))
    }
}

impl Env for TurretOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        skip("BasePlayer.CanBuild")
    }

    fn id_in_use(&mut self, id: &str) -> bool {
        self.o.id_in_use(id)
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl TurretEnv for TurretOracle<'_> {
    fn realtime(&mut self) -> f32 {
        self.v.pre.clk.as_ref().and_then(|c| f32_at(&c.1)).unwrap_or_else(|| skip("clock"))
    }

    fn trigger_contents(&mut self, _turret: u64) -> Option<Vec<Option<Occupant>>> {
        let ids = self.this().v.get("trigger.entityContents")?.as_array()?.clone();
        let occupant = |id: u64| {
            let n = self.v.pre.node(id)?;
            let sleeping = n.v.get("IsSleeping()")?.as_bool()?;
            Some(Occupant {
                id,
                sleeping,
                alive: n.v.get("IsAlive()").and_then(Value::as_bool).unwrap_or(false),
                pos: vec3(n.v.get("transform.position"))?,
                eyes: vec3(n.v.get("eyes.position"))?,
            })
        };
        Some(ids.iter().map(|x| x.as_u64().and_then(occupant)).collect())
    }

    fn privilege_destroyed(&mut self, _privilege: u64) -> bool {
        skip("privilege")
    }

    fn get_privilege(&mut self, _turret: u64) -> Option<u64> {
        None
    }

    fn privilege_authed(&mut self, _privilege: u64, _player: u64) -> bool {
        skip("privilege")
    }

    fn trace_all(&mut self, _origin: [f32; 3], _dir: [f32; 3], _radius: f32, _max: f32, mask: i32) -> Vec<Hit> {
        if mask != SIGHT_MASK || !self.sight() {
            return Vec::new();
        }
        let entity = Some(HitEntity { id: self.id, blocks_projectiles: true, combat: true, flesh: false });
        vec![Hit { entity, point: [0.0; 3], normal: [0.0; 3], distance: 0.0 }]
    }

    fn eye_position(&mut self, _turret: u64) -> [f32; 3] {
        vec3(self.this().v.get("eyeTransform.position")).unwrap_or_else(|| skip("eyeTransform.position"))
    }

    fn position(&mut self, _turret: u64) -> [f32; 3] {
        vec3(self.this().v.get("transform.position")).unwrap_or_else(|| skip("transform.position"))
    }

    fn flags_changed(&mut self, _turret: u64, _old: i32, _flags: i32) {}

    fn send_network_update_immediate(&mut self, _turret: u64) {}

    fn run_effect(&mut self, _path: &str, _pos: [f32; 3], _normal: [f32; 3]) {}

    fn queue_should_add(&mut self, _turret: u64) -> bool {
        !self.this().v.get("IsDestroyed").and_then(Value::as_bool).unwrap_or(false)
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }

    fn random_range_int(&mut self, min: i32, max: i32) -> i32 {
        self.rng.range_int(min, max)
    }
}

impl GunTrapEnv for TurretOracle<'_> {
    fn items(&mut self, _trap: u64) -> Vec<(i32, i32)> {
        self.items.iter().map(|i| (i.itemid, i.amount)).collect()
    }

    fn use_item(&mut self, _trap: u64, index: usize) {
        self.use_at(index, 1);
    }

    fn base_server_init(&mut self, _trap: u64) {}

    fn base_do_server_destroy(&mut self, _trap: u64) {
        self.inventory_killed = true;
    }

    fn scan_queue_add(&mut self, _trap: u64) {}

    fn scan_queue_remove(&mut self, _trap: u64) {}

    fn run_effect_on(&mut self, _path: &str, _trap: u64, _bone: u32) {}

    fn muzzle(&mut self, _trap: u64) -> ([f32; 3], [f32; 3]) {
        let n = self.this();
        (vec3(n.v.get("muzzlePos.position")).unwrap_or_default(), vec3(n.v.get("muzzlePos.forward")).unwrap_or_default())
    }

    fn aim_cone_direction(&mut self, _cone: f32, forward: [f32; 3]) -> [f32; 3] {
        forward
    }

    fn rpc_fire_gun(&mut self, _trap: u64, _end: [f32; 3]) {}

    fn attack(&mut self, _trap: u64, _target: u64, _damage_type: i32, _amount: f32, _point: [f32; 3]) {}

    fn impact_effect(&mut self, _point: [f32; 3], _normal: [f32; 3]) {}
}

impl FlameEnv for TurretOracle<'_> {
    fn fuel_slot(&mut self, _turret: u64) -> Option<i32> {
        self.items.iter().find(|i| i.position == 0).map(|i| i.amount)
    }

    fn use_fuel_item(&mut self, _turret: u64, n: i32) {
        if let Some(i) = self.items.iter().position(|i| i.position == 0) {
            self.use_at(i, n);
        }
    }

    fn queue_add(&mut self, _turret: u64) {}

    fn base_server_init(&mut self, _turret: u64) {}

    fn invoke_repeating_movement(&mut self, _turret: u64, _delay: f32, _repeat: f32) {
        if let Some(inv) = &mut self.inv {
            inv.insert("MovementUpdate".into());
        }
    }

    fn aim_direction(&mut self, _turret: u64, _aim: [f32; 3]) -> [f32; 3] {
        [0.0, 0.0, 1.0]
    }

    fn sphere_cast(&mut self, _origin: [f32; 3], _dir: [f32; 3], _radius: f32, _max: f32, _mask: i32) -> Option<([f32; 3], f32)> {
        None
    }

    fn radius_damage(&mut self, _turret: u64, _pos: [f32; 3], _radii: (f32, f32), _damage: &[(i32, f32)], _mask: i32, _los: bool) {}

    fn spawn_fireball(&mut self, _turret: u64, _path: &str, _pos: [f32; 3]) {}
}

impl AutoTurretEnv for TurretOracle<'_> {
    fn send_network_update(&mut self, _turret: u64) {}

    fn base_post_server_load(&mut self, _turret: u64) {}

    fn reload(&mut self, _turret: u64) {}

    fn post_server_load_interference(&mut self, _turret: u64) {}
}
