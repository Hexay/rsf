use super::flame::{FlameDef, FlameEnv, FlameTurret, movement_update, server_think};
use super::gun_trap::{GunTrap, GunTrapDef, GunTrapEnv, fire_bullet};
use super::{Hit, HitEntity, Occupant, TRIGGERED, TurretEnv};
use crate::env::Env;

#[derive(Default)]
struct T {
    now: f32,
    contents: Option<Vec<Option<Occupant>>>,
    authed: bool,
    hits: Vec<Hit>,
    fuel: Option<i32>,
    used_fuel: i32,
    items: Vec<(i32, i32)>,
    log: Vec<String>,
    ints: Vec<i32>,
}

impl Env for T {
    fn can_build(&mut self, _: u64) -> bool {
        false
    }
}

impl TurretEnv for T {
    fn realtime(&mut self) -> f32 {
        self.now
    }
    fn trigger_contents(&mut self, _: u64) -> Option<Vec<Option<Occupant>>> {
        self.contents.clone()
    }
    fn privilege_destroyed(&mut self, _: u64) -> bool {
        false
    }
    fn get_privilege(&mut self, _: u64) -> Option<u64> {
        Some(50)
    }
    fn privilege_authed(&mut self, _: u64, _: u64) -> bool {
        self.authed
    }
    fn trace_all(&mut self, _: [f32; 3], _: [f32; 3], _: f32, _: f32, _: i32) -> Vec<Hit> {
        self.hits.clone()
    }
    fn eye_position(&mut self, _: u64) -> [f32; 3] {
        [0.0, 1.0, 0.0]
    }
    fn position(&mut self, _: u64) -> [f32; 3] {
        [0.0; 3]
    }
    fn flags_changed(&mut self, _: u64, old: i32, new: i32) {
        self.log.push(format!("flags {old}->{new}"));
    }
    fn send_network_update_immediate(&mut self, _: u64) {
        self.log.push("immediate".into());
    }
    fn run_effect(&mut self, p: &str, _: [f32; 3], _: [f32; 3]) {
        self.log.push(format!("effect {p}"));
    }
    fn queue_should_add(&mut self, _: u64) -> bool {
        true
    }
    fn random_range(&mut self, a: f32, _: f32) -> f32 {
        a
    }
    fn random_range_int(&mut self, a: i32, _: i32) -> i32 {
        self.ints.pop().unwrap_or(a)
    }
}

impl FlameEnv for T {
    fn fuel_slot(&mut self, _: u64) -> Option<i32> {
        self.fuel
    }
    fn use_fuel_item(&mut self, _: u64, n: i32) {
        self.used_fuel += n;
    }
    fn queue_add(&mut self, _: u64) {}
    fn base_server_init(&mut self, _: u64) {}
    fn invoke_repeating_movement(&mut self, _: u64, _: f32, _: f32) {}
    fn aim_direction(&mut self, _: u64, _: [f32; 3]) -> [f32; 3] {
        [0.0, 0.0, 1.0]
    }
    fn sphere_cast(&mut self, _: [f32; 3], _: [f32; 3], _: f32, _: f32, _: i32) -> Option<([f32; 3], f32)> {
        None
    }
    fn radius_damage(&mut self, _: u64, pos: [f32; 3], _: (f32, f32), d: &[(i32, f32)], _: i32, _: bool) {
        self.log.push(format!("damage {:?} {}", pos, d[0].1));
    }
    fn spawn_fireball(&mut self, _: u64, _: &str, pos: [f32; 3]) {
        self.log.push(format!("fireball {pos:?}"));
    }
}

