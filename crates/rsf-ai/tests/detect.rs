//! SenseComponent.TickFoodDetection / FindFood / IgnoreFood (SenseComponent.cs:1185-1245).

use rsf_ai::hazards::{FoodManager, HazardEnv};
use rsf_ai::math::V3;
use rsf_ai::sense::detect::{Detect, DetectEnv};
use rsf_ai::senses::{Facts, Senses, Team};
use rsf_ai::vision::{Body, Me, SightWorld};

#[derive(Default)]
struct Env {
    pos: Vec<(u64, V3)>,
    awake: Vec<u64>,
    off_mesh: Vec<u64>,
    wolf_kills: Vec<u64>,
    gone: Vec<u64>,
}

impl Env {
    fn p(&self, id: u64) -> V3 {
        self.pos.iter().find(|e| e.0 == id).map_or([0.0; 3], |e| e.1)
    }
}

impl SightWorld for Env {
    fn facts(&self, _: u64) -> Option<Facts> {
        None
    }
    fn body(&self, _: u64) -> Option<Body> {
        None
    }
    fn line_occluded(&mut self, _: V3, _: V3) -> bool {
        false
    }
    fn smoke_between(&self, _: V3, _: V3) -> bool {
        false
    }
}

impl HazardEnv for Env {
    fn now(&self) -> f64 {
        0.0
    }
    fn draw_range(&mut self, _: &'static str, min: f32, _: f32) -> f32 {
        min
    }
    fn is_valid(&mut self, id: u64) -> bool {
        !self.gone.contains(&id)
    }
    fn position(&mut self, id: u64) -> V3 {
        self.p(id)
    }
    fn has_on_fire_flag(&mut self, _: u64) -> bool {
        false
    }
    fn is_open_flame_oven_on(&mut self, _: u64) -> bool {
        false
    }
    fn log_issues(&self) -> bool {
        false
    }
    fn log_warning(&mut self, _: String) {}
    fn dropped_item_is_meat(&mut self, _: u64) -> Option<bool> {
        None
    }
    fn is_corpse(&mut self, _: u64) -> bool {
        true
    }
}

impl DetectEnv for Env {
    fn destroyed(&mut self, _: u64) -> bool {
        false
    }
    fn food_immobile(&mut self, id: u64) -> bool {
        !self.awake.contains(&id)
    }
    fn corpse_source_team(&mut self, id: u64) -> Option<String> {
        self.wolf_kills.contains(&id).then(|| "wolf".to_owned())
    }
    fn on_navmesh(&mut self, p: V3) -> bool {
        !self.off_mesh.iter().any(|&id| self.p(id) == p)
    }
    fn log_error(&mut self, _: String) {}
}

fn wolf() -> Senses {
    Senses { team: Some(Team { name: "wolf".into(), ..Team::default() }), ..Senses::default() }
}

fn setup(foods: &[(u64, V3)]) -> (Env, FoodManager) {
    let mut env = Env { pos: foods.to_vec(), ..Env::default() };
    let mut g = FoodManager::default();
    for &(id, _) in foods {
        assert!(g.add(&mut env, id, ""));
    }
    (env, g)
}

#[test]
fn the_nearest_immobile_reachable_foreign_corpse_in_range_is_found() {
    let foods = [(1, [3.0, 0.0, 0.0]), (2, [1.0, 0.0, 0.0]), (3, [2.0, 0.0, 0.0]), (4, [2.5, 0.0, 0.0]), (5, [2.6, 0.0, 0.0]), (6, [31.0, 0.0, 0.0])];
    let (mut env, g) = setup(&foods);
    env.awake = vec![2];
    env.wolf_kills = vec![3];
    env.off_mesh = vec![4];
    let me = Me::new(9, [0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3], [0.0; 3], [1.0; 3]);
    let senses = wolf();
    let mut d = Detect { food_range: 30.0, ..Detect::default() };
    d.ignore_food(5);
    d.tick_food_detection(&senses, &mut env, &me, &g);
    assert_eq!(d.nearest_food, Some(1), "2 rolls, 3 is a wolf's kill, 4 is off the navmesh, 5 ignored, 6 out of range");
    assert_eq!(d.find_food(&mut env, &g), Some(1));
    d.ignore_food(1);
    assert_eq!(d.find_food(&mut env, &g), None, "IgnoreFood drops the nearest");
    env.gone = vec![5];
    d.tick_food_detection(&senses, &mut env, &me, &g);
    assert_eq!(d.ignored_food, vec![1], "a vanished ignored food is forgotten");
    let mut off = Detect { food_range: -1.0, nearest_food: Some(1), ..Detect::default() };
    off.tick_food_detection(&senses, &mut env, &me, &g);
    assert_eq!(off.nearest_food, None, "no range: cleared, nothing searched");
}
