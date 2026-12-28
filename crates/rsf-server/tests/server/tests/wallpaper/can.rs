//! The spray can on papered walls and on what has a colour component.

use super::*;
use crate::entity::player::{Player, model_flags};
use crate::entity::saved::Restored;
use crate::entity::spawn::create_prefab;
use crate::math::Vec3;
use crate::truth::Prefabs;
use crate::truth::color_swap::ColorSwapLookup;
use crate::truth::prefab_comps::PrefabCompTable;

const CHANGE_WALLPAPER: u32 = 688_080_035;
const SET_COLOUR: u32 = 3_288_478_393;

fn on_ground(s: &mut Scene, yes: bool) {
    let w = s.b.h.sim.world_mut();
    for mut p in w.query::<&mut Player>().iter_mut(w) {
        let f = p.model_state.flags;
        p.model_state.flags = if yes { f | model_flags::ON_GROUND } else { f & !model_flags::ON_GROUND };
    }
}

/// A wall papered on both sides, the can in hand, the player on the ground.
pub(super) fn papered() -> (Scene, u64) {
    let mut s = Scene::new();
    s.put(0);
    s.put(1);
    let can = s.b.hold("test.spraycan");
    on_ground(&mut s, true);
    (s, can)
}

fn change(s: &mut Scene, can: u64, side: usize, skin: i32) -> Vec<Packet> {
    let args = [&s.wall.to_le_bytes()[..], &skin.to_le_bytes(), &[u8::from(side == 0)]].concat();
    s.rpc(can, CHANGE_WALLPAPER, args)
}

fn colour(s: &mut Scene, can: u64, id: u64, colour: u32) -> Vec<Packet> {
    s.rpc(can, SET_COLOUR, [&id.to_le_bytes()[..], &colour.to_le_bytes()].concat())
}

pub(super) fn toasts(ps: &[Packet]) -> usize {
    commands(ps).iter().filter(|c| c.contains("showtoast")).count()
}

#[test]
fn a_spray_can_recolours_the_wall_and_turns_its_paper_back() {
    let (mut s, can) = papered();
    let (e, id, seen) = (s.entity(), s.wall, s.seen);
    s.b.h.sim.world_mut().get_mut::<Block>(e).unwrap().paper[seen].rotation = 90.0;
    let ps = colour(&mut s, can, id, 5);
    assert_eq!((s.rpcs(&ps, "refreshskin"), s.b.h.sim.world().get::<Block>(e).unwrap().custom_colour), (1, 5));
    s.b.h.advance(Duration::from_millis(500));
    let ps = change(&mut s, can, seen, 0);
    assert_eq!((s.rpcs(&ps, "client_reskinresult"), s.paper()[seen].rotation), (1, 0.0));
}

#[test]
fn the_can_refuses_the_far_side_silently_and_the_rest_with_a_toast() {
    let (mut s, can) = papered();
    let (seen, hidden) = (s.seen, s.hidden);
    let mut ask = |side, skin, ground| {
        s.b.h.advance(Duration::from_millis(1200));
        on_ground(&mut s, ground);
        let ps = change(&mut s, can, side, skin);
        (s.rpcs(&ps, "client_reskinresult"), toasts(&ps))
    };
    assert_eq!(ask(hidden, 0, true), (0, 0), "out of sight");
    assert_eq!(ask(seen, 10_001, true), (0, 1), "a skin nobody owns");
    assert_eq!(ask(seen, 0, false), (0, 1), "in the air");
    assert_eq!(ask(seen, 0, true), (1, 0));
}

/// `ItemSkin.UnlockedByDefault`; a skin of another category's item is `FindSkin`'s 0.
#[test]
fn a_skin_everybody_has_goes_on_and_a_ceilings_leaves_a_wall_plain() {
    let (mut s, can) = papered();
    let seen = s.seen;
    for (skin, id) in [(10_242, 10_242), (10_388, 0), (10_246, 10_246)] {
        s.b.h.advance(Duration::from_millis(1200));
        let ps = change(&mut s, can, seen, skin);
        assert_eq!((s.rpcs(&ps, "client_reskinresult"), toasts(&ps), s.paper()[seen].id), (1, 0, id), "{skin}");
    }
}

#[test]
fn a_shelf_takes_a_colour_once_and_the_last_one_for_any_beyond_it() {
    let (mut s, can) = papered();
    let w = s.b.h.sim.world_mut();
    let comps = json!({"prefabs": [{"prefabID": SHELF, "onParentSpawning": [],
        "entityComponents": [{"active": true, "path": "", "type": "SprayCanColorChangeEntityComponent"}]}]});
    let swap = json!({"present": true, "datasets": [{"identifier": "A", "clientConVar": "",
        "entries": [{"nameEnglish": "a"}, {"nameEnglish": "b"}, {"nameEnglish": "c"}]}], "entities": [{"dataset": "A", "prefabID": SHELF}]});
    let mut prefabs = w.resource_mut::<Prefabs>();
    prefabs.comps = PrefabCompTable::from_json(&comps.to_string()).unwrap().into();
    prefabs.color_swap = ColorSwapLookup::from_json(&swap.to_string()).unwrap().into();
    let shelf = create_prefab(w, SHELF, Vec3::new(1.0, h(0.0), 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let id = w.get::<crate::entity::Networkable>(shelf).unwrap().id.0;
    let mut ask = |value| {
        s.b.h.advance(Duration::from_millis(600));
        let ps = colour(&mut s, can, id, value);
        let sent = ps.iter().filter(|p| matches!(p, Packet::Entities(e) if id_of(&e.entity) == id)).count();
        let now = s.b.h.sim.world().get::<Restored>(shelf).unwrap().0.simple_uint.as_ref().map_or(0, |c| c.value);
        (sent, now)
    };
    assert_eq!(ask(1), (1, 1));
    assert_eq!(ask(1), (0, 1), "the same colour again");
    assert_eq!(ask(255), (1, 2));
    assert_eq!(ask(255), (1, 2), "compared before it is clamped");
}
