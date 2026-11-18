//! plugins/device_hooks.rs, CanWearItem and OnLoseCondition: arguments, cancels, the ref amount
//! (docs/server/PLUGINS-HOOKS.md).

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_plugins::Hook;
use rsf_proto::Message;
use rsf_proto::generated::global::{ItemId, PlayerTick};
use rsf_proto::generated::protobuf::{ProjectileShoot, ProjectileShootProjectile};

use super::super::damage_fixture::{CORPSE, player};
use super::super::guns_fixture::{RIFLE_AMMO, v3};
use super::super::harness::Harness;
use super::run;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::moves::{MAIN, WEAR};
use crate::plugins::{combat_hooks, device_hooks as dh};

/// building_fixture's `door.hinged.wood` (condition 100).
const DOOR: i32 = 1_729_120_840;

pub(super) const DEVICES: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfDevices", "rsf", "1.0.0")]
    class RsfDevices : RustPlugin
    {
        string seen = "";

        object CanWearItem(PlayerInventory inv, Item item, int slot)
        {
            seen += "wear " + item.info.itemid + " " + slot + " " + (inv.baseEntity != null) + ";";
            return slot != 1;
        }
        object CanEquipItem(PlayerInventory inv, Item item, int slot, BasePlayer player)
        {
            if (item.info.itemid != 1729120840) return null;
            seen += "equip " + slot + " " + (player == inv.baseEntity) + ";";
            return slot == 5 ? (object)false : null;
        }
        object CanStackItem(Item item, Item target)
        {
            if (item.amount != 7) return null;
            seen += "stack " + item.amount + " " + target.amount + " " + (item.parent != null) + ";";
            return false;
        }
        void OnLoseCondition(Item item, ref float amount) { seen += "lose " + item.info.itemid + " " + amount + " " + (item.GetOwnerPlayer() != null) + ";"; amount /= 2f; }
        object OnTurretClearList(BaseEntity t, BasePlayer p) { seen += "clear;"; return true; }
        object OnCardSwipe(BaseEntity reader, BaseEntity card, BasePlayer p) { seen += "swipe " + (p != null) + ";"; return true; }
        object OnElevatorMove(BaseEntity e, int floor) { seen += "floor " + floor + ";"; return true; }
        object OnElevatorButtonPress(BaseEntity lift, BasePlayer p, int target, bool relative) { seen += "button " + target + " " + relative + ";"; return null; }
        object OnPlayerLand(BasePlayer p, float f) { seen += "land " + f + ";"; return true; }
        void OnPlayerCorpseSpawned(BasePlayer p, BaseEntity corpse) { seen += "corpse;"; }
        void OnWeaponFired(BaseEntity gun, BasePlayer p, ItemModProjectile mod, ProtoBuf.ProjectileShoot s) =>
            seen += $"fired {s.ammoType} {s.projectiles.Count} {s.projectiles[0].projectileID} {s.projectiles[0].seed} {mod != null} {p != null};";
        object OnPlayerDrink(BasePlayer p, BaseEntity c) { seen += "drink;"; return false; }
        void OnCrateSpawned(BaseEntity by, BaseEntity c) => seen += "crate;";
        void OnHelicopterDropCrate(BaseEntity ch47) => seen += "drop;";
        object OnPatrolHelicopterTakeDamage(BaseEntity heli, HitInfo info) { info.damageTypes.ScaleAll(0.5f); return null; }
        object OnPlayerTick(BasePlayer p, PlayerTick t, bool stalled)
        {
            if (t.activeItem.Value != 777) return null;
            seen += $"tick {stalled};";
            return true;
        }
        BaseCorpse OnCorpsePopulate(BasePlayer p, LootableCorpse c)
        {
            seen += $"populate {c.containers.Length} {c.containers[0].itemList.Count};";
            ItemManager.CreateByName("wood", 50).MoveToContainer(c.containers[0]);
            return c;
        }

        [ConsoleCommand("rsf.devices")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

pub(super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    run(h, "rsf.devices");
    let w = h.sim.world_mut();
    assert!(dh::pair(w, Hook::OnTurretClearList, p, p), "non-null cancels");
    assert!(dh::card_swipe(w, p, p, p));
    assert!(dh::elevator_move(w, p, 2));
    assert!(!dh::elevator_button(w, p, p, 1, true), "null goes on");
    assert!(dh::player_land(w, p, 0.5));
    dh::pair(w, Hook::OnPlayerCorpseSpawned, p, p);
    assert_eq!(run(h, "rsf.devices").as_deref(), Some("clear;swipe True;floor 2;button 1 True;land 0.5;corpse;"));
    fired_and_drink(h, p);
    corpse_populate(h, p);
    wear_and_lose(h, p);
    no_stack(h, p);
}

/// plugins/combat_hooks.rs: the host's ammo.rifle carries truth's ItemModProjectile.
fn fired_and_drink(h: &mut Harness, p: Entity) {
    let one = ProjectileShootProjectile { projectile_id: 42, start_pos: v3(0.0, 1.0, 0.0), start_vel: v3(0.0, 0.0, 375.0), seed: 1234 };
    let bytes = ProjectileShoot { ammo_type: RIFLE_AMMO, projectiles: vec![one] }.to_bytes().unwrap();
    let w = h.sim.world_mut();
    combat_hooks::weapon_fired(w, p, p, RIFLE_AMMO, &bytes);
    assert!(combat_hooks::player_drink(w, p, p), "non-null cancels");
    let tick = PlayerTick { active_item: ItemId(777), model_state: Some(Default::default()), input_state: Some(Default::default()), ..PlayerTick::default() };
    assert!(crate::plugins::player_hooks::player_tick(w, p, &tick, false), "non-null skips the tick");
    combat_hooks::crate_spawned(w, p, p);
    combat_hooks::simple(w, Hook::OnHelicopterDropCrate, p);
    let mut info = super::generic(10.0);
    assert!(!combat_hooks::heli_take_damage(w, p, &mut info), "null goes on");
    assert_eq!(info.damage_types.total(), 5.0, "the plugin's scale");
    assert_eq!(run(h, "rsf.devices"), Some(format!("fired {RIFLE_AMMO} 1 42 1234 True True;drink;tick False;crate;drop;")));
}

/// OnCorpsePopulate's BaseCorpse return skips the populate; the plugin's wood reaches the server's
/// corpse main at once (ContainerSync's corpse slots). The fixture has no corpse prefab: the
/// entity is bare, its prefab id the host's player_corpse.
fn corpse_populate(h: &mut Harness, p: Entity) {
    let w = h.sim.world_mut();
    let mut box_of = |slots| ItemContainer::server_initialize(w.resource_mut::<NetIds>().take().0, slots, 0, 0, Accept::Any);
    let containers = [box_of(24), box_of(8), box_of(6)];
    let id = w.resource_mut::<NetIds>().take();
    let net = Networkable { id, prefab_id: CORPSE, group: None, creation_frame: 0 };
    let tf = Transform { position: crate::math::Vec3::new(5.0, 10.0, 0.0), rotation: crate::math::Vec3::ZERO };
    let corpse = PlayerCorpse { containers, player_name: "npc".into(), streamer_name: String::new(), player_steam_id: 0, parent: NetId(0) };
    let c = w.spawn((net, tf, corpse)).id();
    w.resource_mut::<NetIndex>().0.insert(id, c);
    let w = h.sim.world_mut();
    assert!(combat_hooks::corpse_populate(w, p, c), "a BaseCorpse return");
    let main = &w.get::<PlayerCorpse>(c).unwrap().containers[0].items;
    assert_eq!(main.iter().map(|i| i.amount).collect::<Vec<_>>(), [50]);
    assert_eq!(run(h, "rsf.devices").as_deref(), Some("populate 3 0;"));
}

fn move_args(uid: u64, container: u64, slot: u8, amount: u32) -> Vec<u8> {
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(container.to_le_bytes());
    args.push(slot);
    args.extend(amount.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    args
}

/// MoveItem of 3 wood onto a stack of 7: CanStackItem's `false` keeps them apart (a swap).
fn no_stack(h: &mut Harness, p: Entity) {
    let w = h.sim.world_mut();
    let mut uids = Vec::new();
    for (n, slot) in [(7, 20), (3, 21)] {
        let mut wood = crate::entity::inventory::create_item(w, "wood").unwrap();
        (wood.amount, wood.position) = (n, slot);
        uids.push(wood.uid);
        assert!(w.get_mut::<PlayerInventory>(p).unwrap().containers.0[MAIN].insert(wood).is_ok());
    }
    h.advance(Duration::from_millis(50));
    run(h, "rsf.devices");
    let main = |h: &Harness| h.sim.world().get::<PlayerInventory>(p).unwrap().containers.0[MAIN].clone();
    let args = move_args(uids[1], main(h).uid, 20, 3);
    crate::entity::rpc_inventory::move_item(h.sim.world_mut(), p, &args).unwrap();
    let amounts: Vec<i32> = uids.iter().map(|&u| main(h).find(u).map_or(0, |i| main(h).items[i].amount)).collect();
    assert_eq!(amounts, [7, 3], "not stacked");
    assert_eq!(run(h, "rsf.devices").as_deref(), Some("stack 7 3 True;"));
}

/// MoveItem of a door (not wearable) into the wear container: CanWearItem's `false` refuses slot
/// 1, its `true` replaces vanilla's check at slot 0; then OnLoseCondition halves a loss on it.
fn wear_and_lose(h: &mut Harness, p: Entity) {
    let w = h.sim.world_mut();
    let door = crate::item_create::create(w, DOOR, 1).unwrap();
    let uid = door.uid;
    assert!(door.condition.is_some(), "the fixture's door has a condition");
    assert!(w.get_mut::<PlayerInventory>(p).unwrap().containers.0[MAIN].insert(door).is_ok());
    h.advance(Duration::from_millis(50));
    let wear = |h: &Harness| h.sim.world().get::<PlayerInventory>(p).unwrap().containers.0[WEAR].clone();
    for (slot, worn) in [(1u8, false), (0, true)] {
        let args = move_args(uid, wear(h).uid, slot, 1);
        crate::entity::rpc_inventory::move_item(h.sim.world_mut(), p, &args).unwrap();
        assert_eq!(wear(h).find(uid).is_some(), worn, "slot {slot}");
        assert_eq!(run(h, "rsf.devices"), Some(format!("wear {DOOR} {slot} True;")), "asked once, before the move");
    }
    // CanEquipItem: `false` refuses belt slot 5, null leaves vanilla's check at 4.
    let belt = |h: &Harness| h.sim.world().get::<PlayerInventory>(p).unwrap().containers.0[crate::item::moves::BELT].clone();
    for (slot, equipped) in [(5u8, false), (4, true)] {
        let args = move_args(uid, belt(h).uid, slot, 1);
        crate::entity::rpc_inventory::move_item(h.sim.world_mut(), p, &args).unwrap();
        assert_eq!(belt(h).find(uid).is_some(), equipped, "belt slot {slot}");
        assert_eq!(run(h, "rsf.devices"), Some(format!("equip {slot} True;")));
    }
    h.advance(Duration::from_millis(50));
    let left = crate::plugins::item_hooks::lose_condition(h.sim.world_mut(), p, uid, 10.0);
    assert_eq!(left, 5.0, "the plugin's ref amount");
    assert_eq!(run(h, "rsf.devices"), Some(format!("lose {DOOR} 10 True;")));
}
