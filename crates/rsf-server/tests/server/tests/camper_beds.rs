//! A camper's beds: whoever sits on a bed's seat clears that bed, nobody else.

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::held_tools::{call, content_with};
use crate::base::bag::Bag;
use crate::base::bag_rpc::assign_to_user;
use crate::entity::save::{SaveInfo, save};
use crate::math::Vec3;
use crate::vehicle::spawned::MountPointSeats;

const MODULE: u32 = 0x7712_0001;
const SEAT: u32 = 0x7712_0002;
const BED: u32 = 0x7712_0003;
const OWNER: u64 = 76_561_198_000_000_777;
const CLEAR: &str = "SleepingBagCamper.ServerClearBed";

fn prefab(id: u32, name: &str, chain: &[&str], fields: Value) -> Value {
    let all = [chain, &["BaseCombatEntity", "BaseEntity"]].concat();
    json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "type": all[0], "typeChain": all, "flags": 0, "fields": fields})
}

struct Camper {
    f: Fight,
    a: Entity,
    at: Vec3,
    seats: [Entity; 2],
    beds: [Entity; 2],
}

impl Camper {
    /// A module with two seats and two beds of `OWNER`'s, a metre from A.
    fn new() -> Self {
        let content = content_with(|entities, _| {
            let module = ["VehicleModuleCamper", "VehicleModuleSeating", "BaseVehicleModule", "BaseVehicle", "BaseMountable"];
            entities.push(prefab(MODULE, "bedcamper", &module, json!({"startHealth": 200.0})));
            entities.push(prefab(SEAT, "bedseat", &["BaseVehicleSeat", "BaseVehicleMountPoint", "BaseMountable"], json!({"startHealth": 100.0})));
            let bed = json!({"startHealth": 200.0, "canBePublic": true, "CountsTowardsBagLimit": true});
            entities.push(prefab(BED, "camperbed", &["SleepingBagCamper", "SleepingBag", "DecayEntity"], bed));
        });
        let mut f = Fight::with(content);
        let a = player(&f.h, 1);
        let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 1.0);
        let w = f.h.sim.world_mut();
        let module = spawn(w, MODULE, at, None);
        let seats = [0, 1].map(|_| spawn(w, SEAT, at, Some(module)));
        w.entity_mut(module).insert(MountPointSeats(vec![(0, seats[0]), (1, seats[1])]));
        let beds = [0, 1].map(|_| spawn(w, BED, at, Some(module)));
        for b in beds {
            assign_to_user(w, b, OWNER, true);
        }
        Self { f, a, at, seats, beds }
    }

    fn clear(&mut self, bed: usize) {
        let bed = id(self.f.h.sim.world(), self.beds[bed]);
        call(&mut self.f, bed, CLEAR, vec![]);
    }

    fn owners(&self) -> [u64; 2] {
        self.beds.map(|b| self.f.h.sim.world().get::<Bag>(b).unwrap().deployer)
    }
}

#[test]
fn only_the_beds_own_sitter_clears_it() {
    let mut c = Camper::new();
    c.clear(1);
    assert_eq!(c.owners(), [OWNER; 2], "standing beside it");
    let (a, seat, at) = (c.a, c.seats[1], c.at);
    crate::vehicle::mount::mount_player(c.f.h.sim.world_mut(), a, seat, at);
    c.f.wait(1.0);
    c.clear(0);
    assert_eq!(c.owners(), [OWNER; 2], "the other bed's seat");
    c.clear(1);
    assert_eq!(c.owners(), [OWNER, 0]);
}

#[test]
fn a_bed_names_its_seat_to_clients_only() {
    let c = Camper::new();
    let w = c.f.h.sim.world();
    for (bed, seat) in c.beds.into_iter().zip(c.seats) {
        let disk = SaveInfo::disk(0.0, 0);
        let sent = save(w, bed, SaveInfo { for_disk: false, ..disk }).unwrap().sleeping_bag_camper.expect("the seat");
        assert_eq!(sent.seat_id.0, id(w, seat));
        assert!(save(w, bed, disk).unwrap().sleeping_bag_camper.is_none());
    }
}
