use rsf_server::truth::corpse_prefabs::{self, CorpseFields};
use rsf_server::truth::loot::LootTables;
use rsf_server::truth::{PrefabInfo, Prefabs};

fn apply(p: &mut Prefabs, gen2: &str) -> Result<(), rsf_server::Error> {
    corpse_prefabs::apply(p, &mut LootTables::default(), gen2)
}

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

/// One wolf whose `State_Dead` has `corpse` and `static_clip` as its reference.
fn gen2_clip(corpse: &str, static_clip: &str) -> String {
    format!(
        r#"{{"prefabs":[{{"prefabID":{WOLF},"fsm":{{"dead":{{{corpse},"staticDeathAnim":{static_clip},"forwardMotionDeathAnim":null,
        "swimmingDeathAnim":null,"ragdollWhenAnimRemainingTimeIsBelow":0.5,"peacefulNaturalDeath":true,"peacefulDeathSettleTime":6.0}}}}}}],
        "rootMotion":{{"fall_RootMotionData":{{"inPlaceAnimation":{{"name":"fall_InPlace","length":2.333334}}}}}}}}"#
    )
}

fn gen2(corpse: &str) -> String {
    gen2_clip(corpse, "null")
}

#[test]
fn a_death_clip_is_its_root_motion_datas_in_place_clip() {
    let mut p = prefabs();
    apply(&mut p, &gen2_clip(r#""CorpsePrefab":null"#, r#""RootMotionData:fall_RootMotionData""#)).unwrap();
    let d = &p.deaths[&WOLF];
    let c = d.static_clip.as_ref().unwrap();
    assert_eq!((c.name.as_str(), c.length, d.ragdoll_below), ("fall_InPlace", 2.333_334, 0.5));
    assert_eq!((d.forward_clip.is_none(), d.peaceful, d.settle), (true, true, 6.0));
    let missing = apply(&mut prefabs(), &gen2_clip(r#""CorpsePrefab":null"#, r#""RootMotionData:gone""#)).unwrap_err();
    assert!(missing.to_string().contains("RootMotionData:gone"), "{missing}");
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
    assert!(refused(&gen2(r#""_Name":"Dead""#)).contains("CorpsePrefab"));
    assert!(refused(r#"{"prefabs":[]}"#).contains("Wolf2.prefab"));
}
