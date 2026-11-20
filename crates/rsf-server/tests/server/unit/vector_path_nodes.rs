use rsf_server::events::bradley::path::{AStarNode, RuntimePath, distance};
use rsf_server::vector::{Cx, FromProbe};
use rsf_vectors::Vector;

/// Path-node args decode by position: a static AStar fn's path is its recorded nodes, a node
/// arg the index of its `pos`, an AStarNode `this` by value.
#[test]
fn path_node_args() {
    let (p1, p2, p3) = (r#"["0x3f800000","0x40000000","0x40400000"]"#, r#"["0x40800000","0x40c00000","0x40400000"]"#, r#"["0x40e00000","0x0","0x0"]"#);
    let line = format!(
        r#"{{"fn":"Rust.Ai.AStarPath.Heuristic","ent":null,
        "args":{{"from":{{"pos":{p1}}},"to":{{"g":"0x3f800000","h":"0x40000000","pos":{p2},"parent":{p1}}}}},
        "pre":{{"nodes":[{{"id":null,"type":"AStarNode","v":{{"G":"0x40400000","H":"0x40800000","Node":{{"pos":{p3}}}}}}}]}},"post":{{}}}}"#
    );
    let v: Vector = serde_json::from_str(&line).unwrap();
    let world = bevy_ecs::world::World::new();
    let mut cx = Cx::new(&world, &v);
    let path = RuntimePath::from_probe(&mut cx, "path").unwrap();
    let (from, to) = (usize::from_probe(&mut cx, "from").unwrap(), usize::from_probe(&mut cx, "to").unwrap());
    assert_eq!((path.nodes.len(), from, to), (3, 0, 1));
    assert_eq!(distance(path.nodes[from].pos, path.nodes[to].pos), 5.0);
    let to = AStarNode::from_probe(&mut cx, "to").unwrap();
    assert_eq!((to.g, to.h, to.node), (1.0, 2.0, 1));
    let this = AStarNode::from_probe(&mut cx, "n").unwrap();
    assert_eq!((this.g, this.h, this.node), (3.0, 4.0, 2));
}
