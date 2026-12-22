use rsf_server::truth::destroy_outside::apply;
use rsf_server::truth::{PrefabInfo, Prefabs};

fn dump(enabled: bool, active: bool, target: &str) -> String {
    format!(
        r#"{{"prefabs":{{"a.prefab":{{"prefabID":7,"components":[
        {{"$path":"","enabled":{enabled},"active":{active},"checkEvery":"41f00000","baseCombatEntity":{target}}}]}}}}}}"#
    )
}

fn every(json: &str) -> Option<f32> {
    let mut prefabs = Prefabs::new([PrefabInfo { id: 7, ..Default::default() }]);
    apply(&mut prefabs, json).unwrap();
    prefabs.get(7).unwrap().fields.destroy_outside_every
}

#[test]
fn only_a_component_whose_on_enable_runs_counts() {
    assert_eq!(every(&dump(true, true, "\"\"")), Some(30.0));
    assert_eq!(every(&dump(false, true, "\"\"")), None);
    assert_eq!(every(&dump(true, false, "\"\"")), None);
}

#[test]
fn a_target_off_the_root_is_refused() {
    let mut prefabs = Prefabs::new([PrefabInfo { id: 7, ..Default::default() }]);
    assert!(apply(&mut prefabs, &dump(true, true, "\"body\"")).is_err());
}
