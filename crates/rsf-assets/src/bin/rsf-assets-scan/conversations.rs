//! `--conversations <conversations.json> --conversations-out <file>`: the mod's dump with the fields it leaves out of
//! the mission-list, sell-animals and mission-completed nodes. Missions by id, from the missions.json beside it.

use super::npc_zones::{Res, pptr};
use rsf_assets::{Library, Located, Resolver, Value, behaviour};
use serde_json::{Map, Value as Json, json};
use std::collections::HashMap;
use std::path::Path;

const GUID: &str = "<Guid>k__BackingField";

fn text<'v>(v: &'v Value<'_>, k: &str) -> Res<&'v str> {
    Ok(v.get(k).and_then(Value::as_str).ok_or_else(|| format!("no string {k}"))?)
}

fn read_json(path: &Path) -> Res<Json> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))?)
}

/// Mission asset name → id.
fn mission_ids(path: &Path) -> Res<HashMap<String, u64>> {
    let all = read_json(path)?;
    let list = all["missions"].as_array().ok_or("missions.json has no missions")?;
    Ok(list.iter().filter_map(|m| Some((m["$name"].as_str()?.to_owned(), m["$id"].as_u64()?))).collect())
}

/// `resultingNodeOptions`; a null `selectedMission` stays null.
fn options(res: &Resolver<'_>, at: Located<'_>, node: &Value<'_>, missions: &HashMap<String, u64>) -> Res<Json> {
    let list = node.get("resultingNodeOptions").and_then(Value::as_array).ok_or("no resultingNodeOptions")?;
    let option = |o: &Value<'_>| {
        let mission = match res.resolve(at.section, pptr(o, "selectedMission")?)? {
            Some(m) => {
                let fields = behaviour::fields(res, m)?;
                let name = text(&fields, "m_Name")?;
                Some(*missions.get(name).ok_or_else(|| format!("missions.json has no {name}"))?)
            }
            None => None,
        };
        Res::Ok(json!({"selectedMission": mission, "resultingNode": text(o, "resultingNode")?}))
    };
    list.iter().map(option).collect()
}

/// The fields `row` lacks, from its node in the bundles.
fn complete(row: &mut Map<String, Json>, res: &Resolver<'_>, at: Located<'_>, node: &Value<'_>, missions: &HashMap<String, u64>) -> Res<usize> {
    let ty = row["$type"].as_str().unwrap_or_default().to_owned();
    let mut put = |k: &str, v: Json| row.insert(k.to_owned(), v);
    match ty.as_str() {
        "MissionListSpeechNodeData" => {
            put("resultingNodeOptions", options(res, at, node, missions)?);
            put("defaultResultingNode", json!(text(node, "defaultResultingNode")?));
        }
        "ActionEventMissionCompletedNodeData" => {
            put("resultingNodeOptions", options(res, at, node, missions)?);
        }
        "SellAnimalsSpeechNodeData" => {
            put("animalSelectedResultingNode", json!(text(node, "animalSelectedResultingNode")?));
        }
        _ => return Ok(0),
    }
    Ok(1)
}

pub fn run(dir: &Path, dump: &str, out: &str) -> Res<()> {
    let mut all = read_json(Path::new(dump))?;
    let missions = mission_ids(&Path::new(dump).with_file_name("missions.json"))?;
    let graphs = all["conversations"].as_object_mut().ok_or("no conversations")?;
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let (mut seen, mut done) = (0, 0);
    for id in res.ids() {
        for b in behaviour::in_section(&res, id, &["ConversationData"])? {
            let fields = behaviour::fields(&res, b.at)?;
            let name = text(&fields, "m_Name")?;
            let Some(graph) = graphs.get_mut(name) else { continue };
            seen += 1;
            let refs = fields.path("references.RefIds").and_then(Value::as_array).ok_or_else(|| format!("{name}: no references"))?;
            for list in ["speechNodes", "controlNodes"] {
                for row in graph[list].as_array_mut().into_iter().flatten().filter_map(Json::as_object_mut) {
                    let guid = row["guid"].as_str().unwrap_or_default();
                    let node = refs.iter().filter_map(|r| r.get("data")).find(|d| d.get(GUID).and_then(Value::as_str) == Some(guid));
                    let node = node.ok_or_else(|| format!("{name}: the bundles have no node {guid}"))?;
                    done += complete(row, &res, b.at, node, &missions).map_err(|e| format!("{name}: {e}"))?;
                }
            }
        }
    }
    if seen != graphs.len() {
        return Err(format!("{seen} conversations in the bundles for the dump's {}", graphs.len()).into());
    }
    println!("{seen} conversations, {done} nodes completed");
    std::fs::write(out, serde_json::to_string_pretty(&all)?)?;
    Ok(())
}
