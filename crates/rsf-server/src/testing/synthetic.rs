//! The synthetic dump's gather-loop part: a stone ore, a pine, hemp, a loot barrel and the ore
//! hotspot (entities.json records), their components.json and protection.json entries, and the
//! pooled names the gather code sends. Values are the 25675327 dump's for those prefabs.

pub const ORE: u32 = 4_124_824_587;
pub const PINE: u32 = 1_254_420_552;
pub const HEMP: u32 = 3_006_540_952;
pub const BARREL: u32 = 966_676_416;

/// entities.json records (comma-joined, no brackets).
pub fn gather_entities() -> &'static str {
    r#"
 {"prefabID":4124824587,"path":"assets/bundled/prefabs/autospawn/resource/ores/stone-ore.prefab","type":"OreResourceEntity","typeChain":["OreResourceEntity","StagedResourceEntity","ResourceEntity","BaseEntity"],"fields":{"startHealth":500.0,"baseProtection":"ProtectionProperties:ore_protection","useHotspotMinigame":true,"heightOffset":0.0,"bonusPrefab":"assets/prefabs/misc/orebonus/orebonus_generic.prefab","finishEffect":"assets/prefabs/misc/orebonus/effects/ore_finish.prefab","bonusFailEffect":"assets/prefabs/misc/orebonus/effects/bonus_fail.prefab"}},
 {"prefabID":1254420552,"path":"assets/bundled/prefabs/autospawn/resource/v3_temp_forest_pine/pine_c.prefab","type":"TreeEntity","typeChain":["TreeEntity","ResourceEntity","BaseEntity"],"fields":{"startHealth":750.0,"baseProtection":"ProtectionProperties:Tree Protection","hasBonusGame":true,"fallOnDied":true,"fallDuration":1.5}},
 {"prefabID":3006540952,"path":"assets/bundled/prefabs/autospawn/collectable/hemp/hemp-collectable.prefab","type":"CollectibleEntity","typeChain":["CollectibleEntity","BaseEntity"],"fields":{"itemList":[{"amount":10.0,"ignoreInTutorial":false,"isBP":false,"itemDef":"item:cloth"},{"amount":1.0,"ignoreInTutorial":true,"isBP":false,"itemDef":"item:seed.hemp"}],"pickupEffect":"assets/bundled/prefabs/fx/collect/collect plant.prefab"}},
 {"prefabID":966676416,"path":"assets/bundled/prefabs/autospawn/resource/loot/loot-barrel-1.prefab","type":"LootContainer","typeChain":["LootContainer","StorageContainer","DecayEntity","BaseCombatEntity","BaseEntity"],"fields":{"startHealth":35.0,"baseProtection":"ProtectionProperties:GenericLootContainer","isLootable":false,"inventorySlots":6,"scrapAmount":2,"maxDefinitionsToSpawn":1,"destroyOnEmpty":false,"dropsLoot":true,"BlockPlayerItemInput":true,"sendsHitNotification":true,"sendsMeleeHitNotification":false}},
 {"prefabID":1618627814,"path":"assets/prefabs/misc/orebonus/orebonus_generic.prefab","type":"OreHotSpot","typeChain":["OreHotSpot","BaseCombatEntity","BaseEntity"],"fields":{"startHealth":1.0,"finishEffect":"assets/prefabs/misc/orebonus/effects/bonus_hit.prefab"}},
 {"prefabID":1966986960,"path":"assets/content/nature/treesprefabs/trees/effects/tree_marking_nospherecast.prefab","type":"TreeMarker","typeChain":["TreeMarker","BaseEntity"],"fields":{}}"#
}

/// The rock's BaseMelee fields (entities.json `fields`).
pub fn rock_fields() -> &'static str {
    r#"{"handBone":"r_prop","canThrowAsProjectile":true,"maxDistance":1.25,"repeatDelay":1.3,"deployDelay":1.0,"heartStress":0.5,"damageTypes":[{"amount":10.0,"type":"Blunt"}],"gathering":{"Flesh":{"conditionLost":0.0,"destroyFraction":0.5,"gatherDamage":10.0},"Ore":{"conditionLost":0.334,"destroyFraction":0.5,"gatherDamage":5.0},"Tree":{"conditionLost":0.334,"destroyFraction":0.5,"gatherDamage":10.0}},"strikeFX":"assets/prefabs/weapons/rock/effects/strike.prefab"}"#
}

