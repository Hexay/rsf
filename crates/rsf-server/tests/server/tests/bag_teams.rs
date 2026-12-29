//! A bag's team labels: a teammate is told whose bag it is, and hears of it when the team changes.

use rsf_net::{ConsoleCommandC2S, Payload};
use rsf_proto::generated::protobuf::SleepingBag;
use serde_json::json;

use super::base_harness::last_of;
use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::content_with;
use crate::base::bag_rpc::assign_to_user;
use crate::math::Vec3;
use crate::teams::{add_player, create_team, set_leader};

const BAG: u32 = 0x7713_0001;
const A: u64 = 7;
const B: u64 = 8;

struct Bags {
    f: Fight,
    bag: u64,
}

impl Bags {
    fn new() -> Self {
        let mut f = Fight::with(content_with(|entities, _| {
            entities.push(json!({"prefabID": BAG, "path": "assets/test/teambag.prefab", "type": "SleepingBag", "flags": 0,
                "typeChain": ["SleepingBag", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 200.0}}));
        }));
        let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 1.0);
        let w = f.h.sim.world_mut();
        let bag = spawn(w, BAG, at, None);
        assign_to_user(w, bag, A, true);
        let bag = id(w, bag);
        f.wait(1.0);
        Self { f, bag }
    }

    /// The bag as B heard it after the command, if it did.
    fn after(&mut self, conn: u64, line: &str) -> Option<SleepingBag> {
        let mut out = self.f.h.send(conn, ConsoleCommandC2S(format!("relationshipmanager.{line}")).encode().unwrap());
        out.extend(self.f.wait(1.0));
        last_of(&packets(&out, 2), self.bag)?.sleeping_bag.map(|b| *b)
    }
}

#[test]
fn a_teammate_hears_whose_bag_it_is_until_the_team_ends() {
    let mut t = Bags::new();
    let named = |b: SleepingBag| (b.team_member_id, b.team_member_name.unwrap_or_default());
    let name = t.f.h.sim.world().get::<crate::entity::player::Player>(player(&t.f.h, 1)).unwrap().name.clone();
    let a = player(&t.f.h, 1);
    let w = t.f.h.sim.world_mut();
    let team = create_team(w);
    assert!(add_player(w, team, a));
    set_leader(w, team, A);
    t.after(1, &format!("sendofflineinvite {B}"));
    let joined = t.after(2, &format!("acceptinvite {team}")).expect("AddPlayer: UpdateTeamsBags");
    assert!(joined.is_assigned && !joined.client_assigned);
    assert_eq!(named(joined), (A, name));
    let left = t.after(1, "leaveteam").expect("RemovePlayer: UpdateMyBags");
    assert_eq!(named(left), (0, String::new()));
}
