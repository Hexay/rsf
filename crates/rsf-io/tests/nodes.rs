#![allow(clippy::unwrap_used)]
use rsf_io::kind::Kind;
use rsf_io::nodes::Nodes;
use rsf_io::prefab::door_node;

fn node(id: u64, kind: Kind) -> rsf_io::graph::Node {
    let mut n = door_node(id, 0);
    n.kind = kind;
    n
}

#[test]
fn variant_index_keeps_id_order_across_buckets() {
    let mut nodes = Nodes::default();
    for (id, k) in [(5, Kind::Switch), (2, Kind::Laser), (9, Kind::Switch), (1, Kind::Splitter), (7, Kind::Laser)] {
        nodes.insert(id, node(id, k));
    }
    assert_eq!(nodes.ids_of(|k| matches!(k, Kind::Switch)), [5, 9]);
    assert_eq!(nodes.ids_of(|k| matches!(k, Kind::Switch | Kind::Laser)), [2, 5, 7, 9]);
    nodes.insert(9, node(9, Kind::Laser));
    nodes.remove(&5);
    assert_eq!(nodes.ids_of(|k| matches!(k, Kind::Switch)), Vec::<u64>::new());
    assert!(!nodes.any_of(|k| matches!(k, Kind::Switch)));
    assert_eq!(nodes.of(|k| matches!(k, Kind::Laser)).map(|n| n.id).collect::<Vec<_>>(), [2, 7, 9]);
}

#[test]
fn touched_holds_every_mutable_borrow_once_in_id_order() {
    let mut nodes = Nodes::default();
    for id in [3, 1, 2] {
        nodes.insert(id, node(id, Kind::Switch));
    }
    assert_eq!(nodes.take_touched(), [1, 2, 3]);
    assert!(nodes.take_touched().is_empty());
    nodes.get_mut(&3).unwrap().flags = 2;
    nodes.get_mut(&1);
    nodes.get_mut(&3);
    nodes.get_mut(&8);
    assert_eq!(nodes.take_touched(), [1, 3]);
    nodes.get_mut(&2);
    nodes.remove(&2);
    assert!(nodes.take_touched().is_empty());
    nodes.values_mut().count();
    assert_eq!(nodes.take_touched(), [1, 3]);
}