/// (components.json, protection.json).
pub fn components_and_protection() -> (String, String) {
    let components = r#"{"prefabs":[
 {"prefabID":4108440852,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"bounds":{"center":{"x":0.0,"y":0.9,"z":0.0},"extents":{"x":0.5,"y":0.9,"z":0.5}},"components":[]},
 {"prefabID":3337594668,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"components":[],"globalBroadcast":"Default","globalNetworkBehavior":0,"networkRange":"Medium"},
 {"prefabID":4124824587,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"bounds":{"center":{"x":-0.008615971,"y":0.973053753,"z":-0.0182824135},"extents":{"x":2.2416544,"y":1.86918235,"z":2.38034678}},"components":[
  {"$type":"ResourceDispenser","$path":"","gatherType":"Ore","containedItems":[{"amount":750.0,"itemDef":"item:stones"}],"finishBonus":[{"amount":250.0,"itemDef":"item:stones"}],"maxDestroyFractionForFinishBonus":0.2,"forceFullFinishBonus":false},
  {"$type":"StagedDestructionEntityInfo","Stages":[{"Health":0.75},{"Health":0.5},{"Health":0.25},{"Health":0.0}]}]},
 {"prefabID":1254420552,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"bounds":{"center":{"x":0.0,"y":26.0,"z":0.0},"extents":{"x":4.0,"y":26.0,"z":4.0}},"components":[
  {"$type":"ResourceDispenser","$path":"","gatherType":"Tree","containedItems":[{"amount":375.0,"itemDef":"item:wood"}],"finishBonus":[{"amount":375.0,"itemDef":"item:wood"}],"maxDestroyFractionForFinishBonus":1.0,"forceFullFinishBonus":false},
  {"$type":"TreeMarkerData","MinY":0.2,"Markers":[{"LocalPosition":{"x":0.3,"y":1.2,"z":0.0},"LocalNormal":{"x":1.0,"y":0.0,"z":0.0}},{"LocalPosition":{"x":-0.3,"y":1.4,"z":0.0},"LocalNormal":{"x":-1.0,"y":0.0,"z":0.0}}]}]},
 {"prefabID":3006540952,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"bounds":{"center":{"x":0.01554662,"y":0.83,"z":0.0101339817},"extents":{"x":0.6278334,"y":0.92,"z":0.660168648}},"components":[]},
 {"prefabID":966676416,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"bounds":{"center":{"x":0.0,"y":0.575346231,"z":0.0},"extents":{"x":0.3834449,"y":0.575347662,"z":0.38344425}},"components":[]},
 {"prefabID":1618627814,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"bounds":{"center":{"x":0.0,"y":0.0,"z":0.0},"extents":{"x":1.0,"y":1.0,"z":1.0}},"components":[{"$type":"SphereCollider","$path":"","radius":0.15}]}
],"resourceGatherItemConfig":null}"#;
    let prot = |name: &str, blunt: f32| {
        format!(
            r#"{{"name":"{name}","density":1.0,"comments":"","amounts":{{"Blunt":{blunt:?},"Generic":0.0}}}}"#
        )
    };
    let protection = format!(
        "[{},{},{}]",
        prot("ore_protection", 0.0),
        prot("Tree Protection", 0.8),
        prot("GenericLootContainer", 0.1)
    );
    (components.to_owned(), protection)
}

/// stringpool.json `byName` entries the gather code looks up (vanilla ids).
pub fn pool_entries() -> &'static str {
    r#""cl_punch":471191426,"hotspothit":3363416995,"cracksound":1414662401,"treefall":2817179413,"playbonuslevelsound":3437749222,"hitnotify":3063539021,"client_setjustattacked":438642430,"pickupsound":1868777234,"signalfromserverex":2406343387,"rpc_openlootpanel":3394540410,"updateloot":1748134015,"wood":3642589474,"rock":2486181786,"assets/prefabs/weapons/rock/effects/strike.prefab":3788663834,"assets/bundled/prefabs/fx/collect/collect plant.prefab":3708768593,"updateitem":3559537971,"assets/bundled/prefabs/fx/gestures/eat_generic.prefab":3202306270,"assets/bundled/prefabs/fx/gestures/drink_generic.prefab":1520642403,"client_stopfillingsounds":1937391306,"dodrink":4013436649,"sendfilling":2781345828,"assets/prefabs/misc/burlap sack/burlapsack.prefab":764921758"#
}

/// items.json: a mushroom with 26139947's eat action (menu option → ItemModConsume).
pub fn mushroom_item() -> &'static str {
    r#"{"itemid":-1962971928,"shortname":"mushroom","stackable":10,"flags":"0","itemType":"Generic","category":"Food","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModConsumable","amountToConsume":1,"conditionFractionToLose":0.0,"effects":[{"amount":15.0,"onlyIfHealthLessThan":1.0,"time":0.0,"type":"Calories"}]},
  {"$type":"ItemModConsume","blockConsumeWhenCantWieldItems":true,"consumeEffect":"assets/bundled/prefabs/fx/gestures/eat_generic.prefab","eatGesture":"eat_2hand","primaryConsumable":null,"product":[]},
  {"$type":"ItemModMenuOption","actionTarget":"ItemModConsume:mushroom.item","commandName":"consume"}]}"#
}

