//! Items dropped on a tugboat's deck, with PhysX and in the default mode: `TriggerParent` takes them, `SleepCheck`
//! lays them down, `CheckValidPosition` puts them back, a restart keeps them, the boat's end lets them go
//! (`item_physics::parented`, `parent::trigger`).

use std::sync::MutexGuard;
use std::time::Duration;

use bevy_ecs::prelude::*;

use super::damage_fixture::player;
use super::harness::Harness;
use super::metabolism_fixture::rpc;
use crate::ServerConfig;
use crate::children::{parent_of, parenting};
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::world_item::{WorldItem, drop_moving};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::gather::give::create;
use crate::item_physics::parented::is_kinematic;
use crate::math::Vec3;
use crate::truth::{ItemDefinitions, Prefabs};
use crate::world::WorldInfo;

const TUGBOAT: &str = "assets/content/vehicles/boats/tugboat/tugboat.prefab";
const FIXED: Duration = Duration::from_micros(62_500);
/// 5.5 s, 11 ± 1.1 s on: the second `SleepCheck` at the latest finds it lying.
const TWO_CHECKS: u32 = 16 * 18;

pub struct Deck {
    pub h: Harness,
    pub boat: Entity,
    at: Vec3,
    /// Gotcha: dropped after `h`; one PhysX scene per process.
    _lock: MutexGuard<'static, ()>,
}

pub fn one_scene() -> MutexGuard<'static, ()> {
    #[cfg(feature = "physx")]
    return super::physx_player_boat::one_scene();
    #[cfg(not(feature = "physx"))]
    {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub fn boot(edit: impl FnOnce(&mut ServerConfig)) -> Harness {
    let mut sim = super::player_water::boot_with(|c| {
        c.combat = Some(c.truth.join("../../combat/26139947/combat.json"));
        edit(c);
    });
    // as `runtime::install_world_data`: a loaded corpse's box
    crate::combat::corpse_box::add_to_restored(sim.world_mut());
    Harness::from_sim(sim)
}

fn deep_water(w: &World) -> Vec3 {
    let h = &w.resource::<WorldInfo>().height;
    let spots = (-12..12i8).flat_map(|x| (-12..12i8).map(move |z| (f32::from(x) * 40.0, f32::from(z) * 40.0)));
    let (x, z) = spots.into_iter().find(|&(x, z)| h.height(x, z) < -12.0).expect("deep water");
    Vec3::new(x, 0.5, z)
}

/// `h` saved and loaded by a new server, and its `e` there.
pub(super) fn rebooted(h: Harness, e: Entity, physx: bool) -> (Harness, Entity) {
    static SAVES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = SAVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file = std::env::temp_dir().join(format!("rsf-deck-{n}-{}.sav", std::process::id()));
    std::fs::write(&file, crate::persist::write::to_bytes(h.sim.world()).0).unwrap();
    let id = h.sim.world().get::<Networkable>(e).unwrap().id;
    drop(h);
    let h = boot(|c| {
        c.physx = physx;
        c.save = Some(file.clone());
    });
    std::fs::remove_file(&file).unwrap();
    let e = h.sim.world().resource::<NetIndex>().0.get(&id).copied().expect("loaded");
    (h, e)
}

impl Deck {
    /// A tugboat afloat.
    pub fn new(physx: bool) -> Deck {
        let lock = one_scene();
        let mut h = boot(|c| c.physx = physx);
        let w = h.sim.world_mut();
        let at = deep_water(w);
        let prefab = w.resource::<Prefabs>().id_of(TUGBOAT).unwrap();
        // with its fuel storage: `CheckInvalidBoat` kills a loaded boat without one
        let boat = crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO).unwrap();
        Deck { h, boat, at, _lock: lock }
    }

    /// Saved, and loaded by a new server.
    pub fn reboot(self, physx: bool) -> Deck {
        let Deck { h, at, _lock, boat } = self;
        let (h, boat) = rebooted(h, boat, physx);
        Deck { h, boat, at, _lock }
    }

    /// Its boat with a player beside the wheel, on the clock of a server booted as the binary boots.
    #[cfg(feature = "physx")]
    pub fn sail(mut self) -> super::boat_afloat::Skipper {
        crate::determinism::start::install_free(self.h.sim.world_mut());
        let Deck { h, boat, _lock, .. } = self;
        super::boat_afloat::skipper(h, boat, 0.0, _lock)
    }

    pub fn id(&self, e: Entity) -> NetId {
        self.w().get::<Networkable>(e).unwrap().id
    }

    pub fn find(&self, id: NetId) -> Entity {
        self.w().resource::<NetIndex>().0.get(&id).copied().expect("loaded")
    }

    pub fn w(&self) -> &World {
        self.h.sim.world()
    }

    pub fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.h.advance(FIXED);
        }
    }

    pub fn above_deck(&self) -> Vec3 {
        Vec3::new(self.at.x, self.at.y + 4.0, self.at.z - 6.0)
    }

    fn stones(&mut self) -> crate::item::Item {
        let w = self.h.sim.world_mut();
        let id = w.resource::<ItemDefinitions>().by_name("stones").map(|d| d.itemid).unwrap();
        create(w, id, 100).unwrap()
    }

    fn drop(&mut self) -> Entity {
        let (stones, at) = (self.stones(), self.above_deck());
        drop_moving(self.h.sim.world_mut(), stones, at, rsf_physics::v3(0.0, -1.0, 0.0)).unwrap()
    }

    pub fn local(&self, e: Entity) -> rsf_physics::Vec3 {
        parenting::local_pose_of(self.w(), e).expect("Parented").0
    }

    pub fn off_its_place(&self, e: Entity, local: rsf_physics::Vec3) -> f32 {
        let is = rsf_physics::Vec3::from(self.w().get::<Transform>(e).unwrap().position);
        (is - crate::parent::to_world(self.w(), self.boat, local)).length()
    }

    pub fn move_boat(&mut self, dx: f32) {
        let boat = self.boat;
        let w = self.h.sim.world_mut();
        w.get_mut::<Transform>(boat).unwrap().position.x += dx;
        crate::entity::colliders::move_colliders(w, boat);
    }
}

