//! A camper's beds: whoever sits on a bed's seat clears that bed, nobody else.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, v3};
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::held_tools::{call, content_with};
use crate::base::bag::{Bag, is_public};
use crate::base::bag_rpc::assign_to_user;
use crate::entity::NetworkDirty;
use crate::entity::save::{SaveInfo, save};
use crate::math::Vec3;
use crate::math::unity::transform::local;
use crate::vehicle::conditionals::ModuleConditionals;
use crate::vehicle::conditionals::camper::post_conditional_refresh;
use crate::vehicle::conditionals::data::{Conditional, ModuleData, ModuleDef, SeatConfig};
use crate::vehicle::spawned::MountPointSeats;
use crate::weapons::world_object::Parented;

const MODULE: u32 = 0x7712_0001;
const SEAT: u32 = 0x7712_0002;
const BED: u32 = 0x7712_0003;
const OWNER: u64 = 76_561_198_000_000_777;
const BAG: u32 = 0x7712_0004;
const RENAME_MINE: &[u8] = b"\x04\0\0\0mine";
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
        let content = content_with(|entities, components| {
            for (id, name) in [(BED, "camperbed"), (BAG, "plainbag")] {
                let bounds = json!({"center": {"x": 0.0, "y": 0.2, "z": 0.0}, "extents": {"x": 0.4, "y": 0.2, "z": 0.4}});
                components.push(json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "bounds": bounds,
                    "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": []}));
            }
            let module = ["VehicleModuleCamper", "VehicleModuleSeating", "BaseVehicleModule", "BaseVehicle", "BaseMountable"];
            entities.push(prefab(MODULE, "bedcamper", &module, json!({"startHealth": 200.0})));
            entities.push(prefab(SEAT, "bedseat", &["BaseVehicleSeat", "BaseVehicleMountPoint", "BaseMountable"], json!({"startHealth": 100.0})));
            let bed = json!({"startHealth": 200.0, "canBePublic": true, "CountsTowardsBagLimit": true});
            entities.push(prefab(BED, "camperbed", &["SleepingBagCamper", "SleepingBag", "DecayEntity"], bed.clone()));
            entities.push(prefab(BAG, "plainbag", &["SleepingBag", "DecayEntity"], bed));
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

    /// A renames the first bed to "mine" and claims it.
    fn ask_all(&mut self) {
        let bed = id(self.f.h.sim.world(), self.beds[0]);
        call(&mut self.f, bed, "SleepingBag.Rename", RENAME_MINE.to_vec());
        call(&mut self.f, bed, "SleepingBag.RPC_MakeBed", vec![]);
    }

    fn names(&self) -> [String; 2] {
        self.beds.map(|b| self.f.h.sim.world().get::<Bag>(b).unwrap().nice_name.clone())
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
fn a_bed_starts_public() {
    let c = Camper::new();
    assert!(c.beds.into_iter().all(|b| is_public(c.f.h.sim.world(), b)));
}

#[test]
fn only_somebody_seated_on_the_module_renames_or_claims_a_bed() {
    let mut c = Camper::new();
    let plain = spawn(c.f.h.sim.world_mut(), BAG, c.at, None);
    let uid = id(c.f.h.sim.world(), plain);
    call(&mut c.f, uid, "SleepingBag.Rename", RENAME_MINE.to_vec());
    assert_eq!(c.f.h.sim.world().get::<Bag>(plain).unwrap().nice_name, "mine", "no such rule for a bag on the ground");
    c.ask_all();
    assert_eq!(c.owners(), [OWNER; 2], "standing beside it");
    assert!(c.names().iter().all(|n| n != "mine"), "standing beside it");
    let (a, seat, at) = (c.a, c.seats[1], c.at);
    crate::vehicle::mount::mount_player(c.f.h.sim.world_mut(), a, seat, at);
    c.f.wait(1.0);
    c.ask_all();
    let me = crate::base::lock::user(c.f.h.sim.world(), a);
    assert_eq!(c.owners(), [me, OWNER], "any seat of the module will do");
    assert_eq!(c.names()[0], "mine");
}

#[test]
fn a_refresh_moves_and_sends_each_seat() {
    let mut c = Camper::new();
    let w = c.f.h.sim.world_mut();
    let module = crate::children::parent_of(w, c.seats[0]).unwrap();
    let spots = [1.0, 2.0].map(|x| Some(vec![local(v3(x, 0.0, 0.0), Quat::IDENTITY)]));
    let active = Conditional {
        on_health: false,
        health: (0.0, 0.0),
        on_adjacent: false,
        adjacent: 0,
        matching: 0,
        on_lockable: false,
        lockable: false,
        sockets: vec![],
        colliders: vec![],
        seat_config: Some(SeatConfig { seats: spots.to_vec(), stove: None, storage: None }),
        path: None,
    };
    let def = ModuleDef { visual_group: 0, sockets: 1, conditionals: vec![active], sliders: vec![], switches: vec![] };
    let mut data = ModuleData::default();
    data.modules.insert(MODULE, def);
    w.insert_resource(data);
    w.entity_mut(module).insert(ModuleConditionals { first_socket: 0, active: vec![true] });
    for s in c.seats {
        w.entity_mut(s).remove::<NetworkDirty>();
    }
    post_conditional_refresh(w, module);
    for (s, x) in c.seats.into_iter().zip([1.0, 2.0]) {
        assert_eq!(w.get::<Parented>(s).unwrap().local_pos.x, x);
        assert!(w.get::<NetworkDirty>(s).is_some(), "SendNetworkUpdate on each seat");
    }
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
