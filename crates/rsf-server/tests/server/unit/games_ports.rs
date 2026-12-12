//! Unit tests of the round-5 games breadth ports: `deployable::games::{pool_*, card_*, spinner_port, darts_port}`.

use rsf_server::deployable::games::card_data_port::{CardPlayerData, CardPlayerState, CardTableEnv};
use rsf_server::deployable::games::card_deck_port::{StackOfCards, card_index, get_card, get_card_by_index, hand_to_string};
use rsf_server::deployable::games::card_texas_port::{TexasHoldEm, inputs_to_list, poker_input};
use rsf_server::deployable::games::pool_data_port::{Ball, EngineEvent, V2, deterministic_exp, v2};
use rsf_server::deployable::games::pool_game_port::PoolTableGameController;
use rsf_server::deployable::games::pool_physics_port::Engine;
use rsf_server::deployable::games::pool_rules_port::{BallGroup, GameState, Phrase, PoolOwner, PoolRpc, ToastStyle};
use rsf_server::deployable::games::pool_layout_port::{build_starting_layout, setup_table};
use rsf_server::deployable::games::pool_table_port::PooltableParams;
use rsf_server::deployable::games::spinner_port::{SpinnerWheelState, update};

#[derive(Default)]
struct Owner {
    rpcs: Vec<PoolRpc>,
    immediate: u32,
}

impl PoolOwner for Owner {
    fn show_tooltips(&self) -> bool {
        false
    }
    fn debug_pool(&self) -> bool {
        false
    }
    fn net_id(&self) -> Option<u64> {
        None
    }
    fn display_name(&self, _: u64) -> Option<String> {
        None
    }
    fn show_toast(&mut self, _: u64, _: ToastStyle, _: Phrase, _: &[String]) {}
    fn client_rpc(&mut self, rpc: PoolRpc) {
        self.rpcs.push(rpc);
    }
    fn send_network_update(&mut self) {}
    fn send_network_update_immediate(&mut self) {
        self.immediate += 1;
    }
    fn play_win_effect(&mut self) {}
    fn log(&mut self, _: String) {}
    fn cue_ball_start_position(&self) -> V2 {
        v2(-0.545, 0.0)
    }
}

fn params() -> PooltableParams {
    // a small synthetic table, not pooltable.deployed's: the assertions below are its geometry
    PooltableParams { ball_radius: 0.028, table_width: 1.2, table_height: 0.6, pocket_radius: 0.045, mouth_width: 0.08, cue_ball_start_x: -0.545, ..Default::default() }
}

fn racked_engine() -> Engine {
    let p = params();
    let mut e = Engine::new();
    setup_table(&mut e, &p);
    for (id, position) in build_starting_layout(&p) {
        e.add_ball(Ball { id, position, velocity: V2::ZERO, radius: p.ball_radius, is_kinematic: false });
    }
    e
}

#[test]
fn rack_layout_has_cue_and_apex() {
    let l = build_starting_layout(&params());
    assert_eq!(l.len(), 16);
    assert_eq!(l[0], (0, v2(-0.545, 0.0)));
    assert_eq!(l[1], (1, v2(0.4, 0.0)));
    assert!(l[8].1.x > 0.4 && l[8].1.y == 0.0, "eight ball centred in row 3");
    assert_eq!(deterministic_exp(0.0), 1.0);
}

#[test]
fn break_shot_collides_and_stops() {
    let mut e = racked_engine();
    assert_eq!(e.walls.len(), 6);
    assert_eq!(e.pockets.len(), 6);
    assert!(!e.has_moving_balls());
    e.apply_force(0, v2(6.0, 0.0));
    assert!(e.has_moving_balls());
    let mut collisions = 0;
    let mut on = |e: &mut Engine, ev: EngineEvent| match ev {
        EngineEvent::BallCollision(..) => collisions += 1,
        EngineEvent::BallPocketed(id) => e.set_ball_is_kinematic(id, true),
        EngineEvent::WallCollision(..) => {}
    };
    for _ in 0..64 * 30 {
        e.tick(1.0 / 64.0, &mut on);
    }
    assert!(collisions > 0);
    assert!(!e.has_moving_balls());
}

#[test]
fn ball_in_pocket_reports_once_per_pocket() {
    let mut e = racked_engine();
    e.set_ball_position(5, v2(-0.6, -0.3));
    let mut pocketed = Vec::new();
    e.tick(1.0 / 64.0, &mut |e: &mut Engine, ev| {
        if let EngineEvent::BallPocketed(id) = ev {
            pocketed.push(id);
            e.set_ball_is_kinematic(id, true);
        }
    });
    assert_eq!(pocketed, vec![5]);
    assert!(e.get_ball(5).is_kinematic);
}

#[test]
fn raycast_hits_cue_ball_first() {
    let e = racked_engine();
    let Some(hit) = e.raycast(v2(-0.59, 0.0), v2(1.0, 0.0), 5.0, -1, true, true) else { panic!("no hit") };
    assert_eq!(hit.ball_id, 0);
    assert!((hit.distance - (0.045 - 0.028)).abs() < 1e-4);
    let Some(wall) = e.raycast(v2(-0.59, 0.0), v2(-1.0, 0.0), 5.0, -1, true, true) else { panic!("no wall") };
    assert_eq!((wall.ball_id, wall.wall_index), (-1, 4));
}

