use rsf_server::vector::reads::{Reads, judge};

#[test]
fn a_leaf_counts_only_when_read_and_a_static_path_needs_its_static() {
    let set = |xs: &[&str]| xs.iter().map(|x| (*x).to_owned()).collect();
    let r = Reads { fields: set(&["isSpawned", "<CurrentTutorialAllowance>k__BackingField", "containerBelt"]), statics: set(&["enabled"]) };
    let j = |u: &str| judge(&r, u);
    assert_eq!(j("pre static PowergridManager.ServerInstance.isSpawned: not settable"), Some(false));
    assert_eq!(j("pre static Powergrid.enabled: not settable"), Some(true));
    assert_eq!(j("pre BasePlayer.<CurrentTutorialAllowance>k__BackingField: not settable"), Some(true));
    assert_eq!(j("pre BasePlayer.CurrentTutorialAllowance: not settable"), Some(true));
    assert_eq!(j("pre PlayerInventory._components.1.containerBelt: not settable"), Some(true));
    assert_eq!(j("pre Rust.Ai.Gen2.Wolf.<LastNoiseVolume>k__BackingField: not settable"), Some(false));
    assert_eq!(j("no prefix"), None);
}
