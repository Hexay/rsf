use rsf_server::truth::items::*;
use rsf_server::truth::Prefabs;

/// A real client NREs in ItemModFoodSpoiling on a food item without `instanceData`
/// (out/corpus/2026-10-19-ours-gather-realclient-2, eating a mushroom).
#[test]
fn food_items_are_created_and_saved_with_spoil_instance_data() {
    let json = r#"[{"itemid":-1962971928,"shortname":"mushroom","stackable":10,
        "components":[{"$type":"ItemModFoodSpoiling","TotalSpoilTimeHours":2.0}]}]"#;
    let defs = ItemDefinitions::from_json(json, &Prefabs::default(), &Default::default()).unwrap_or_default();
    let def = defs.by_name("mushroom").cloned().unwrap_or_default();
    let saved = crate::item::save::save_item(&crate::item::Item::new(1, &def, 1, 0));
    assert_eq!(saved.instance_data.map(|d| d.data_float), Some(7200.0));
}

#[test]
fn a_torch_despawns_quickly_and_a_rare_item_takes_its_rarity() {
    let json = r#"[{"itemid":1,"shortname":"torch","stackable":1,"quickDespawn":true,"rarity":"None"},
        {"itemid":2,"shortname":"rifle.ak","stackable":1,"rarity":"VeryRare","despawnRarity":"None"}]"#;
    let defs = ItemDefinitions::from_json(json, &Prefabs::default(), &Default::default()).unwrap_or_default();
    let (torch, ak) = (defs.get(1).cloned().unwrap_or_default(), defs.get(2).cloned().unwrap_or_default());
    assert!(torch.quick_despawn);
    assert_eq!((torch.despawn_multiplier, ak.despawn_multiplier), (1, 12));
}

/// hunt-9 s31: a fishing rod's `allowedItems` is `FishLookup.BaitItems`, in `itemList` order
/// (apple first), not itemid order.
#[test]
fn a_bait_container_allows_the_bait_items_in_item_list_order() {
    let bait = |v: f32| format!(r#"[{{"$type":"ItemModCompostable","BaitValue":{v}}}]"#);
    let json = format!(
        r#"[{{"itemid":-5,"shortname":"worm","stackable":1,"itemListIndex":2,"components":{}}},
        {{"itemid":3,"shortname":"stone","stackable":1,"itemListIndex":1,"components":{}}},
        {{"itemid":9,"shortname":"apple","stackable":1,"itemListIndex":0,"components":{}}},
        {{"itemid":7,"shortname":"rod","stackable":1,"itemListIndex":3,
          "components":[{{"$type":"ItemModBaitContainer","capacity":1}}]}}]"#,
        bait(2.5),
        bait(0.0),
        bait(1.0)
    );
    let defs = ItemDefinitions::from_json(&json, &Prefabs::default(), &Default::default()).unwrap_or_default();
    let rod = defs.by_name("rod").cloned().unwrap_or_default();
    let c = crate::item::contents::create(&rod, &defs, 1, 100);
    assert_eq!(c.allowed_items, vec![9, -5]);
}

/// hunt-11 s28: `inventory.give \u{202e} …` gave vanilla's `itemList[0]`.
#[test]
fn a_partial_name_of_ignorable_characters_matches_the_first_item() {
    let json = r#"[{"itemid":3,"shortname":"stone","stackable":1,"itemListIndex":1,"components":[]},
        {"itemid":9,"shortname":"hat.wolf","stackable":1,"itemListIndex":0,"components":[]}]"#;
    let defs = ItemDefinitions::from_json(json, &Prefabs::default(), &Default::default()).unwrap_or_default();
    assert_eq!(defs.by_partial_name("\u{202e}").map(|d| d.itemid), Some(9));
    assert_eq!(defs.by_partial_name("TO\u{200b}N").map(|d| d.itemid), Some(3));
    assert!(defs.by_partial_name(",").is_none());
}