#[test]
fn own_ball_keeps_turn_and_assigns_groups() {
    let mut o = Owner::default();
    let mut e = racked_engine();
    let mut gc = PoolTableGameController::new(&mut o);
    gc.start_new_game(&mut o, 7, false);
    assert_eq!(gc.state(), GameState::WaitingForPlayers);
    assert!(gc.add_second_player(&mut o, 9));
    assert_eq!(gc.current_player_id(), 7);
    gc.on_shot_fired(&mut o);
    assert_eq!((gc.state(), gc.shot_id()), (GameState::BallsMoving, 1));
    gc.on_ball_pocketed(&mut o, Some(&e), 3);
    gc.on_balls_stopped(&mut o, Some(&mut e));
    assert_eq!(gc.player_group(0), BallGroup::Solids);
    assert_eq!(gc.player_group(1), BallGroup::Stripes);
    assert_eq!(gc.current_player_id(), 7, "kept turn");
    assert!(o.rpcs.contains(&PoolRpc::ClientOnGroupsAssigned(1, 2)));
}

#[test]
fn scratch_respots_and_passes_turn() {
    let mut o = Owner::default();
    let mut e = racked_engine();
    e.set_ball_is_kinematic(0, true);
    let mut gc = PoolTableGameController::new(&mut o);
    gc.start_new_game(&mut o, 7, false);
    gc.add_second_player(&mut o, 9);
    gc.on_shot_fired(&mut o);
    gc.on_ball_pocketed(&mut o, Some(&e), 0);
    gc.on_balls_stopped(&mut o, Some(&mut e));
    assert_eq!(gc.current_player_id(), 9);
    assert!(!e.get_ball(0).is_kinematic);
    assert_eq!(e.get_ball(0).position, v2(-0.545, 0.0));
}

#[test]
fn early_eight_ball_loses() {
    let mut o = Owner::default();
    let mut e = racked_engine();
    let mut gc = PoolTableGameController::new(&mut o);
    gc.start_new_game(&mut o, 7, false);
    gc.add_second_player(&mut o, 9);
    gc.on_shot_fired(&mut o);
    gc.on_ball_pocketed(&mut o, Some(&e), 8);
    gc.on_balls_stopped(&mut o, Some(&mut e));
    assert_eq!(gc.state(), GameState::GameOver);
    assert!(o.rpcs.contains(&PoolRpc::ClientOnGameEnded(9)));
}

struct Seat;

impl CardTableEnv for Seat {
    fn storage_scrap(&self, _: i32, _: i32) -> Option<i32> {
        Some(150)
    }
    fn unscaled_time(&self) -> f32 {
        10.0
    }
    fn cancel_turn_timer(&mut self, _: i32) {}
}

#[test]
fn deck_and_card_indices() {
    let st = StackOfCards::new(1, &mut |_| 0);
    assert_eq!(st.cards.len(), 52);
    assert_eq!(card_index(Some(get_card(3, 12))), 51);
    assert_eq!(get_card_by_index(-1), None);
    assert_eq!(get_card_by_index(14), Some(get_card(1, 1)));
    assert_eq!(hand_to_string(&[Some(get_card(0, 12)), None]), "A\u{2660} 2\u{2660} ");
}

#[test]
fn card_player_lifecycle_and_save() {
    let mut env = Seat;
    let mut p = CardPlayerData::new(-932_201_673, 0, true);
    p.add_user(&env, 42);
    assert_eq!(p.state(), CardPlayerState::WantsToPlay);
    p.join_round();
    assert!(p.has_user_in_current_round());
    p.cards.push(Some(get_card(0, 0)));
    p.leave_current_round(&mut env, true, true);
    assert_eq!(p.state(), CardPlayerState::InGame);
    assert!(p.left_round_early());
    let mut sync = Default::default();
    p.save(&env, &mut sync);
    let rsf_proto::generated::protobuf::CardGame { players, .. } = sync;
    assert_eq!((players[0].userid, players[0].scrap, players[0].cards.clone()), (42, 150, vec![-1]));
    assert!(!p.has_been_idle_for(&env, 0));
}

#[test]
fn texas_inputs_and_last_action() {
    assert_eq!(inputs_to_list(poker_input::FOLD | poker_input::RAISE), vec![1, 0x10]);
    let mut t = TexasHoldEm::default();
    t.set_last_action(poker_input::CALL);
    t.set_last_action_value(5);
    t.clear_last_action();
    assert_eq!((t.last_action(), t.last_action_value()), (0, 0));
}

#[test]
fn spinner_slows_and_stops() {
    let mut s = SpinnerWheelState { velocity: 0.05, ..Default::default() };
    let t = update(&mut s, 720.0, 1.0);
    assert!(t.enable_child_colliders && t.send_network_update);
    assert_eq!(s.velocity, 0.0);
    assert_eq!(update(&mut s, 720.0, 1.0), Default::default());
}

#[test]
fn pooltable_params_read_prefab_fields() {
    let j = serde_json::json!({"ballRadius": 0.03, "tableWidth": 2.0, "runWalkClippingChecks": false,
        "walkAreaCheck": {"center": {"x": 0.0, "y": 0.1, "z": 0.24}, "extents": {"x": 0.3, "y": 0.65, "z": 0.22}}});
    let p = PooltableParams::from_fields(j.as_object().unwrap());
    assert_eq!((p.ball_radius, p.table_width, p.table_height, p.run_walk_clipping_checks), (0.03, 2.0, 1.1, false));
    assert_eq!((p.walk_center.y, p.walk_extents.x, p.walk_extents.z), (0.1, 0.3, 0.22));
}
