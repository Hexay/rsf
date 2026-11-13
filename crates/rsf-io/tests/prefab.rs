//! Every ported IO prefab in truth entities.json builds a node (skipped without the truth dump).

use serde_json::Value;

#[test]
fn ported_prefabs_build_nodes() -> Result<(), serde_json::Error> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let all: Vec<Value> = serde_json::from_str(&text)?;
    let (mut ok, mut bad) = (0, Vec::new());
    for e in &all {
        let ty = e["type"].as_str().unwrap_or("");
        if rsf_io::kind::of_type(ty).is_none() {
            continue;
        }
        let fields = e["fields"].as_object().cloned().unwrap_or_default();
        match rsf_io::prefab::node_of_prefab(1, ty, &fields) {
            Some(_) => ok += 1,
            None => bad.push(e["path"].as_str().unwrap_or("").to_owned()),
        }
    }
    assert!(bad.is_empty(), "{ok} built, failed: {bad:?}");
    assert!(ok > 50, "{ok}");
    Ok(())
}

/// A deployed (item-sourced) PressButton queues low priority and pulses max(2, input) for
/// pressPowerTime (as does smallBurst); a monument one passes its input for the whole press.
#[test]
fn deployed_press_button_pulses() -> Result<(), serde_json::Error> {
    use rsf_io::graph::{Io, QueueType};
    use rsf_io::monument::{press_get_passthrough_amount, press_press, press_unpower_time};
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let all: Vec<Value> = serde_json::from_str(&text)?;
    let buttons = all.iter().filter(|e| e["type"] == "PressButton");
    let (mut deployed, mut monument) = (0, 0);
    for e in buttons {
        let fields = e["fields"].as_object().cloned().unwrap_or_default();
        let item = fields.get("sourceItem").is_some_and(Value::is_string);
        let Some(node) = rsf_io::prefab::node_of_prefab(1, "PressButton", &fields) else { panic!("PressButton") };
        assert_eq!(node.source_item, item, "{}", e["path"]);
        let want_queue = if item { QueueType::ElectricLowPriority } else { QueueType::ElectricHighPriority };
        assert_eq!(node.queue_type(), want_queue, "{}", e["path"]);
        let mut io = Io::default();
        io.nodes.insert(1, node);
        press_press(&mut io, 1);
        let burst = fields.get("smallBurst").and_then(Value::as_bool).unwrap_or(false);
        let want = if item || burst { 2 } else { 0 };
        assert_eq!(press_get_passthrough_amount(&mut io, 1, 0), want, "pulse {}", e["path"]);
        press_unpower_time(&mut io, 1);
        assert_eq!(press_get_passthrough_amount(&mut io, 1, 0), 0, "after pulse {}", e["path"]);
        if item { deployed += 1 } else { monument += 1 }
    }
    assert!(deployed > 0 && monument > 0, "deployed {deployed} monument {monument}");
    Ok(())
}
