//! An empty balloon that has stood for a minute: whoever walks up to it, leans on it or opens its storage lives.

use super::balloon_colliders::balloon;
use super::boat_afloat::Skipper;
use crate::combat::health_port::is_alive;
use crate::math::Vec3;

const STORAGE: &str = "assets/prefabs/deployable/hot air balloon/subents/hab_storage.prefab";
const SECOND: u32 = 16;

/// What the balloon's body did over some ticks.
#[derive(Debug, Default)]
struct Seen {
    fastest_up: f32,
    /// Ticks with the trigger's condition met, and the last of them.
    rising: u32,
    last_rise: Option<u32>,
    /// The tick since which it has slept.
    asleep_since: Option<u32>,
}

impl Seen {
    fn tick(&mut self, s: &Skipper, tick: u32) {
        let (v, asleep) = crate::item_physics::physx::push::motion(s.h.sim.world(), s.boat).expect("no body");
        if v.y > 0.0 && v.y < 0.75 {
            self.rising += 1;
            self.last_rise = Some(tick);
        }
        self.fastest_up = self.fastest_up.max(v.y);
        self.asleep_since = if asleep { self.asleep_since.or(Some(tick)) } else { None };
    }
}

fn watch(s: &mut Skipper, ticks: u32) -> Seen {
    let mut seen = Seen::default();
    for t in 0..ticks {
        s.hold(0, 1);
        seen.tick(s, t);
    }
    seen
}

/// From `from` to `to` in 10 cm steps, one a tick, then 2 s of standing there.
fn walks(s: &mut Skipper, from: Vec3, to: Vec3) -> Seen {
    let (mut seen, d) = (Seen::default(), Vec3::new(to.x - from.x, to.y - from.y, to.z - from.z));
    let steps = ((d.x * d.x + d.y * d.y + d.z * d.z).sqrt() / 0.1).ceil() as u32;
    for i in 1..=steps + 2 * SECOND {
        let k = i.min(steps) as f32 / steps as f32;
        if is_alive(s.h.sim.world(), s.player) {
            s.goes(Vec3::new(from.x + d.x * k, from.y + d.y * k, from.z + d.z * k));
        } else {
            s.hold(0, 1);
        }
        seen.tick(s, i);
    }
    seen
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_balloon_that_has_stood_for_a_minute_kills_nobody() {
    let mut killed = Vec::new();
    // feet on the balloon's own ground, and where its trigger reaches them: downhill of it
    for under in [0.09, 0.25] {
        for (side, out) in [("x", Vec3::new(-1.0, 0.0, -0.4)), ("z", Vec3::new(0.3, 0.0, 1.0))] {
            let mut s = balloon(0.4, Vec3::new(6.0, 0.0, 0.0));
            let settled = watch(&mut s, 30 * SECOND);
            let stood = watch(&mut s, 60 * SECOND);
            println!("measured balloon settling {settled:?}, then a minute {stood:?}");
            let at = s.at();
            let beside = |r: f32| Vec3::new(at.x + out.x * r, at.y - under, at.z + out.z * r);
            let mut step = |s: &mut Skipper, what: &str, seen: Seen| {
                let alive = is_alive(s.h.sim.world(), s.player);
                println!("measured {what} ({side}, feet {under} m under it): alive {alive}, {seen:?}");
                if !alive {
                    killed.push(format!("{what} ({side}, feet {under} m under it)"));
                }
                alive
            };
            let seen = walks(&mut s, beside(4.0), beside(1.8));
            if !step(&mut s, "walking up to it", seen) {
                continue;
            }
            let seen = walks(&mut s, beside(1.8), beside(1.3));
            if !step(&mut s, "leaning on it", seen) {
                continue;
            }
            let w = s.h.sim.world();
            let id = w.resource::<crate::truth::Prefabs>().id_of(STORAGE).expect(STORAGE);
            let stores = crate::children::parented_children(w, s.boat);
            let store = stores.into_iter().find(|&c| w.get::<crate::entity::Networkable>(c).is_some_and(|n| n.prefab_id == id)).expect("no storage");
            let open = w.resource::<crate::truth::StringPool>().get("RPC_OpenLoot");
            s.rpc(store, open, vec![]);
            let seen = watch(&mut s, 5 * SECOND);
            let opened = s.h.sim.world().get::<crate::loot::panel::Looting>(s.player).and_then(|l| l.source) == Some(store);
            step(&mut s, &format!("opening its storage (opened {opened})"), seen);
        }
    }
    assert!(killed.is_empty(), "{killed:#?}");
}
