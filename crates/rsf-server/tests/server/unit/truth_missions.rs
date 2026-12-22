use rsf_server::truth::Prefabs;
use rsf_server::truth::missions::*;
use rsf_server::truth::position_generators::{self, PositionType, RelativeTo};

#[test]
fn position_generators_read_their_flags_center_and_asset() {
    let g = |s: &str| position_generators::of_mission(&serde_json::from_str(s).unwrap());
    let list = g(r#"{"positionGenerators": [
        {"identifier": "a", "positionType": "MissionPoint", "relativeTo": "Provider", "Flags": "Item_Hidespot, Underwater", "ExclusionFlags": "16",
         "minDistForMovePoint": 100.0, "maxDistForMovePoint": "Infinity", "allowDoubleDistanceIfNoOptionsAreFound": true},
        {"identifier": "b", "positionType": "WorldPositionGenerator", "relativeTo": "Position", "centerOnPositionIdentifier": "a",
         "worldPositionGenerator": "WorldPositionGenerator:BeachGen", "positionsAreExclusive": true},
        {"identifier": "c", "positionType": "UnderwaterLabWithBoomboxes", "relativeTo": "Provider"}],
        "$objectives": [{"$type": "MissionObjective_UnderwaterLabsBoomboxBonus", "requireProximityToPosition": "c", "minimumDistanceToMissionPoint": 3.0}]}"#)
    .unwrap();
    assert_eq!(list[0].kind, PositionType::MissionPoint { flags: 0x88, exclusion_flags: 16 });
    assert_eq!((list[0].max_dist, list[0].allow_double, list[0].exclusive), (f32::INFINITY, true, false));
    assert_eq!((&list[1].kind, &list[1].relative_to), (&PositionType::World("BeachGen".into()), &RelativeTo::Position("a".into())));
    assert_eq!(list[2].kind, PositionType::LabWithBoomboxes { sqr_min_distance: 9.0 });
    assert!(g(r#"{"positionGenerators": [{"positionType": "MissionPoint", "Flags": "Nowhere", "ExclusionFlags": "0"}]}"#).is_err());
}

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