/// items.json: water and the water jug (26139947: a Rads container of 500 water, drunk through
/// `consumecontents`), with the jug's held entity.
pub fn water_items() -> &'static str {
    r#"{"itemid":-1779180711,"shortname":"water","stackable":2147483647,"flags":"NoDropping","itemType":"Liquid","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModConsumable","amountToConsume":50,"conditionFractionToLose":0.0,"effects":[{"amount":30.0,"onlyIfHealthLessThan":1.0,"time":5.0,"type":"Hydration"}]},
  {"$type":"ItemModConsume","blockConsumeWhenCantWieldItems":false,"consumeEffect":"assets/bundled/prefabs/fx/gestures/drink_generic.prefab","eatGesture":"eat_2hand","primaryConsumable":null,"product":[]}]},
 {"itemid":-119235651,"shortname":"waterjug","stackable":1,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"itemModOrder":["ItemModConsumeContents","ItemModContainerRads","ItemModEntity"],"components":[
  {"$type":"ItemModConsumeContents","consumeEffect":null},
  {"$type":"ItemModContainerRads","availableSlots":[],"capacity":1,"containerFlags":"SingleType","containerVolume":0,"defaultContents":[{"amount":500.0,"itemDef":"item:water"}],"maxStackSize":5000,"onlyAllowedContents":"Liquid","onlyAllowedItemType":null,"validItemWhitelist":[]},
  {"$type":"ItemModEntity","entityPrefab":"assets/prefabs/food/water jug/waterjug.entity.prefab","playerOnlyEntity":false},
  {"$type":"ItemModMenuOption","actionTarget":"ItemModConsumeContents:waterjug.item","commandName":"consumecontents"}]}"#
}

/// items.json: 26139947's item menu commands (`item_menu`); the fish gives items the synthetic set has.
pub fn menu_items() -> &'static str {
    r#"{"itemid":-722241321,"shortname":"xmas.present.small","stackable":10,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModUnwrap","maxTries":1,"minTries":1,"successEffect":null},
  {"$type":"ItemModUpgrade","failEffect":null,"numForUpgrade":10,"numToLoseOnFail":10,"numUpgradedItem":1,"successEffect":null,"upgradeSuccessChance":1.0,"upgradedItem":"item:xmas.present.medium"}]},
 {"itemid":756517185,"shortname":"xmas.present.medium","stackable":5,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]},
 {"itemid":1094293920,"shortname":"wrappingpaper","stackable":1,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModContainer","availableSlots":[],"capacity":1,"containerFlags":"SingleType, ContentsHidden","containerVolume":0,"defaultContents":[],"maxStackSize":0,"onlyAllowedContents":"-1","onlyAllowedItemType":null,"validItemWhitelist":[]},
  {"$type":"ItemModWrap","successEffect":null,"wrappedDefinition":"item:wrappedgift"}]},
 {"itemid":204970153,"shortname":"wrappedgift","stackable":1,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModContainer","availableSlots":[],"capacity":1,"containerFlags":"SingleType, ContentsHidden","containerVolume":0,"defaultContents":[],"maxStackSize":0,"onlyAllowedContents":"-1","onlyAllowedItemType":null,"validItemWhitelist":[]},
  {"$type":"ItemModOpenWrapped","successEffect":null}]},
 {"itemid":342438846,"shortname":"fish.anchovy","stackable":10,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModMenuOption","actionTarget":"ItemModSwap:anchovy.item","commandName":"Gut"},
  {"$type":"ItemModSwap","ApplyHarvestingTea":true,"RandomOptions":[],"RandomWeights":[],"actionEffect":null,"becomeItem":[{"amount":2.0,"itemDef":"item:cloth"},{"amount":1.0,"itemDef":"item:scrap"}],"sendPlayerDropNotification":false,"sendPlayerPickupNotification":true}]},
 {"itemid":1248356124,"shortname":"explosive.timed","stackable":10,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[
  {"$type":"ItemModSetFrequency","allowArmDisarm":false,"defaultFrequency":-1,"loseConditionOnChange":false,"onlyFrequency":false}]}"#
}

/// entities.json: the water jug's held entity.
pub fn water_jug_entity() -> &'static str {
    r#"{"prefabID":366999130,"path":"assets/prefabs/food/water jug/waterjug.entity.prefab","type":"BaseLiquidVessel","typeChain":["BaseLiquidVessel","AttackEntity","HeldEntity","BaseEntity"],"fields":{"hasLid":true}}"#
}

/// spawns.json: vanilla's handler settings, no populations.
pub fn spawns() -> String {
    r#"{"handler":{"PlacementMask":8388608,"PlacementCheckMask":-962362623,"PlacementCheckHeight":50.0,"RadiusCheckMask":2228224,"RadiusCheckDistance":5.0,"BoundsCheckMask":1277395713,"MinSpawnsPerTick":100,"MaxSpawnsPerTick":100,"TickInterval":60.0},"populations":[],"convarPopulations":[]}"#.to_owned()
}

/// layers.json: every layer pair collides.
pub fn layers() -> String {
    let rows = vec![u32::MAX.to_string(); 32].join(",");
    format!(r#"{{"collides":[{rows}],"names":[]}}"#)
}

/// prefabs.json: the effect categories only.
pub fn manifest() -> String {
    r#"{"effectCategories":[]}"#.to_owned()
}
