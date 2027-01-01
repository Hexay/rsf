use bevy_ecs::prelude::*;
use rsf_server::base::flags::{BaseFlags, OPEN};
use rsf_server::deployable::quarry::Quarry;
use rsf_server::entity::net_cache::{fill, live};
use rsf_server::entity::{NetId, NetworkDirty, Networkable};
use rsf_server::item::container::Accept;
use rsf_server::item::{Item, ItemContainer};
use rsf_server::loot::{LootInventory, nested};
use rsf_server::persist::boot_cache::{keep, kept, start_empty};

fn net(id: u64) -> Networkable {
    Networkable { id: NetId(id), prefab_id: 1, group: None, creation_frame: 0 }
}

fn chest(w: &mut World, id: u64) -> Entity {
    w.spawn((net(id), LootInventory(ItemContainer::server_initialize(id + 100, 4, 0, 0, Accept::Any)))).id()
}

fn put(w: &mut World, e: Entity, uid: u64) {
    let item = Item::new(uid, &crate::truth::ItemDefinition::default(), 1, 0);
    w.get_mut::<LootInventory>(e).unwrap().0.insert(item).unwrap();
}

/// `ItemContainer.MarkDirty` → `entityOwner.InvalidateNetworkCache()`, once per change, with nobody looting.
#[test]
fn an_inventory_change_drops_both_caches() {
    let mut w = World::new();
    let e = chest(&mut w, 5);
    start_empty(&w);
    keep(&mut w, e, b"old");
    fill(&mut w, e, b"net".as_slice().into());
    assert_eq!(kept(&w, e).as_deref(), Some(b"old".as_slice()), "a new container's own mark came before the fill");
    put(&mut w, e, 50);
    assert!(kept(&w, e).is_none() && live(&w, e).is_none());
    keep(&mut w, e, b"new");
    assert_eq!(kept(&w, e).as_deref(), Some(b"new".as_slice()));
    // the panel's send is still due after the caches took the change
    assert!(nested::take_dirty(&mut w.get_mut::<LootInventory>(e).unwrap().0));
    assert_eq!(kept(&w, e).as_deref(), Some(b"new".as_slice()));
}

/// State changed with neither a `MarkDirty` nor a `SendNetworkUpdate` (DecayTick, `setDirty: false`) saves stale.
#[test]
fn an_unmarked_change_keeps_the_save_cache() {
    let mut w = World::new();
    let e = chest(&mut w, 5);
    put(&mut w, e, 50);
    start_empty(&w);
    keep(&mut w, e, b"old");
    w.get_mut::<LootInventory>(e).unwrap().0.items[0].amount = 9;
    assert!(kept(&w, e).is_some());
}

/// `TransformChanged`: a prefab with `syncPosition` that ours moved without a position tick saves where it is; one without keeps its bytes.
#[test]
fn a_move_drops_the_save_cache_of_a_synced_prefab_alone() {
    use rsf_server::entity::Transform;
    use rsf_server::truth::{PrefabInfo, Prefabs};
    let kept_after_move = |position_tick| {
        let mut w = World::new();
        w.insert_resource(Prefabs::new([PrefabInfo { id: 1, position_tick, ..Default::default() }]));
        let e = w.spawn((net(5), Transform::default())).id();
        start_empty(&w);
        keep(&mut w, e, b"here");
        assert!(kept(&w, e).is_some(), "it hasn't moved");
        w.get_mut::<Transform>(e).unwrap().position.x += 3.0;
        kept(&w, e).is_some()
    };
    assert!(!kept_after_move(Some((0.1, false))));
    assert!(kept_after_move(None));
}

/// `SendNetworkUpdate` clears at the call: a save after it, before the frame's flush, builds a cache that stays.
#[test]
fn a_send_clears_at_the_call() {
    let mut w = World::new();
    let e = chest(&mut w, 5);
    start_empty(&w);
    keep(&mut w, e, b"old");
    w.entity_mut(e).insert(NetworkDirty);
    assert!(kept(&w, e).is_none());
    keep(&mut w, e, b"new");
    rsf_server::entity::net_cache::invalidate_queued(&mut w, e, false);
    assert!(kept(&w, e).is_some());
}

/// Every `FlagsUpdateMode` clears the cache, also where ours writes the flags with no call.
#[test]
fn a_flag_change_drops_the_save_cache() {
    let mut w = World::new();
    let e = w.spawn((net(5), BaseFlags(0))).id();
    start_empty(&w);
    keep(&mut w, e, b"closed");
    assert!(kept(&w, e).is_some());
    w.get_mut::<BaseFlags>(e).unwrap().0 = OPEN;
    assert!(kept(&w, e).is_none());
}

/// `server.save` is a server command: stdin, RCON and ServerMgr.Shutdown reach it, not only a client.
#[test]
fn server_save_runs_without_a_player() {
    assert!(rsf_server::admin::find("server.save").is_some());
}

/// WorldItem.OnItemDirty: `InvalidateNetworkCache` before `DoItemNetworking`.
#[test]
fn a_dirty_world_item_drops_both_caches() {
    let mut w = World::new();
    w.init_resource::<rsf_server::sim::SimTime>();
    let e = w.spawn(net(5)).id();
    start_empty(&w);
    keep(&mut w, e, b"old");
    fill(&mut w, e, b"net".as_slice().into());
    rsf_server::entity::world_item::on_item_dirty(&mut w, e);
    assert!(kept(&w, e).is_none() && live(&w, e).is_none());
}

/// A second item in a list is its own row, a bracket in a name is no list.
#[test]
fn flatten_keeps_every_list_element() {
    let f = rsf_server::persist::compare::flatten(r#"E { name: "a[1], b: 2", list: [I { n: 1 }, I { n: 2 }], ids: [7, 8] }"#);
    let row = |k: &str| f.get(k).map(String::as_str);
    assert_eq!((row("name"), row("list.n"), row("list.n[1]")), (Some(r#""a[1], b: 2""#), Some("1"), Some("2")));
    assert_eq!((row("ids"), row("ids[1]"), row("b")), (Some("7"), Some("8"), None));
}

/// MiningQuarry.ServerInit: its fuel storage's and hopper's `onDirty` clear the quarry's too.
#[test]
fn a_quarry_hears_its_storages() {
    let mut w = World::new();
    let hopper = chest(&mut w, 6);
    let q = w.spawn((net(5), Quarry { hopper: Some(hopper), ..Default::default() })).id();
    start_empty(&w);
    keep(&mut w, q, b"quarry");
    assert!(kept(&w, q).is_some());
    put(&mut w, hopper, 50);
    assert!(kept(&w, q).is_none());
}
