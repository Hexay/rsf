//! Lights through the client's calls: `ReqLightToggle`, `ReqLightToggleEntity`, `inventory.lighttoggle`.

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::damage_fixture::player;
use super::gun_mods::{GUN, LAMP, LIGHT, harness, move_item};
use super::harness::*;
use super::inventory::updates;
use super::metabolism_fixture::{give, rpc};
use super::saved::{entities, uid};
use crate::base::flags::{ON, RESERVED5};
use crate::entity::held::Held;
use crate::entity::inventory::{PlayerInventory, update_active_item};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::moves::{MAIN, WEAR};
use crate::net::NetCommand;
use crate::truth::Prefabs;
use crate::truth::prefabs::{HolsterInfo, HolsterSlot};

const IS_ON: i32 = 2;

struct Lit {
    h: Harness,
    me: u64,
    gun: u64,
    light: u64,
    lamp: u64,
}

/// Player 1 holds a gun with a flashlight on it and wears a head lamp; player 2 stands beside.
fn lit() -> Lit {
    let mut h = harness();
    let (gun_uid, gun) = give(&mut h, 1, GUN, 1);
    let me = player(&h, 1);
    update_active_item(h.sim.world_mut(), me, gun_uid);
    let inv = |h: &Harness| h.sim.world().get::<PlayerInventory>(me).unwrap().containers.clone();
    let contents = inv(&h).item(gun_uid).unwrap().contents.as_ref().unwrap().uid;
    let (light_uid, light) = give(&mut h, 1, LIGHT, 1);
    move_item(&mut h, light_uid, contents, -1);
    let (lamp, _) = give(&mut h, 1, LAMP, 1);
    let wear = inv(&h).0[WEAR].uid;
    move_item(&mut h, lamp, wear, -1);
    assert!(inv(&h).0[WEAR].find(lamp).is_some(), "the lamp is worn");
    let me = h.sim.world().get::<Networkable>(me).unwrap().id.0;
    Lit { h, me, gun, light, lamp }
}

impl Lit {
    fn flag(&self, id: u64, f: i32) -> bool {
        let e = self.h.sim.world().resource::<NetIndex>().0[&NetId(id)];
        self.h.sim.world().get::<Held>(e).unwrap().flags & f != 0
    }

    fn lamp_on(&self) -> bool {
        let inv = self.h.sim.world().get::<PlayerInventory>(player(&self.h, 1)).unwrap();
        inv.containers.item(self.lamp).unwrap().flags & IS_ON != 0
    }

    fn call(&mut self, conn: u64, method: &str, uid: u64) -> Vec<NetCommand> {
        let id = if method == "ReqLightToggle" { 3_227_458_058 } else { 1_280_830_738 };
        let mut out = self.h.send(conn, rpc(self.me, id, uid.to_le_bytes().to_vec()));
        out.extend(self.h.advance(Duration::from_millis(300)));
        out
    }

    fn command(&mut self) {
        self.h.send(1, ConsoleCommandC2S("inventory.lighttoggle".into()).encode().unwrap());
    }
}

fn saw_entity(out: &[NetCommand], conn: u64, id: u64) -> bool {
    packets(out, conn).iter().any(|p| matches!(p, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id)))
}

#[test]
fn a_guns_flashlight_goes_on_and_off_and_others_see_it() {
    let mut l = lit();
    let out = l.call(1, "ReqLightToggleEntity", l.light);
    assert!(l.flag(l.light, ON) && l.flag(l.gun, RESERVED5));
    assert!(saw_entity(&out, 2, l.light) && saw_entity(&out, 2, l.gun));
    l.call(1, "ReqLightToggleEntity", l.light);
    assert!(!l.flag(l.light, ON) && !l.flag(l.gun, RESERVED5));
    l.call(1, "ReqLightToggleEntity", l.gun);
    assert!(l.flag(l.light, ON) && l.flag(l.gun, RESERVED5), "the gun's own id lights its mods");
}

#[test]
fn a_head_lamp_goes_on_by_its_item() {
    let mut l = lit();
    l.call(1, "ReqLightToggle", l.lamp);
    assert!(l.lamp_on() && !l.flag(l.gun, RESERVED5));
    l.call(1, "ReqLightToggle", l.lamp);
    assert!(!l.lamp_on());
}