fn goes_with_the_boat_until_it_sinks(physx: bool) {
    let mut d = Deck::new(physx);
    let item = d.drop();
    d.run(48);
    assert_eq!(parent_of(d.w(), item), Some(d.boat), "TriggerParent.OnEntityEnter");
    assert!(!is_kinematic(d.w(), item), "no SleepCheck before 5.5 s");
    d.run(TWO_CHECKS);
    assert!(is_kinematic(d.w(), item), "SleepCheck: BecomeInactive");
    let lies = d.local(item);
    assert!(lies.y > 0.0, "on the deck, not in the sea: {lies:?}");
    d.move_boat(3.0);
    d.run(4);
    assert_eq!(d.local(item), lies);
    let off = d.off_its_place(item, lies);
    assert!(off < 0.2, "carried, {off} m off");
    let boat = d.boat;
    crate::entity::kill::kill(d.h.sim.world_mut(), boat);
    d.run(2);
    assert!(d.w().get::<Transform>(item).is_some(), "DroppedItem.OnParentRemoved keeps it");
    assert_eq!(parent_of(d.w(), item), None);
}

/// The client's "drop" from the item menu, by a player who stands on the deck.
fn dropped_by_command(physx: bool) {
    let mut d = Deck::new(physx);
    d.h.join(1, 7);
    let me = player(&d.h, 1);
    let from = d.w().get::<Transform>(me).unwrap().position;
    d.h.wake(1, from);
    let to = d.above_deck();
    crate::entity::antihack::teleport(d.h.sim.world_mut(), me, to);
    d.run(4);
    assert_eq!(crate::parent::of(d.w(), me).map(|p| p.entity), Some(d.boat), "the player stands on the boat");
    let stones = d.stones();
    let uid = stones.uid;
    crate::gather::give::give_item(d.h.sim.world_mut(), me, stones, crate::gather::give::GiveReason::Generic);
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(4u32.to_le_bytes());
    args.extend(b"drop");
    let id = d.w().get::<Networkable>(me).unwrap().id.0;
    d.h.send(1, rpc(id, ITEM_CMD, args));
    let w = d.h.sim.world_mut();
    let item = w.query::<(Entity, &WorldItem)>().iter(w).find(|(_, i)| i.0.uid == uid).expect("dropped").0;
    d.run(48);
    assert_eq!(parent_of(d.w(), item), Some(d.boat));
    d.run(TWO_CHECKS);
    assert_eq!(parent_of(d.w(), item), Some(d.boat));
    assert!(is_kinematic(d.w(), item));
    assert!(d.local(item).y > 0.0, "on the deck: {:?}", d.local(item));
}

