use rsf_ai::livestock_fsm::graph::TransitionFields;
use rsf_server::animal::brain::livestock_prefab::{load, own};

const CLASS: &str = r#"{"fn":"Rust.Ai.Gen2.LivestockAnimalFSM.InitShared","class":"Cow","pre":{"nodes":[{"v":{"graze.minSpeed":1,"graze.maxSpeed":1,"drink.maxSpeed":4}}]}}"#;

fn gen2(id: u32, radius: f32, stray: f32, gait: &str) -> String {
    format!(
        r#"{{"prefabID":{id},"agent":{{"sneakSpeed":0.5,"walkSpeed":1.0,"jogSpeed":2.0,"runSpeed":3.0,"sprintSpeed":4.0,"fullSprintSpeed":5.0}},
        "fsm":{{"grazeTransition":{{"searchRadius":{radius:?}}},"strayedFromMotherTransition":{{"strayDistance":{stray:?}}},
        "graze":{{"minSpeed":"{gait}","maxSpeed":"{gait}"}}}}}}"#
    )
}

/// det-critters: vanilla's bull 12631 walks to a point of the 6.25 m ring at frame 129, a quarter of its
/// prefab's 25 m; the class default's 2.5 m ring had ours graze next to where it stood.
#[test]
fn a_prefab_searches_its_own_radius_and_walks_its_own_gait() {
    let own = own(&format!(r#"{{"prefabs":[{},{}]}}"#, gen2(1, 25.0, 5.0, "Walk"), gen2(2, 5.0, 5.0, "Jog")));
    let class = load(CLASS)["Cow"].clone();
    assert_eq!(class.transition_fields(), TransitionFields::default());

    let bull = class.with_own(&own[&1]);
    assert_eq!(bull.transition_fields(), TransitionFields { graze_search_radius: 25.0, mother_stray_distance: 5.0 });
    assert_eq!(bull.int("graze.maxSpeed"), Some(1));

    let calf = class.with_own(&own[&2]);
    assert_eq!(calf.transition_fields().graze_search_radius, 5.0);
    assert_eq!((calf.int("graze.minSpeed"), calf.int("graze.maxSpeed")), (Some(2), Some(2)));
    assert_eq!(calf.int("drink.maxSpeed"), Some(4), "the class record's");
    assert_eq!(own[&2].speeds, [0.5, 1.0, 2.0, 3.0, 4.0, 5.0]);
}
