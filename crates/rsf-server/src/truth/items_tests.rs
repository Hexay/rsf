use super::*;

/// A real client NREs in ItemModFoodSpoiling on a food item without `instanceData`
/// (out/corpus/2026-10-19-ours-gather-realclient-2, eating a mushroom).
#[test]
fn food_items_are_created_and_saved_with_spoil_instance_data() {
    let json = r#"[{"itemid":-1962971928,"shortname":"mushroom","stackable":10,
        "components":[{"$type":"ItemModFoodSpoiling","TotalSpoilTimeHours":2.0}]}]"#;
    let defs = ItemDefinitions::from_json(json, &Prefabs::default()).unwrap_or_default();
    let def = defs.by_name("mushroom").cloned().unwrap_or_default();
    let saved = crate::item::save::save_item(&crate::item::Item::new(1, &def, 1, 0));
    assert_eq!(saved.instance_data.map(|d| d.data_float), Some(7200.0));
}

#[test]
fn a_torch_despawns_quickly_and_a_rare_item_takes_its_rarity() {
    let json = r#"[{"itemid":1,"shortname":"torch","stackable":1,"quickDespawn":true,"rarity":"None"},
        {"itemid":2,"shortname":"rifle.ak","stackable":1,"rarity":"VeryRare","despawnRarity":"None"}]"#;
    let defs = ItemDefinitions::from_json(json, &Prefabs::default()).unwrap_or_default();
    let (torch, ak) = (defs.get(1).cloned().unwrap_or_default(), defs.get(2).cloned().unwrap_or_default());
    assert!(torch.quick_despawn);
    assert_eq!((torch.despawn_multiplier, ak.despawn_multiplier), (1, 12));
}
