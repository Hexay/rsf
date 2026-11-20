use rsf_server::truth::Prefabs;
use rsf_server::truth::missions::*;

#[test]
fn validity_is_computed_only_without_the_world() {
    let json = r#"{"missionsenabled": true, "gameMode": {"tags": ["missions-enabled"], "blockedMissions": [3]},
        "missions": [
          {"$id": 1, "requiredGameModeTags": [], "positionGenerators": [], "$objectives": [{"$type": "MissionObjective_Harvest"}]},
          {"$id": 2, "requiredGameModeTags": [], "positionGenerators": [{}], "$objectives": []},
          {"$id": 3, "requiredGameModeTags": [], "positionGenerators": [], "$objectives": []},
          {"$id": 4, "requiredGameModeTags": ["pve"], "positionGenerators": [], "$objectives": []},
          {"$id": 5, "requiredGameModeTags": [], "positionGenerators": [], "$objectives": [{"$type": "MissionObjective_GoToDeepSea"}]}
        ], "providers": []}"#;
    let d = MissionData::from_json(json, &Prefabs::default()).unwrap();
    assert_eq!([1, 2, 3, 4, 5, 6].map(|m| d.validity(m)), [Some(true), None, Some(false), Some(false), None, None]);
    let off = MissionData { enabled: false, ..d };
    assert_eq!(off.validity(1), Some(false));
}