#[test]
fn the_command_switches_the_gun_and_the_lamp() {
    let mut l = lit();
    l.command();
    assert!(l.flag(l.light, ON) && l.lamp_on());
    l.command();
    assert!(!l.flag(l.light, ON) && !l.lamp_on());
}

#[test]
fn falling_asleep_turns_them_off_and_a_sleeper_cannot_switch() {
    let mut l = lit();
    l.command();
    assert!(l.flag(l.light, ON) && l.lamp_on());
    let me = player(&l.h, 1);
    crate::entity::respawn::start_sleeping(l.h.sim.world_mut(), me);
    assert!(!l.flag(l.light, ON) && !l.lamp_on());
    l.command();
    assert!(!l.flag(l.light, ON) && !l.lamp_on());
}

#[test]
fn nobody_switches_another_players_lights() {
    let mut l = lit();
    l.call(2, "ReqLightToggle", l.lamp);
    l.call(2, "ReqLightToggleEntity", l.light);
    assert!(!l.lamp_on() && !l.flag(l.light, ON));
}

#[test]
fn a_gun_put_away_leaves_its_owner_with_its_light() {
    let mut l = lit();
    let me = player(&l.h, 1);
    let inv = l.h.sim.world().get::<PlayerInventory>(me).unwrap();
    let (gun, main) = (inv.active_item, inv.containers.0[MAIN].uid);
    let out = move_item(&mut l.h, gun, main, -1);
    let gone = |id| packets(&out, 1).iter().filter(|p| matches!(p, Packet::EntityDestroy(d) if d.id == id)).count();
    assert_eq!((gone(l.gun), gone(l.light)), (2, 2), "DestroyOnClient, then the old group's leave");
}

#[test]
fn dying_with_clothes_on_sends_the_emptied_containers() {
    let mut l = lit();
    let (spare, _) = give(&mut l.h, 1, LIGHT, 1);
    let me = player(&l.h, 1);
    let main = l.h.sim.world().get::<PlayerInventory>(me).unwrap().containers.0[MAIN].uid;
    move_item(&mut l.h, spare, main, -1);
    let inv = l.h.sim.world().get::<PlayerInventory>(me).unwrap();
    assert!(inv.containers.0[MAIN].find(spare).is_some(), "the spare light is in main");
    let out = l.h.send(1, ConsoleCommandC2S("kill".into()).encode().unwrap());
    let killed: Vec<_> = updates(&out, 1).iter().map(|u| (u.r#type, u.container[0].contents.len())).collect();
    assert_eq!(killed, [(0, 0), (1, 0), (2, 0)], "main, belt, wear, emptied");
}

/// `time` of each snapshot of the entity `id` that `conn` got.
fn times(out: &[NetCommand], conn: u64, id: u64) -> Vec<f32> {
    let of = |e: &ProtoEntity| e.base_entity.as_ref().unwrap().time;
    entities(&packets(out, conn)).iter().filter(|&e| uid(e) == id).map(of).collect()
}

#[test]
fn a_guns_light_is_sent_again_with_its_gun() {
    let mut l = lit();
    let me = player(&l.h, 1);
    let gun = l.h.sim.world().get::<PlayerInventory>(me).unwrap().active_item;
    let on_the_back = HolsterInfo { slot: HolsterSlot::BACK, display_when_holstered: true, bone: 0 };
    l.h.sim.world_mut().resource_mut::<Prefabs>().get_mut(2_100_000 + GUN as u32).unwrap().holster = Some(on_the_back);
    for (item, what) in [(0, "on the back"), (gun, "in the hand"), (0, "put away")] {
        l.h.advance(Duration::from_secs(1));
        let now = l.h.sim.world().resource::<crate::sim::SimTime>().seconds();
        update_active_item(l.h.sim.world_mut(), me, item);
        let out = l.h.advance_updates();
        let sent = times(&out, 1, l.light);
        assert!(!sent.is_empty() && sent.iter().all(|&t| t >= now), "{what}: {sent:?} since {now}");
    }
}