impl GunTrapEnv for T {
    fn items(&mut self, _: u64) -> Vec<(i32, i32)> {
        self.items.clone()
    }
    fn use_item(&mut self, _: u64, _: usize) {}
    fn base_server_init(&mut self, _: u64) {}
    fn base_do_server_destroy(&mut self, _: u64) {}
    fn scan_queue_add(&mut self, _: u64) {}
    fn scan_queue_remove(&mut self, _: u64) {}
    fn run_effect_on(&mut self, _: &str, _: u64, _: u32) {}
    fn muzzle(&mut self, _: u64) -> ([f32; 3], [f32; 3]) {
        ([0.0; 3], [0.0, 0.0, 1.0])
    }
    fn aim_cone_direction(&mut self, _: f32, f: [f32; 3]) -> [f32; 3] {
        f
    }
    fn rpc_fire_gun(&mut self, _: u64, _: [f32; 3]) {}
    fn attack(&mut self, _: u64, target: u64, _: i32, amount: f32, _: [f32; 3]) {
        self.log.push(format!("attack {target} {amount}"));
    }
    fn impact_effect(&mut self, _: [f32; 3], n: [f32; 3]) {
        self.log.push(format!("impact {n:?}"));
    }
}

fn player(id: u64) -> Occupant {
    Occupant { id, sleeping: false, alive: true, pos: [0.0, 0.0, 3.0], eyes: [0.0, 1.5, 3.0] }
}

fn hit(id: Option<u64>, blocks: bool) -> Hit {
    let entity = id.map(|id| HitEntity { id, blocks_projectiles: blocks, combat: true, flesh: id == 7 });
    Hit { entity, point: [0.0; 3], normal: [0.0, 0.0, 1.0], distance: 1.0 }
}

#[test]
fn sweep_reverses_at_arc() {
    let mut env = T { now: 2.0, ..T::default() };
    let mut t = FlameTurret::new(1, FlameDef::default());
    t.last_movement_update = 1.0;
    movement_update(&mut env, &mut t);
    assert_eq!((t.aim_dir[1], t.turn_dir), (45.0, -1));
}

#[test]
fn flame_triggers_on_seen_player_and_flames() {
    let mut env = T { now: 10.0, fuel: Some(5), contents: Some(vec![None, Some(player(7))]), ..T::default() };
    env.hits = vec![hit(Some(1), true)];
    let mut t = FlameTurret::new(1, FlameDef { damage_per_sec: vec![(5, 10.0)], ..FlameDef::default() });
    t.last_server_think = 9.5;
    server_think(&mut env, &mut t);
    assert!(t.is_triggered());
    assert_eq!(t.triggered_time, 10.0);
    assert_eq!(env.used_fuel, 0, "half a unit pending");
    assert_eq!(t.pending_fuel, 0.5);
    assert_eq!(env.log[..3], ["flags 0->1024".to_owned(), "effect ".into(), "immediate".into()]);
    assert_eq!(env.log[3], "damage [0.0, 1.0, 6.9] 5");
    assert_eq!(env.log.last().map(String::as_str), Some("fireball [0.0, 1.0, 2.55]"), "no hit: range × Range(0.4, 1), 0.25 back");
}

#[test]
fn flame_authed_player_ignored() {
    let mut env = T { now: 10.0, fuel: Some(5), contents: Some(vec![Some(player(7))]), authed: true, ..T::default() };
    env.hits = vec![hit(Some(1), true)];
    let mut t = FlameTurret::new(1, FlameDef::default());
    server_think(&mut env, &mut t);
    assert_eq!(t.flags & TRIGGERED, 0);
    assert_eq!(t.privilege.privilege, Some(50));
    assert_eq!(t.next_trigger_check_time, 10.5);
}

#[test]
fn bullet_passes_non_blockers_skips_self() {
    let hits = vec![hit(Some(3), false), hit(Some(9), false), hit(Some(7), true), hit(Some(8), true)];
    let mut env = T { hits, ..T::default() };
    let t = GunTrap { id: 3, def: GunTrapDef::default(), ..GunTrap::default() };
    fire_bullet(&mut env, &t);
    assert_eq!(env.log, ["attack 9 10", "attack 7 10", "impact [-0.0, -0.0, -1.0]"]);
}
