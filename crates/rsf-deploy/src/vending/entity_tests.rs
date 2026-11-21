use super::*;

#[derive(Default)]
struct T {
    player: bool,
    brain: bool,
    fire: bool,
    invalidate: bool,
    log: Vec<String>,
}

impl Env for T {
    fn can_build(&mut self, _: u64) -> bool {
        false
    }
}

impl EntityEnv for T {
    fn position(&mut self, _: u64) -> [f32; 3] {
        [1.0, 2.5, -3.126]
    }
    fn grid_move(&mut self, grid: Grid, ent: u64, x: f32, z: f32) {
        self.log.push(format!("{grid:?} {ent} {x} {z}"));
    }
    fn is_player(&mut self, _: u64) -> bool {
        self.player
    }
    fn has_brain(&mut self, _: u64) -> bool {
        self.brain
    }
    fn move_player(&mut self, ent: u64) {
        self.log.push(format!("player {ent}"));
    }
    fn is_on_fire(&mut self, _: u64) -> bool {
        self.fire
    }
    fn should_invalidate_cache(&mut self, _: u64, id: u8) -> bool {
        self.invalidate && id == 1
    }
    fn invalidate_network_cache(&mut self, ent: u64) {
        self.log.push(format!("invalidate {ent}"));
    }
    fn describe(&mut self, ent: u64) -> String {
        format!("box[{ent}]")
    }
    fn log(&mut self, msg: &str) {
        self.log.push(msg.into());
    }
    fn kill(&mut self, ent: u64) {
        self.log.push(format!("kill {ent}"));
    }
    fn wear_item_check(&mut self, _: u64, _: u64, adjust: bool, slot: i32) -> bool {
        adjust && slot == 7
    }
}

#[test]
fn tree_move_goes_main_then_player_then_brain() {
    let mut env = T { player: true, brain: true, ..T::default() };
    tree_move(&mut env, 4);
    assert_eq!(env.log, ["Entities 4 1 -3.126", "player 4", "Brains 4 1 -3.126"]);
    let mut env = T::default();
    tree_move(&mut env, 4);
    assert_eq!(env.log, ["Entities 4 1 -3.126"]);
}

#[test]
fn fire_move_only_when_burning() {
    let mut env = T::default();
    fire_move(&mut env, 2);
    assert!(env.log.is_empty());
    env.fire = true;
    fire_move(&mut env, 2);
    assert_eq!(env.log, ["Fires 2 1 -3.126"]);
}

#[test]
fn handle_cache_and_header() {
    let mut env = T { invalidate: true, ..T::default() };
    handle_cache(&mut env, 3, 0);
    handle_cache(&mut env, 3, 1);
    assert_eq!(env.log, ["invalidate 3"]);
    assert_eq!(sync_var_net_start(0x0102, 5), [167, 2, 1, 0, 0, 0, 0, 0, 0, 5]);
}

#[test]
fn invalid_position_logs_and_kills() {
    let mut env = T::default();
    on_invalid_position(&mut env, 9);
    assert_eq!(env.log, ["Invalid Position: box[9] (1.00, 2.50, -3.13) (destroying)", "kill 9"]);
}

#[test]
fn can_wear_item_is_the_check_result() {
    let mut env = T::default();
    assert!(can_wear_item(&mut env, 1, 2, true, 7));
    assert!(!can_wear_item(&mut env, 1, 2, false, 7));
}
