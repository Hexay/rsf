use rsf_server::truth::corpse_prefabs::{CorpseFields, apply};
use rsf_server::truth::{PrefabInfo, Prefabs};

const WOLF: u32 = 1;
const WOLF_CORPSE: u32 = 2;
const SHARK: u32 = 3;
const SHARK_CORPSE: u32 = 4;

fn prefabs() -> Prefabs {
    let animal = |id, path: &str| PrefabInfo { id, path: path.into(), chain: vec!["BaseNPC2".into()], ..Default::default() };
    let other = |id, path: &str, corpse: Option<&str>| PrefabInfo {
        id,
        path: path.into(),
        corpse: CorpseFields { corpse: corpse.map(Into::into), ..Default::default() },
        ..Default::default()
    };
    Prefabs::new([
        animal(WOLF, "Agents/Wolf/Wolf2.prefab"),
        other(WOLF_CORPSE, "Agents/Wolf/Wolf.Corpse.prefab", None),
        other(SHARK, "Agents/Fish/SimpleShark.prefab", Some("agents/fish/shark.corpse.prefab")),
        other(SHARK_CORPSE, "Agents/Fish/Shark.Corpse.prefab", None),
    ])
}

fn gen2(corpse: &str) -> String {
    format!(r#"{{"prefabs":[{{"prefabID":{WOLF},"fsm":{{"dead":{{{corpse}}}}}}}]}}"#)
}

#[test]
fn an_animal_drops_the_corpse_its_data_names() {
    let mut p = prefabs();
    apply(&mut p, &gen2(r#""CorpsePrefab":"agents/wolf/wolf.corpse.prefab""#)).unwrap();
    assert_eq!(p.corpses[&WOLF], Some(WOLF_CORPSE));
    assert_eq!(p.corpses[&SHARK], Some(SHARK_CORPSE));
}

#[test]
fn a_null_reference_is_an_animal_without_a_corpse() {
    let mut p = prefabs();
    apply(&mut p, &gen2(r#""CorpsePrefab":null"#)).unwrap();
    assert_eq!(p.corpses[&WOLF], None);
}

#[test]
fn a_missing_name_field_or_record_is_refused() {
    let refused = |json: &str| apply(&mut prefabs(), json).unwrap_err().to_string();
    assert!(refused(&gen2(r#""CorpsePrefab":"agents/wolf/wolf2.corpse.prefab""#)).contains("wolf2.corpse.prefab"));
    assert!(refused(&gen2("")).contains("CorpsePrefab"));
    assert!(refused(r#"{"prefabs":[]}"#).contains("Wolf2.prefab"));
}
