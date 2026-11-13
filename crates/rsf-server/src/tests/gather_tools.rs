//! Chainsaw fuel, hotspot-bypass config and tea yield arithmetic with build 26139947's numbers.

use crate::gather::yield_bonus::bonus_of;
use crate::truth::ItemDefinition;
use crate::truth::components::GatherType;
use crate::truth::gather_items::HotspotBypass;
use crate::truth::items::ItemDefinitions;
use crate::weapons::chainsaw::burn;

#[test]
fn chainsaw_burns_a_unit_per_four_attack_ticks() {
    // fuelPerSec 0.25 (chainsaw.entity): AttackTick every second.
    let mut rest = 0.0;
    let mut burnt = Vec::new();
    for _ in 0..8 {
        let (n, r) = burn(rest, 0.25);
        burnt.push(n);
        rest = r;
    }
    assert_eq!(burnt, [0, 0, 0, 1, 0, 0, 0, 1]);
    assert_eq!(burn(0.9, 1.6), (2, 0.5));
}

#[test]
fn hotspot_bypass_from_the_config_and_redirects() {
    let def = |itemid, shortname: &str, redirect_of| ItemDefinition { itemid, shortname: shortname.into(), redirect_of, ..Default::default() };
    let items = ItemDefinitions::new([def(1, "chainsaw", None), def(2, "jackhammer", None), def(3, "krieg.chainsword", Some(1))]);
    let config: serde_json::Value = serde_json::from_str(
        r#"{"itemDataEntries": [
            {"resourceType": "Tree", "hotspotBypassItems": [{"hotspotGatherBonusScale": 0.6666667, "item": "item:chainsaw"}]},
            {"resourceType": "Ore", "hotspotBypassItems": [{"hotspotGatherBonusScale": 0.2, "item": "item:jackhammer"}]},
            {"resourceType": "Tree", "hotspotBypassItems": [{"hotspotGatherBonusScale": 1.0, "item": "item:jackhammer"}]}]}"#,
    )
    .unwrap();
    let b = HotspotBypass::parse(Some(&config), &items);
    assert_eq!(b.scale(GatherType::Tree, 1), Some(0.6666667));
    assert_eq!(b.scale(GatherType::Tree, 3), Some(0.6666667));
    assert_eq!(b.scale(GatherType::Ore, 2), Some(0.2));
    assert_eq!(b.scale(GatherType::Tree, 2), None, "only the first entry per type");
    assert_eq!(b.scale(GatherType::Ore, 1), None);
    // TreeEntity / OreResourceEntity caps: 1 + clamp(level × 0.125, 0, scale), 1 + clamp(n × 0.5, 0, 2 × scale).
    let tree = |level: i32| 1.0 + crate::math::mathf::clamp(level as f32 * 0.125, 0.0, 0.6666667);
    assert_eq!((tree(1), tree(5), tree(6)), (1.125, 1.625, 1.6666667));
    assert_eq!(1.0 + crate::math::mathf::clamp(0.5, 0.0, 2.0 * 0.2), 1.4);
}

#[test]
fn tea_yield_bonus_carries_fractions() {
    // oretea (Ore_Yield 0.2) on a hotspot hit's 11 stones, then 8.
    let (b, c) = bonus_of(0.2, 0.0, 11);
    assert_eq!(b, 2);
    let (b2, _) = bonus_of(0.2, c, 8);
    assert_eq!(b2, 1);
    // woodtea (Wood_Yield 0.5) on 5 wood twice: 2 (0.5 carried), then 3.
    let (b, c) = bonus_of(0.5, 0.0, 5);
    assert_eq!((b, c), (2, 0.5));
    assert_eq!(bonus_of(0.5, c, 5), (3, 0.0));
    assert_eq!(bonus_of(0.0, 0.25, 5), (0, 0.25), "no modifier: nothing added, the carry kept");
}
