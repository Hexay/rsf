use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseNetworkable, BasePlayer, ComputerStation, PlayerInventory, ItemContainer, Item};

use super::*;

const STATION: u32 = 7;
const ME: Viewer = Viewer { conn: 1, userid: 500 };
const HIM: Viewer = Viewer { conn: 2, userid: 600 };

fn entity(id: u64, bookmarks: &str) -> Entity {
    Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(id), prefab_id: STATION, ..Default::default() })),
        computer_station: Some(Box::new(ComputerStation { bookmarks: Some(bookmarks.into()) })),
        ..Default::default()
    }
}

fn player(id: u64, userid: u64, mains: &[i32]) -> Entity {
    let items = mains.iter().map(|&itemid| Item { itemid, ..Default::default() }).collect();
    let main = ItemContainer { contents: items, ..Default::default() };
    let inventory = PlayerInventory { inv_main: Some(Box::new(main)), ..Default::default() };
    Entity {
        base_player: Some(Box::new(BasePlayer { userid, inventory: Some(Box::new(inventory)), ..Default::default() })),
        ..entity(id, "")
    }
}

/// One side's sends, ids as they are.
fn side(sends: &[(&Entity, &[Viewer])]) -> Side {
    let mut s = Side::new();
    sends.iter().for_each(|(e, to)| take_entity(e, to, Some, &mut s));
    s
}

fn lines(vanilla: &Side, ours: &Side) -> Vec<String> {
    let mut rows = Rows::new();
    add(&mut rows, "entry", vanilla, ours);
    table(&rows, &Names::from_pairs([(STATION, "station".into())]))
}

#[test]
fn a_list_shares_one_path_and_defaults_are_no_fill() {
    let f = paths::filled(&player(3, 500, &[0, 11, 12]));
    let mine: Vec<_> = f.iter().filter(|p| p.starts_with("base_player") || p.starts_with("computer")).collect();
    assert_eq!(mine, ["base_player.inventory.inv_main.contents.itemid", "base_player.userid"]);
}

#[test]
fn a_field_only_ours_fills_is_a_row_and_another_value_is_none() {
    let (none, a, b) = (entity(3, ""), entity(3, "CAM1"), entity(3, "CAM2"));
    let (none, a, b) = (side(&[(&none, &[ME])]), side(&[(&a, &[ME])]), side(&[(&b, &[ME])]));
    assert_eq!(lines(&none, &a), ["ours\tother\tstation\tcomputer_station.bookmarks\t1\t0\t1\tentry:3\n"]);
    assert_eq!(lines(&a, &none), ["vanilla\tother\tstation\tcomputer_station.bookmarks\t1\t0\t1\tentry:3\n"]);
    assert!(lines(&a, &b).is_empty());
}

#[test]
fn a_field_only_a_later_send_fills_is_late_when_the_other_side_has_no_such_send() {
    let (none, a) = (entity(3, ""), entity(3, "CAM1"));
    let twice = side(&[(&none, &[ME]), (&a, &[ME])]);
    assert_eq!(lines(&side(&[(&none, &[ME])]), &twice), ["ours\tother\tstation\tcomputer_station.bookmarks\t1\t1\t1\tentry:3\n"]);
    let both = side(&[(&none, &[ME]), (&none, &[ME])]);
    assert_eq!(lines(&both, &twice), ["ours\tother\tstation\tcomputer_station.bookmarks\t1\t0\t1\tentry:3\n"]);
}

#[test]
fn what_the_owner_may_see_is_a_row_only_for_another_viewer() {
    let (full, bare) = (player(3, ME.userid, &[11]), player(3, ME.userid, &[]));
    let vanilla = side(&[(&full, &[ME]), (&bare, &[HIM])]);
    let ours = side(&[(&full, &[ME, HIM])]);
    assert_eq!(lines(&vanilla, &ours), ["ours\tother\tstation\tbase_player.inventory.inv_main.contents.itemid\t1\t0\t1\tentry:3\n"]);
    let swapped = side(&[(&bare, &[ME, HIM])]);
    assert_eq!(lines(&vanilla, &swapped), ["vanilla\town\tstation\tbase_player.inventory.inv_main.contents.itemid\t1\t0\t1\tentry:3\n"]);
}

#[test]
fn entities_only_one_side_sent_the_viewer_are_left_out() {
    let a = entity(3, "CAM1");
    assert!(lines(&side(&[(&a, &[HIM])]), &side(&[(&a, &[ME])])).is_empty());
}

/// `--values`' lines, ours' item 11 being vanilla's 21.
fn values_of(vanilla: &[Entity], ours: &[Entity]) -> Vec<String> {
    let side = |sends: &[Entity]| {
        let mut s = std::collections::BTreeMap::new();
        for e in sends {
            values::take_entity(e, &[ME], Some, &mut s);
        }
        s
    };
    let ids = [("21".to_owned(), "11".to_owned())].into();
    values::table(&values::compare(&side(vanilla), &side(ours), &ids), &Names::from_pairs([(STATION, "station".into())]))
}

#[test]
fn values_pair_the_nth_messages_and_read_vanillas_ids_as_ours() {
    let of = |item| player(3, ME.userid, &[item]);
    let path = "base_player.inventory.inv_main.contents.itemid";
    assert!(values_of(&[of(5)], &[of(5)]).is_empty());
    let row = |rest: &str| [format!("own\tstation\t{path}\t{rest}\n")];
    assert_eq!(values_of(&[of(21), of(5)], &[of(11), of(5)]), row("0\t1\t2\t3#0\t21\t11"), "named, not hidden");
    assert_eq!(values_of(&[of(21), of(6)], &[of(11), of(7)]), row("1\t1\t2\t3#1\t6\t7"));
    assert_eq!(values_of(&[of(5), of(6)], &[of(5)]), ["own\tstation\t(sends)\t1\t0\t1\t3\t2\t1\n"]);
}

#[test]
fn new_rows_are_those_the_earlier_table_lacks_whatever_their_counts() {
    let row = |path: &str, n: usize| format!("ours\tother\tstation\t{path}\t{n}\t0\t1\tentry:3\n");
    let table = [row("a", 5), row("b", 1)];
    assert_eq!(new_rows(&table, &format!("{HEAD}\n{}", row("a", 2))), [&row("b", 1)]);
}