/// `PostInitShared` of a saved item: under its boat, at its place on the deck, and laid down again.
fn survives_a_restart(physx: bool) {
    let mut d = Deck::new(physx);
    let item = d.drop();
    d.run(48 + TWO_CHECKS);
    let lies = d.local(item);
    let item_id = d.id(item);
    let mut d = d.reboot(physx);
    let (boat, item) = (d.boat, d.find(item_id));
    assert_eq!(parent_of(d.w(), item), Some(boat));
    assert!((d.local(item) - lies).length() < 0.001, "{:?} against {lies:?}", d.local(item));
    d.run(48 + TWO_CHECKS);
    assert_eq!(parent_of(d.w(), item), Some(boat));
    assert!(is_kinematic(d.w(), item), "OnParented starts SleepCheck");
    assert!((d.local(item) - lies).length() < 0.5, "{:?} against {lies:?}", d.local(item));
}

/// An item pushed through the deck comes back to where it last was good, in the boat's space, and lies still: what it
/// went through is its parent's own body.
fn put_back_through_the_deck(physx: bool) {
    let mut d = Deck::new(physx);
    let item = d.drop();
    // awake and on the deck: a sphere sleeps after 0.4 s, which ends its checks
    let mut lies = d.local_or_fall(item);
    for _ in 0..200 {
        d.run(1);
        let now = d.local_or_fall(item);
        if parent_of(d.w(), item).is_some() && (now - lies).length() < 0.03 {
            break;
        }
        lies = now;
    }
    let good = d.local(item);
    d.run(1);
    let boat = d.boat;
    let w = d.h.sim.world_mut();
    let under = crate::parent::to_world(w, boat, good + rsf_physics::v3(0.0, -1.0, 0.0));
    let rot = parenting::world_pose(w, item).unwrap().1;
    parenting::set_world_pose(w, item, under, rot);
    w.get_mut::<Transform>(item).unwrap().position = under.into();
    #[cfg(feature = "physx")]
    crate::item_physics::physx::move_body(w, item, under, rot);
    crate::item_physics::valid_position::on_positional_network_update(w, item);
    let back = d.local(item);
    assert!((back - good).length() < 0.12, "{back:?} against {good:?}");
    assert!(is_kinematic(d.w(), item), "through its parent's body: BecomeInactive");
    d.move_boat(2.0);
    d.run(4);
    assert_eq!(d.local(item), back);
    assert!(d.off_its_place(item, back) < 0.2);
}

impl Deck {
    fn local_or_fall(&self, e: Entity) -> rsf_physics::Vec3 {
        parenting::local_pose_of(self.w(), e).map_or_else(|| self.w().get::<Transform>(e).unwrap().position.into(), |p| p.0)
    }
}

macro_rules! both_modes {
    ($($story:ident: $default:ident, $physx:ident;)*) => {$(
        #[test]
        #[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
        fn $default() {
            $story(false);
        }

        #[cfg(feature = "physx")]
        #[test]
        #[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
        fn $physx() {
            $story(true);
        }
    )*};
}

both_modes! {
    goes_with_the_boat_until_it_sinks: a_drop_goes_with_the_boat_by_default, a_drop_goes_with_the_boat_in_physx;
    dropped_by_command: the_drop_command_on_deck_by_default, the_drop_command_on_deck_in_physx;
    survives_a_restart: a_drop_on_deck_survives_a_restart_by_default, a_drop_on_deck_survives_a_restart_in_physx;
    put_back_through_the_deck: a_drop_through_the_deck_comes_back_by_default, a_drop_through_the_deck_comes_back_in_physx;
}
